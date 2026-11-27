use core::ffi::{c_char, c_void};
use lull_platform_api::WindowProbe;
use objc2_app_kit::NSWorkspace;
use parking_lot::Mutex;
use std::fs;
use std::time::SystemTime;

const K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY: u32 = 1 << 0;
const K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS: u32 = 1 << 4;
const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const K_CF_NUMBER_SINT32_TYPE: isize = 3;
const K_CF_NUMBER_FLOAT64_TYPE: isize = 6;

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPointRaw {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGSizeRaw {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGRectRaw {
    origin: CGPointRaw,
    size: CGSizeRaw,
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> *const c_void;
    fn CGSessionCopyCurrentDictionary() -> *const c_void;
    fn CGMainDisplayID() -> u32;
    fn CGDisplayBounds(display: u32) -> CGRectRaw;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFArrayGetCount(array: *const c_void) -> isize;
    fn CFArrayGetValueAtIndex(array: *const c_void, idx: isize) -> *const c_void;
    fn CFDictionaryGetValue(dict: *const c_void, key: *const c_void) -> *const c_void;
    fn CFStringCreateWithBytes(
        alloc: *const c_void,
        bytes: *const u8,
        num_bytes: isize,
        encoding: u32,
        is_external: bool,
    ) -> *const c_void;
    fn CFStringGetCString(
        string: *const c_void,
        buffer: *mut c_char,
        buffer_size: isize,
        encoding: u32,
    ) -> bool;
    fn CFNumberGetValue(number: *const c_void, the_type: isize, value_ptr: *mut c_void) -> bool;
    fn CFBooleanGetValue(boolean: *const c_void) -> bool;
    fn CFGetTypeID(cf: *const c_void) -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFRelease(cf: *const c_void);
}

/// Meeting host helper processes that only exist on-screen during active calls or screen sharing.
const DEDICATED_MEETING_OWNERS: &[&str] = &[
    "CptHost",           // Zoom active meeting / screen share host
    "WeMeeting",         // Tencent Meeting helper
    "TencentMeeting",    // Tencent Meeting
    "腾讯会议",
    "LarkMeeting",       // Feishu / Lark meeting window process
    "ScreenSharing",     // macOS native Screen Sharing
    "ReplayKit",
];

/// IM / collaboration apps that stay open in background; NEVER suppress merely for existing.
/// Only suppress when they display an elevated screen-share border or floating meeting HUD (`layer >= 20`).
const ELEVATED_SHARE_OWNERS: &[&str] = &[
    "zoom.us",
    "CptHost",
    "Feishu",
    "Lark",
    "飞书",
    "WeCom",
    "企业微信",
    "WXWork",
    "TencentMeeting",
    "腾讯会议",
    "Slack",
    "Microsoft Teams",
    "Teams",
    "Discord",
    "DingTalk",
    "钉钉",
    "OBS",
    "Loom",
];

pub struct MacWindowProbe {
    dnd_cache: Mutex<(Option<SystemTime>, bool)>,
}

impl MacWindowProbe {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            dnd_cache: Mutex::new((None, false)),
        })
    }

    /// Single-pass scan for meeting overlays, screen-sharing borders, frontmost fullscreen
    /// presentation check, and Focus/DND state.
    pub fn scan_all(&self) -> (bool, bool, Option<String>, bool, bool) {
        let (frontmost_bundle, frontmost_pid) = frontmost_bundle_and_pid();
        let (meeting, sharing, frontmost_fullscreen) = inspect_onscreen_windows(frontmost_pid);
        let dnd = self.is_system_dnd_active();
        (
            meeting,
            sharing,
            frontmost_bundle,
            frontmost_fullscreen,
            dnd,
        )
    }
}

use std::sync::Arc;

fn frontmost_bundle_and_pid() -> (Option<String>, i32) {
    let ws = NSWorkspace::sharedWorkspace();
    let Some(app) = ws.frontmostApplication() else {
        return (None, 0);
    };
    let pid = app.processIdentifier();
    let bundle = app.bundleIdentifier().map(|s| s.to_string());
    (bundle, pid)
}

fn cf_str(s: &str) -> *const c_void {
    unsafe {
        CFStringCreateWithBytes(
            std::ptr::null(),
            s.as_ptr(),
            s.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
            false,
        )
    }
}

fn read_cf_string(ptr: *const c_void) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    let mut buf = [0i8; 256];
    let ok = unsafe {
        CFStringGetCString(
            ptr,
            buf.as_mut_ptr(),
            buf.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
        )
    };
    if !ok {
        return None;
    }
    let cstr = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) };
    cstr.to_str().ok().map(|s| s.to_string())
}

fn read_cf_i32(ptr: *const c_void) -> Option<i32> {
    if ptr.is_null() {
        return None;
    }
    let mut val: i32 = 0;
    let ok = unsafe {
        CFNumberGetValue(
            ptr,
            K_CF_NUMBER_SINT32_TYPE,
            (&mut val as *mut i32) as *mut c_void,
        )
    };
    ok.then_some(val)
}

fn read_cf_f64(ptr: *const c_void) -> Option<f64> {
    if ptr.is_null() {
        return None;
    }
    let mut val: f64 = 0.0;
    let ok = unsafe {
        CFNumberGetValue(
            ptr,
            K_CF_NUMBER_FLOAT64_TYPE,
            (&mut val as *mut f64) as *mut c_void,
        )
    };
    ok.then_some(val)
}

fn inspect_onscreen_windows(frontmost_pid: i32) -> (bool, bool, bool) {
    let list = unsafe {
        CGWindowListCopyWindowInfo(
            K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY | K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS,
            0,
        )
    };
    if list.is_null() {
        return (false, false, false);
    }

    let k_owner = cf_str("kCGWindowOwnerName");
    let k_pid = cf_str("kCGWindowOwnerPID");
    let k_layer = cf_str("kCGWindowLayer");
    let k_alpha = cf_str("kCGWindowAlpha");
    let k_bounds = cf_str("kCGWindowBounds");
    let k_width = cf_str("Width");
    let k_height = cf_str("Height");

    let main_bounds = unsafe { CGDisplayBounds(CGMainDisplayID()) };
    let mut meeting_active = false;
    let mut sharing_active = false;
    let mut frontmost_fullscreen = false;

    let count = unsafe { CFArrayGetCount(list) };
    for i in 0..count {
        let dict = unsafe { CFArrayGetValueAtIndex(list, i) };
        if dict.is_null() {
            continue;
        }
        let alpha = read_cf_f64(unsafe { CFDictionaryGetValue(dict, k_alpha) }).unwrap_or(1.0);
        if alpha <= 0.01 {
            continue;
        }
        let layer = read_cf_i32(unsafe { CFDictionaryGetValue(dict, k_layer) }).unwrap_or(0);
        let pid = read_cf_i32(unsafe { CFDictionaryGetValue(dict, k_pid) }).unwrap_or(0);
        let owner = read_cf_string(unsafe { CFDictionaryGetValue(dict, k_owner) }).unwrap_or_default();

        let (w, h) = {
            let bdict = unsafe { CFDictionaryGetValue(dict, k_bounds) };
            if bdict.is_null() {
                (0.0, 0.0)
            } else {
                (
                    read_cf_f64(unsafe { CFDictionaryGetValue(bdict, k_width) }).unwrap_or(0.0),
                    read_cf_f64(unsafe { CFDictionaryGetValue(bdict, k_height) }).unwrap_or(0.0),
                )
            }
        };

        // Check if frontmost app has a fullscreen/presentation-sized window.
        if frontmost_pid > 0
            && pid == frontmost_pid
            && layer >= 0
            && main_bounds.size.width > 0.0
            && main_bounds.size.height > 0.0
            && w >= main_bounds.size.width * 0.98
            && h >= main_bounds.size.height * 0.96
        {
            frontmost_fullscreen = true;
        }

        // Dedicated meeting processes with meaningful on-screen windows.
        if DEDICATED_MEETING_OWNERS
            .iter()
            .any(|name| owner.eq_ignore_ascii_case(name))
            && w >= 120.0
            && h >= 40.0
        {
            meeting_active = true;
        }

        // High-layer floating sharing border or control strip from IM / conferencing tools.
        // Avoids false positives when Feishu / WeCom / Slack merely sit open at layer 0.
        if layer >= 20
            && w >= 80.0
            && h >= 20.0
            && ELEVATED_SHARE_OWNERS
                .iter()
                .any(|name| owner.eq_ignore_ascii_case(name))
        {
            sharing_active = true;
        }
    }

    unsafe {
        CFRelease(k_owner);
        CFRelease(k_pid);
        CFRelease(k_layer);
        CFRelease(k_alpha);
        CFRelease(k_bounds);
        CFRelease(k_width);
        CFRelease(k_height);
        CFRelease(list);
    }

    (meeting_active, sharing_active, frontmost_fullscreen)
}

impl WindowProbe for MacWindowProbe {
    fn is_meeting_window_active(&self) -> bool {
        inspect_onscreen_windows(0).0
    }

    fn is_screen_sharing_active(&self) -> bool {
        inspect_onscreen_windows(0).1
    }

    fn frontmost_app(&self) -> (Option<String>, bool) {
        let (bundle, pid) = frontmost_bundle_and_pid();
        let (_, _, fs) = inspect_onscreen_windows(pid);
        (bundle, fs)
    }

    fn is_system_dnd_active(&self) -> bool {
        let Some(home) = dirs::home_dir() else {
            return false;
        };
        let path = home.join("Library/DoNotDisturb/DB/Assertions.json");
        let Ok(meta) = fs::metadata(&path) else {
            return false;
        };
        let mtime = meta.modified().ok();
        {
            let cache = self.dnd_cache.lock();
            if cache.0 == mtime {
                return cache.1;
            }
        }
        let active = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .map(|val| {
                val.get("data")
                    .and_then(|d| d.as_array())
                    .map(|arr| {
                        arr.iter().any(|entry| {
                            entry
                                .get("storeAssertionRecords")
                                .and_then(|r| r.as_array())
                                .map(|recs| !recs.is_empty())
                                .unwrap_or(false)
                        })
                    })
                    .unwrap_or(false)
            })
            .unwrap_or(false);

        *self.dnd_cache.lock() = (mtime, active);
        active
    }

    fn is_screen_locked_or_asleep(&self) -> bool {
        let dict = unsafe { CGSessionCopyCurrentDictionary() };
        if dict.is_null() {
            return false;
        }
        let k_locked = cf_str("CGSSessionScreenIsLocked");
        let val = unsafe { CFDictionaryGetValue(dict, k_locked) };
        let locked = if !val.is_null() && unsafe { CFGetTypeID(val) == CFBooleanGetTypeID() } {
            unsafe { CFBooleanGetValue(val) }
        } else {
            false
        };
        unsafe {
            CFRelease(k_locked);
            CFRelease(dict);
        }
        locked
    }
}
