use core::ffi::{c_char, c_void};
use lull_platform_api::WindowProbe;
use objc2_app_kit::NSWorkspace;
use parking_lot::Mutex;
use serde::Serialize;
use std::fs;
use std::time::SystemTime;

/// Metadata describing a built-in meeting, casting, IM, or recording app automatically
/// silenced by Lull's anti-disturbance engine (displayed in Settings' searchable catalog).
#[derive(Debug, Clone, Serialize)]
pub struct BuiltinShieldApp {
    pub name_zh: &'static str,
    pub name_en: &'static str,
    /// Category key: `"meeting"` | `"casting"` | `"im_web"` | `"record_remote"`
    pub category: &'static str,
    pub keywords: &'static str,
}

const BUILTIN_SHIELD_APPS: &[BuiltinShieldApp] = &[
    // 1. 视频会议 (Dedicated meeting apps & helpers)
    BuiltinShieldApp { name_zh: "企业微信会议", name_en: "WeCom Meeting", category: "meeting", keywords: "wecom wxwork wework wwmapp qiyeweixin 企业微信 开会" },
    BuiltinShieldApp { name_zh: "腾讯会议 / VooV", name_en: "Tencent Meeting / VooV", category: "meeting", keywords: "tencent wemeeting wemeetapp voov 腾讯会议" },
    BuiltinShieldApp { name_zh: "飞书会议", name_en: "Feishu / Lark Meeting", category: "meeting", keywords: "feishu lark larkmeeting feishumeeting 飞书" },
    BuiltinShieldApp { name_zh: "钉钉会议", name_en: "DingTalk Meeting", category: "meeting", keywords: "dingtalk dingtalkmeeting 钉钉" },
    BuiltinShieldApp { name_zh: "Zoom", name_en: "Zoom", category: "meeting", keywords: "zoom zoom.us cpthost workplace" },
    BuiltinShieldApp { name_zh: "华为 CloudLink / WeLink", name_en: "Huawei CloudLink / WeLink", category: "meeting", keywords: "huawei welink cloudlink 华为" },
    BuiltinShieldApp { name_zh: "网易会议", name_en: "NetEase Meeting", category: "meeting", keywords: "netease neteasemeeting 网易会议" },
    BuiltinShieldApp { name_zh: "瞩目", name_en: "Zhumu", category: "meeting", keywords: "zhumu zhumuhelper 瞩目" },
    BuiltinShieldApp { name_zh: "金山会议 / WPS 会议", name_en: "WPS Meeting", category: "meeting", keywords: "wps wpsmeeting kingsoft 金山会议" },
    BuiltinShieldApp { name_zh: "小鱼易连", name_en: "XYLink", category: "meeting", keywords: "xylink 小鱼易连" },
    BuiltinShieldApp { name_zh: "亿联会议", name_en: "Yealink Meeting", category: "meeting", keywords: "yealink yealinkmeeting 亿联" },
    BuiltinShieldApp { name_zh: "FaceTime", name_en: "FaceTime", category: "meeting", keywords: "apple facetime" },
    BuiltinShieldApp { name_zh: "Cisco Webex", name_en: "Cisco Webex", category: "meeting", keywords: "cisco webex meeting center" },
    BuiltinShieldApp { name_zh: "GoToMeeting", name_en: "GoToMeeting", category: "meeting", keywords: "goto gotomeeting" },
    BuiltinShieldApp { name_zh: "BlueJeans", name_en: "BlueJeans", category: "meeting", keywords: "bluejeans" },
    BuiltinShieldApp { name_zh: "RingCentral", name_en: "RingCentral", category: "meeting", keywords: "ringcentral" },
    BuiltinShieldApp { name_zh: "Around", name_en: "Around", category: "meeting", keywords: "around" },
    BuiltinShieldApp { name_zh: "Tuple", name_en: "Tuple", category: "meeting", keywords: "tuple pair programming" },
    BuiltinShieldApp { name_zh: "Pop / CoScreen", name_en: "Pop / CoScreen", category: "meeting", keywords: "pop coscreen pair" },

    // 2. 无线投屏与屏幕共享 (Wireless casting & native screen sharing)
    BuiltinShieldApp { name_zh: "企业微信 / 腾讯投屏", name_en: "WeCom / Tencent Cast", category: "casting", keywords: "tcdapp wecom tencent cast 投屏 企业微信" },
    BuiltinShieldApp { name_zh: "AirPlay / 屏幕镜像", name_en: "AirPlay / Display Mirroring", category: "casting", keywords: "airplay sidecar mirror hdmi projector 无线投屏 镜像" },
    BuiltinShieldApp { name_zh: "macOS 屏幕共享", name_en: "macOS Screen Sharing", category: "casting", keywords: "screensharing replaykit vnc 共享" },
    BuiltinShieldApp { name_zh: "华为 IdeaShare", name_en: "Huawei IdeaShare", category: "casting", keywords: "huawei ideashare ideahub 华为投屏" },
    BuiltinShieldApp { name_zh: "巴可可立享 ClickShare", name_en: "Barco ClickShare", category: "casting", keywords: "barco clickshare 可立享" },
    BuiltinShieldApp { name_zh: "MAXHUB 传屏助手", name_en: "MAXHUB Share", category: "casting", keywords: "maxhub maxhubshare 传屏助手" },
    BuiltinShieldApp { name_zh: "乐播投屏", name_en: "LeboCast", category: "casting", keywords: "lebo leboscreen happycast lebocast 乐播投屏" },
    BuiltinShieldApp { name_zh: "必捷投屏", name_en: "BJCast", category: "casting", keywords: "bjcast 必捷投屏" },
    BuiltinShieldApp { name_zh: "希沃传屏", name_en: "Seewo Pinco", category: "casting", keywords: "seewo seewopinco seewolink easishare 希沃" },
    BuiltinShieldApp { name_zh: "钉钉 / 飞书投屏", name_en: "DingTalk / Lark Cast", category: "casting", keywords: "dingcast larkcast 钉钉投屏 飞书投屏" },
    BuiltinShieldApp { name_zh: "亿联 RoomCast", name_en: "Yealink RoomCast", category: "casting", keywords: "yealink roomcast 亿联投屏" },
    BuiltinShieldApp { name_zh: "AirServer / Reflector", name_en: "AirServer / Reflector", category: "casting", keywords: "airserver reflector airparrot mirroring360" },

    // 3. 办公 IM 悬浮共享与网页会议 (Floating share bar / browser web meeting banner)
    BuiltinShieldApp { name_zh: "企业微信（共享浮条）", name_en: "WeCom (Share Bar)", category: "im_web", keywords: "wecom wxwork wework 企业微信 共享" },
    BuiltinShieldApp { name_zh: "飞书 / Lark（共享浮条）", name_en: "Feishu / Lark (Share Bar)", category: "im_web", keywords: "feishu lark 飞书" },
    BuiltinShieldApp { name_zh: "钉钉（共享浮条）", name_en: "DingTalk (Share Bar)", category: "im_web", keywords: "dingtalk 钉钉" },
    BuiltinShieldApp { name_zh: "微信 / QQ（通话浮窗）", name_en: "WeChat / QQ (Call HUD)", category: "im_web", keywords: "wechat qq 微信 语音 视频" },
    BuiltinShieldApp { name_zh: "Microsoft Teams", name_en: "Microsoft Teams", category: "im_web", keywords: "microsoft teams msteams" },
    BuiltinShieldApp { name_zh: "Slack", name_en: "Slack", category: "im_web", keywords: "slack huddle" },
    BuiltinShieldApp { name_zh: "Discord", name_en: "Discord", category: "im_web", keywords: "discord voice stream" },
    BuiltinShieldApp { name_zh: "Skype / Telegram / WhatsApp", name_en: "Skype / Telegram / WhatsApp", category: "im_web", keywords: "skype telegram whatsapp" },
    BuiltinShieldApp { name_zh: "Gather / Tandem", name_en: "Gather / Tandem", category: "im_web", keywords: "gather tandem" },
    BuiltinShieldApp { name_zh: "Chrome / Edge / Arc 网页共享", name_en: "Chrome / Edge / Arc Web Share", category: "im_web", keywords: "chrome edge arc brave vivaldi opera google meet web 浏览器" },

    // 4. 录屏演示与远程协助 (Screen recording & remote desktop)
    BuiltinShieldApp { name_zh: "OBS Studio", name_en: "OBS Studio", category: "record_remote", keywords: "obs studio stream record 录屏 直播" },
    BuiltinShieldApp { name_zh: "Loom", name_en: "Loom", category: "record_remote", keywords: "loom record video" },
    BuiltinShieldApp { name_zh: "Screen Studio", name_en: "Screen Studio", category: "record_remote", keywords: "screen studio record demo" },
    BuiltinShieldApp { name_zh: "CleanShot X", name_en: "CleanShot X", category: "record_remote", keywords: "cleanshot screenshot record" },
    BuiltinShieldApp { name_zh: "ScreenFlow / Camtasia / Kap", name_en: "ScreenFlow / Camtasia / Kap", category: "record_remote", keywords: "screenflow camtasia kap quicktime 录屏" },
    BuiltinShieldApp { name_zh: "ToDesk / 向日葵", name_en: "ToDesk / Sunlogin", category: "record_remote", keywords: "todesksunloginclient 向日葵 远程" },
    BuiltinShieldApp { name_zh: "TeamViewer / AnyDesk / RustDesk", name_en: "TeamViewer / AnyDesk / RustDesk", category: "record_remote", keywords: "teamviewer anydesk rustdesk parsec remote 远程桌面" },
];

pub fn builtin_shield_apps() -> &'static [BuiltinShieldApp] {
    BUILTIN_SHIELD_APPS
}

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
    fn CGGetActiveDisplayList(
        max_displays: u32,
        active_displays: *mut u32,
        display_count: *mut u32,
    ) -> i32;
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

/// Meeting host helper processes that only exist on-screen during active calls or meetings.
/// Never include all-day IM clients here (those belong in `ELEVATED_SHARE_OWNERS`).
const DEDICATED_MEETING_OWNERS: &[&str] = &[
    // Zoom
    "CptHost",             // Zoom active meeting / screen share host
    // 企业微信 (WeCom)
    "wwmapp",              // WeCom dedicated meeting helper app
    // 腾讯会议 / VooV
    "WeMeeting",
    "TencentMeeting",
    "Tencent Meeting",
    "腾讯会议",
    "wemeetapp",
    "Wemeet",
    "VooV Meeting",
    "VooVMeeting",
    // 飞书 / Lark
    "LarkMeeting",
    "FeishuMeeting",
    // 钉钉
    "DingTalkMeeting",
    // 华为 / 网易 / 瞩目 / 金山 / 小鱼易连 / 亿联
    "CloudLink",
    "NetEaseMeeting",
    "网易会议",
    "Zhumu",
    "ZhumuHelper",
    "瞩目",
    "WPSMeeting",
    "金山会议",
    "XYLink",
    "小鱼易连",
    "YealinkMeeting",
    "亿联会议",
    // Global dedicated conferencing & pairing tools
    "FaceTime",
    "Webex",
    "CiscoWebexMeetings",
    "Cisco Webex Meetings",
    "Meeting Center",
    "GoToMeeting",
    "GoTo",
    "BlueJeans",
    "BlueJeansHelper",
    "RingCentral",
    "Around",
    "Tuple",
    "Pop",
    "CoScreen",
];

/// Dedicated wireless casting / screen-sharing processes (e.g. WeCom TCDApp, Huawei IdeaShare,
/// Barco ClickShare, MAXHUB, Lebo, macOS ScreenSharing) that silence breaks immediately
/// even when the microphone is muted or unused.
const DEDICATED_CASTING_OWNERS: &[&str] = &[
    // 企业微信 / 腾讯无线投屏
    "TCDApp",
    // macOS 原生屏幕共享
    "ScreenSharing",
    "ReplayKit",
    // 华为 IdeaShare
    "IdeaShare",
    "IdeaShare Desktop",
    "IdeaShare投影",
    // 巴可可立享 (Barco ClickShare)
    "ClickShare",
    "Barco ClickShare",
    // MAXHUB 传屏
    "MAXHUB",
    "MAXHUB传屏助手",
    "MAXHUBShare",
    "传屏助手",
    // 乐播 / 必捷 / 希沃 / 亿联 / 钉钉 / 飞书投屏
    "LeboScreen",
    "乐播投屏",
    "HappyCast",
    "LeboCast",
    "BJCast",
    "必捷投屏",
    "SeewoPinco",
    "希沃传屏",
    "SeewoLink",
    "EasiShare",
    "DingCast",
    "钉钉投屏",
    "LarkCast",
    "Yealink RoomCast",
    "Yealink Wireless Presentation Pod",
    // 跨平台镜像 / 投屏工具
    "AirServer",
    "Reflector",
    "AirParrot",
    "Mirroring360",
];

/// IM, collaboration, screen-recording, and remote-assist apps that stay open in background;
/// NEVER suppress merely for existing at layer 0. Only suppress when they display an elevated
/// screen-share border, recording bar, or floating meeting HUD (`layer >= 3`).
const ELEVATED_SHARE_OWNERS: &[&str] = &[
    // 国内主流办公 / IM
    "WeCom",
    "企业微信",
    "WXWork",
    "WeWork",
    "wwmapp",
    "TCDApp",
    "Feishu",
    "Lark",
    "飞书",
    "Lark Helper",
    "Feishu Helper",
    "DingTalk",
    "钉钉",
    "DingTalk-Helper",
    "DingTalk Helper",
    "WeLink",
    "WeLinkMac",
    "华为WeLink",
    "WeChat",
    "微信",
    "QQ",
    "TencentMeeting",
    "Tencent Meeting",
    "腾讯会议",
    "wemeetapp",
    "VooV Meeting",
    // 海外主流协作 / 会议
    "zoom.us",
    "Zoom Workplace",
    "Zoom",
    "CptHost",
    "Slack",
    "Slack Helper",
    "Microsoft Teams",
    "Microsoft Teams (work or school)",
    "Microsoft Teams classic",
    "MSTeams",
    "Teams",
    "Discord",
    "Discord Helper",
    "Skype",
    "Telegram",
    "WhatsApp",
    "Gather",
    "Tandem",
    "Webex",
    "RingCentral",
    "Tuple",
    "Pop",
    "Around",
    // 录屏 / 演示录制工具
    "OBS",
    "OBS Studio",
    "Loom",
    "Screen Studio",
    "ScreenFlow",
    "CleanShot X",
    "Camtasia",
    "Kap",
    "QuickTime Player",
    // 远程桌面 / 远程协助
    "ToDesk",
    "SunloginClient",
    "向日葵",
    "TeamViewer",
    "AnyDesk",
    "RustDesk",
    "Parsec",
];

/// Browsers used for web meetings (Google Meet, Teams Web, Zoom Web, Feishu Web).
/// Matched ONLY against Chromium/WebKit's narrow horizontal "is sharing your screen / Stop sharing"
/// floating banner (`layer >= 3`, width 240..=620, height 28..=64) so normal browser windows
/// and Picture-in-Picture video players never trigger false positives.
const BROWSER_SHARE_BANNER_OWNERS: &[&str] = &[
    "Google Chrome",
    "Microsoft Edge",
    "Arc",
    "Brave Browser",
    "Chromium",
    "Vivaldi",
    "Opera",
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

fn active_display_bounds() -> Vec<CGRectRaw> {
    let mut ids = [0u32; 16];
    let mut count: u32 = 0;
    let err = unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut count) };
    if err != 0 || count == 0 {
        return Vec::new();
    }
    ids[..(count as usize).min(16)]
        .iter()
        .map(|&id| unsafe { CGDisplayBounds(id) })
        .filter(|b| b.size.width > 0.0 && b.size.height > 0.0)
        .collect()
}

fn is_dedicated_meeting_owner(owner: &str) -> bool {
    DEDICATED_MEETING_OWNERS
        .iter()
        .any(|name| owner.eq_ignore_ascii_case(name))
}

fn is_dedicated_casting_owner(owner: &str) -> bool {
    DEDICATED_CASTING_OWNERS
        .iter()
        .any(|name| owner.eq_ignore_ascii_case(name))
}

fn is_elevated_share_owner(owner: &str) -> bool {
    ELEVATED_SHARE_OWNERS
        .iter()
        .any(|name| owner.eq_ignore_ascii_case(name))
}

fn is_browser_share_banner_owner(owner: &str) -> bool {
    BROWSER_SHARE_BANNER_OWNERS
        .iter()
        .any(|name| owner.eq_ignore_ascii_case(name))
}

fn is_browser_share_banner_window(layer: i32, w: f64, h: f64) -> bool {
    layer >= 3 && layer < 100 && (240.0..=620.0).contains(&w) && (28.0..=64.0).contains(&h)
}

fn covers_any_display(w: f64, h: f64, displays: &[CGRectRaw], width_ratio: f64, height_ratio: f64) -> bool {
    displays
        .iter()
        .any(|d| w >= d.size.width * width_ratio && h >= d.size.height * height_ratio)
}

/// Filters elevated windows owned by IM / conferencing apps so floating share bars
/// and full-screen share borders trigger suppression while normal chat windows (layer 0),
/// menu bar icons (layer 25 narrow), IM notification/meeting-reminder cards (e.g. WeCom
/// `WEWUITransientWindow`), emoji popovers, and right-click menus never produce false positives.
fn is_elevated_share_window(layer: i32, w: f64, h: f64, displays: &[CGRectRaw]) -> bool {
    if layer < 3 {
        return false;
    }
    let full_border = covers_any_display(w, h, displays, 0.85, 0.85);
    // macOS status bar icons sit at NSStatusWindowLevel (25) with narrow widths (~20-64px).
    // Accept only wide horizontal share/recording pills or full-screen share borders.
    if layer == 25 {
        let status_strip = w >= 120.0 && (20.0..=96.0).contains(&h) && w >= h * 2.4;
        return status_strip || full_border;
    }
    // Pop-up / screen-saver layers (>= 100): accept only wide horizontal control strips
    // or full-screen sharing frame borders; ignore vertical right-click context menus.
    if layer >= 100 {
        let wide_strip = w >= 200.0 && (20.0..=96.0).contains(&h) && w >= h * 2.5;
        return wide_strip || full_border;
    }
    // Floating / modal utility layers (3..=99): require a horizontal share/recording bar
    // (narrow height, >= 2.5:1 aspect) or a full-screen sharing frame border so IM toasts,
    // pre-meeting reminder cards, and floating chat popovers never falsely trigger sharing.
    let floating_strip = w >= 180.0 && (20.0..=96.0).contains(&h) && w >= h * 2.5;
    floating_strip || full_border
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

    let displays = active_display_bounds();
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

        // Check if frontmost app has a fullscreen/presentation-sized window on ANY active display.
        if frontmost_pid > 0
            && pid == frontmost_pid
            && layer >= 0
            && covers_any_display(w, h, &displays, 0.98, 0.96)
        {
            frontmost_fullscreen = true;
        }

        // Dedicated screen-casting / screen-sharing helpers (e.g. WeCom TCDApp).
        if is_dedicated_casting_owner(&owner) && w >= 80.0 && h >= 20.0 {
            sharing_active = true;
        }

        // Dedicated meeting processes with meaningful on-screen windows (e.g. WeCom wwmapp, Zoom CptHost).
        if is_dedicated_meeting_owner(&owner) && w >= 120.0 && h >= 40.0 {
            meeting_active = true;
        }

        // Elevated floating sharing border or meeting control strip from IM / conferencing tools.
        // Avoids false positives when Feishu / WeCom / Slack merely sit open at layer 0.
        if is_elevated_share_owner(&owner) && is_elevated_share_window(layer, w, h, &displays) {
            sharing_active = true;
        }

        // Browser web-meeting floating "Stop sharing" horizontal banner (excludes PiP video players).
        if is_browser_share_banner_owner(&owner) && is_browser_share_banner_window(layer, w, h) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_displays() -> Vec<CGRectRaw> {
        vec![
            CGRectRaw {
                origin: CGPointRaw { x: 0.0, y: 0.0 },
                size: CGSizeRaw {
                    width: 1512.0,
                    height: 982.0,
                },
            },
            CGRectRaw {
                origin: CGPointRaw { x: 1512.0, y: 0.0 },
                size: CGSizeRaw {
                    width: 1920.0,
                    height: 1080.0,
                },
            },
        ]
    }

    #[test]
    fn recognizes_wecom_meeting_and_casting_helpers() {
        assert!(is_dedicated_meeting_owner("wwmapp"));
        assert!(is_dedicated_meeting_owner("CptHost"));
        assert!(is_dedicated_meeting_owner("腾讯会议"));
        assert!(is_dedicated_meeting_owner("NetEaseMeeting"));
        assert!(is_dedicated_meeting_owner("Zhumu"));
        assert!(is_dedicated_meeting_owner("Tuple"));
        assert!(!is_dedicated_meeting_owner("企业微信"));
        assert!(!is_dedicated_meeting_owner("WeLink"));

        assert!(is_dedicated_casting_owner("TCDApp"));
        assert!(is_dedicated_casting_owner("IdeaShare"));
        assert!(is_dedicated_casting_owner("ClickShare"));
        assert!(is_dedicated_casting_owner("ScreenSharing"));
        assert!(is_dedicated_casting_owner("乐播投屏"));
        assert!(!is_dedicated_casting_owner("企业微信"));

        assert!(is_elevated_share_owner("WeLink"));
        assert!(is_elevated_share_owner("钉钉"));
        assert!(is_elevated_share_owner("Screen Studio"));
        assert!(is_elevated_share_owner("ToDesk"));
    }

    #[test]
    fn browser_share_banner_matches_stop_sharing_bar_and_ignores_pip() {
        assert!(is_browser_share_banner_owner("Google Chrome"));
        assert!(is_browser_share_banner_owner("Arc"));
        assert!(is_browser_share_banner_window(3, 380.0, 44.0));
        // YouTube Picture-in-Picture is too tall -> ignored.
        assert!(!is_browser_share_banner_window(3, 400.0, 225.0));
        // Normal browser window at layer 0 -> ignored.
        assert!(!is_browser_share_banner_window(0, 380.0, 44.0));
    }

    #[test]
    fn elevated_share_filter_catches_floating_bars_and_ignores_tray_and_menus() {
        let displays = sample_displays();

        // Normal chat window (layer 0) never triggers.
        assert!(!is_elevated_share_window(0, 1200.0, 800.0, &displays));

        // macOS menu bar tray icon at layer 25 (narrow) never triggers.
        assert!(!is_elevated_share_window(25, 28.0, 33.0, &displays));

        // Floating WeCom/Feishu/Zoom share control bar at NSFloatingWindowLevel (3) or status (25) triggers.
        assert!(is_elevated_share_window(3, 320.0, 44.0, &displays));
        assert!(is_elevated_share_window(25, 260.0, 36.0, &displays));
        assert!(is_elevated_share_window(3, 1920.0, 1080.0, &displays));

        // WeCom / IM pre-meeting reminder cards, toasts, and floating popovers at layer 3..99 are ignored.
        assert!(!is_elevated_share_window(3, 340.0, 120.0, &displays));
        assert!(!is_elevated_share_window(8, 360.0, 160.0, &displays));
        assert!(!is_elevated_share_window(3, 280.0, 260.0, &displays));
        assert!(!is_elevated_share_window(3, 150.0, 32.0, &displays));
        assert!(!is_elevated_share_window(25, 320.0, 180.0, &displays));

        // Vertical right-click context menu at popup layer (101) is ignored.
        assert!(!is_elevated_share_window(101, 220.0, 260.0, &displays));

        // Top-most wide horizontal share strip or full-screen border at layer 101 triggers.
        assert!(is_elevated_share_window(101, 340.0, 40.0, &displays));
        assert!(is_elevated_share_window(101, 1920.0, 1080.0, &displays));
    }

    #[test]
    fn multi_display_fullscreen_matches_secondary_projector() {
        let displays = sample_displays();
        assert!(covers_any_display(1920.0, 1080.0, &displays, 0.98, 0.96));
        assert!(covers_any_display(1512.0, 982.0, &displays, 0.98, 0.96));
        assert!(!covers_any_display(1200.0, 800.0, &displays, 0.98, 0.96));
    }
}
