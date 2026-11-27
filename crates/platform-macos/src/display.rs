use core::ffi::c_void;
use lull_core::DisplayFingerprint;
use lull_platform_api::{DisplayInfo, DisplayProbe, PlatformEvent};
use std::sync::mpsc::Sender;
use std::sync::Arc;

type CGDirectDisplayID = u32;
type CGError = i32;

const K_CG_DISPLAY_BEGIN_CONFIGURATION_FLAG: u32 = 1 << 0;

type CGDisplayReconfigurationCallBack =
    extern "C" fn(display: CGDirectDisplayID, flags: u32, user_info: *mut c_void);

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
    fn CGGetActiveDisplayList(
        max_displays: u32,
        active_displays: *mut CGDirectDisplayID,
        display_count: *mut u32,
    ) -> CGError;
    fn CGGetOnlineDisplayList(
        max_displays: u32,
        online_displays: *mut CGDirectDisplayID,
        display_count: *mut u32,
    ) -> CGError;
    fn CGMainDisplayID() -> CGDirectDisplayID;
    fn CGDisplayIsBuiltin(display: CGDirectDisplayID) -> bool;
    fn CGDisplayIsInMirrorSet(display: CGDirectDisplayID) -> bool;
    fn CGDisplayVendorNumber(display: CGDirectDisplayID) -> u32;
    fn CGDisplayModelNumber(display: CGDirectDisplayID) -> u32;
    fn CGDisplaySerialNumber(display: CGDirectDisplayID) -> u32;
    fn CGDisplayBounds(display: CGDirectDisplayID) -> CGRectRaw;
    fn CGDisplayRegisterReconfigurationCallback(
        callback: CGDisplayReconfigurationCallBack,
        user_info: *mut c_void,
    ) -> CGError;
    fn CGEventCreate(source: *const c_void) -> *mut c_void;
    fn CGEventGetLocation(event: *const c_void) -> CGPointRaw;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: *const c_void);
}

pub struct MacDisplayProbe;

impl MacDisplayProbe {
    pub fn new(event_tx: Sender<PlatformEvent>) -> Arc<Self> {
        let user_info = Box::into_raw(Box::new(event_tx)) as *mut c_void;
        unsafe {
            CGDisplayRegisterReconfigurationCallback(display_reconfig_callback, user_info);
        }
        Arc::new(Self)
    }

    pub fn cursor_display(&self) -> Option<DisplayInfo> {
        let displays = self.list_displays();
        if displays.is_empty() {
            return None;
        }
        let cursor = current_cursor_cg_location();
        if let Some((cx, cy)) = cursor {
            if let Some(found) = displays.iter().find(|d| {
                cx >= d.x && cx <= d.x + d.width && cy >= d.y && cy <= d.y + d.height
            }) {
                return Some(found.clone());
            }
        }
        displays
            .iter()
            .find(|d| d.is_primary)
            .cloned()
            .or_else(|| displays.into_iter().next())
    }
}

extern "C" fn display_reconfig_callback(
    _display: CGDirectDisplayID,
    flags: u32,
    user_info: *mut c_void,
) {
    // Fire immediately when reconfiguration completes (or begins mirroring).
    if flags & K_CG_DISPLAY_BEGIN_CONFIGURATION_FLAG != 0 {
        return;
    }
    if !user_info.is_null() {
        let tx = unsafe { &*(user_info as *const Sender<PlatformEvent>) };
        let _ = tx.send(PlatformEvent::DisplayTopologyChanged);
    }
}

fn current_cursor_cg_location() -> Option<(f64, f64)> {
    unsafe {
        let ev = CGEventCreate(std::ptr::null());
        if ev.is_null() {
            return None;
        }
        let pt = CGEventGetLocation(ev);
        CFRelease(ev as *const c_void);
        Some((pt.x, pt.y))
    }
}

fn active_display_ids() -> Vec<CGDirectDisplayID> {
    let mut ids = [0u32; 16];
    let mut count: u32 = 0;
    let err = unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut count) };
    if err != 0 {
        return Vec::new();
    }
    ids[..(count as usize).min(16)].to_vec()
}

fn online_display_ids() -> Vec<CGDirectDisplayID> {
    let mut ids = [0u32; 16];
    let mut count: u32 = 0;
    let err = unsafe { CGGetOnlineDisplayList(16, ids.as_mut_ptr(), &mut count) };
    if err != 0 {
        return Vec::new();
    }
    ids[..(count as usize).min(16)].to_vec()
}

fn is_likely_virtual_or_airplay(builtin: bool, vendor: u32, model: u32, serial: u32) -> bool {
    if builtin {
        return false;
    }
    // Apple AirPlay / Sidecar / virtual displays frequently report unknown/zero vendor
    // or specific virtual AirPlay vendor markers (`0x756e6b6e` = 'unkn' / `0x0000`).
    vendor == 0 || vendor == 0x756e_6b6e || (vendor == 0x0610 && model == 0 && serial == 0)
}

fn friendly_display_name(builtin: bool, virtual_airplay: bool, vendor: u32, model: u32) -> String {
    if builtin {
        return "Built-in Display".to_string();
    }
    if virtual_airplay {
        return "AirPlay / Virtual Display".to_string();
    }
    let vendor_name = match vendor {
        0x0610 => "Apple",
        0x10ac => "Dell",
        0x1e6d => "LG",
        0x4c2d => "Samsung",
        0x09d1 => "BenQ",
        0x06b3 => "ASUS",
        0x22f0 => "HP",
        0x30ae => "Lenovo",
        0x04a9 => "AOC",
        0x410c => "Philips",
        0x5a63 => "ViewSonic",
        0x4d10 => "Sharp",
        0x4dd9 => "Sony",
        _ => "External",
    };
    format!("{vendor_name} Display ({vendor:04x}:{model:04x})")
}

impl DisplayProbe for MacDisplayProbe {
    fn list_displays(&self) -> Vec<DisplayInfo> {
        let main_id = unsafe { CGMainDisplayID() };
        active_display_ids()
            .into_iter()
            .map(|id| {
                let builtin = unsafe { CGDisplayIsBuiltin(id) };
                let vendor = unsafe { CGDisplayVendorNumber(id) };
                let model = unsafe { CGDisplayModelNumber(id) };
                let serial = unsafe { CGDisplaySerialNumber(id) };
                let bounds = unsafe { CGDisplayBounds(id) };
                let is_virtual = is_likely_virtual_or_airplay(builtin, vendor, model, serial);
                let fp = DisplayFingerprint {
                    id: format!("vendor:{vendor:04x}-model:{model:04x}-serial:{serial}"),
                    name: friendly_display_name(builtin, is_virtual, vendor, model),
                    is_builtin: builtin,
                    is_virtual_or_airplay: is_virtual,
                };
                DisplayInfo {
                    display_id: id,
                    fingerprint: fp,
                    x: bounds.origin.x,
                    y: bounds.origin.y,
                    width: bounds.size.width,
                    height: bounds.size.height,
                    is_primary: id == main_id,
                }
            })
            .collect()
    }

    fn is_mirrored(&self) -> bool {
        // Check online displays (not just active) because mirrored secondary displays
        // can disappear from active list while remaining in a mirror set.
        online_display_ids()
            .into_iter()
            .any(|id| unsafe { CGDisplayIsInMirrorSet(id) })
    }

    fn is_airplay_active(&self) -> bool {
        self.list_displays()
            .iter()
            .any(|d| d.fingerprint.is_virtual_or_airplay)
    }
}
