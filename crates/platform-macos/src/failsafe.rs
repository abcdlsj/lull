use core::ffi::c_void;
use lull_platform_api::PlatformEvent;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

const K_CG_SESSION_EVENT_TAP: u32 = 1;
const K_CG_HEAD_INSERT_EVENT_TAP: u32 = 0;
const K_CG_EVENT_TAP_OPTION_LISTEN_ONLY: u32 = 1;
const K_CG_EVENT_KEY_DOWN: u64 = 10;
const K_CG_EVENT_TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
const K_CG_EVENT_TAP_DISABLED_BY_USER_INPUT: u32 = 0xFFFF_FFFF;
const K_CG_KEYBOARD_EVENT_KEYCODE: u32 = 9;

const K_CG_EVENT_FLAG_MASK_SHIFT: u64 = 1 << 17;
const K_CG_EVENT_FLAG_MASK_CONTROL: u64 = 1 << 18;
const K_CG_EVENT_FLAG_MASK_ALTERNATE: u64 = 1 << 19;
const K_CG_EVENT_FLAG_MASK_COMMAND: u64 = 1 << 20;

const KEYCODE_ESCAPE: i64 = 0x35;
const KEYCODE_PERIOD: i64 = 0x2F;

static PRE_CUE_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn set_pre_cue_active(active: bool) {
    PRE_CUE_ACTIVE.store(active, Ordering::Relaxed);
}

type CGEventTapCallBack = extern "C" fn(
    proxy: *mut c_void,
    event_type: u32,
    event: *mut c_void,
    user_info: *mut c_void,
) -> *mut c_void;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: u64,
        callback: CGEventTapCallBack,
        user_info: *mut c_void,
    ) -> *mut c_void;
    fn CGEventTapEnable(tap: *mut c_void, enable: bool);
    fn CGEventGetFlags(event: *mut c_void) -> u64;
    fn CGEventGetIntegerValueField(event: *mut c_void, field: u32) -> i64;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFMachPortCreateRunLoopSource(
        allocator: *const c_void,
        port: *mut c_void,
        order: isize,
    ) -> *mut c_void;
    fn CFRunLoopGetCurrent() -> *mut c_void;
    fn CFRunLoopAddSource(rl: *mut c_void, source: *mut c_void, mode: *const c_void);
    fn CFRunLoopRun();
    static kCFRunLoopCommonModes: *const c_void;
}

struct TapState {
    tx: Sender<PlatformEvent>,
    failsafe_taps: Mutex<Vec<Instant>>,
    tap: AtomicPtr<c_void>,
}

/// Starts a listen-only event tap for:
/// 1. Hardware Fail-Safe chord: `Ctrl + Opt + Cmd + Shift + Esc` tapped 3x within 2s
///    (impossible to trigger by muscle memory; destroys all overlays directly from Rust).
/// 2. Pre-Break HUD defer hotkey: `Cmd + .` (only active during the 15s `PreBreakCue` window).
///
/// If Input Monitoring permission is not granted, exits silently with zero errors;
/// the Break Overlay still handles in-window keyboard shortcuts and the Rust Watchdog remains active.
pub fn start_failsafe_monitor(tx: Sender<PlatformEvent>) {
    thread::Builder::new()
        .name("lull-failsafe-tap".into())
        .spawn(move || {
            let state = Box::into_raw(Box::new(TapState {
                tx,
                failsafe_taps: Mutex::new(Vec::with_capacity(4)),
                tap: AtomicPtr::new(std::ptr::null_mut()),
            })) as *mut c_void;

            let mask = 1u64 << K_CG_EVENT_KEY_DOWN;
            let tap = unsafe {
                CGEventTapCreate(
                    K_CG_SESSION_EVENT_TAP,
                    K_CG_HEAD_INSERT_EVENT_TAP,
                    K_CG_EVENT_TAP_OPTION_LISTEN_ONLY,
                    mask,
                    event_tap_callback,
                    state,
                )
            };
            if tap.is_null() {
                // Permission not granted; clean up and degrade gracefully.
                unsafe {
                    drop(Box::from_raw(state as *mut TapState));
                }
                return;
            }

            unsafe {
                (* (state as *const TapState))
                    .tap
                    .store(tap, Ordering::Release);
                let source = CFMachPortCreateRunLoopSource(std::ptr::null(), tap, 0);
                if source.is_null() {
                    drop(Box::from_raw(state as *mut TapState));
                    return;
                }
                let rl = CFRunLoopGetCurrent();
                CFRunLoopAddSource(rl, source, kCFRunLoopCommonModes);
                CGEventTapEnable(tap, true);
                CFRunLoopRun();
            }
        })
        .ok();
}

extern "C" fn event_tap_callback(
    _proxy: *mut c_void,
    event_type: u32,
    event: *mut c_void,
    user_info: *mut c_void,
) -> *mut c_void {
    if event_type == K_CG_EVENT_TAP_DISABLED_BY_TIMEOUT
        || event_type == K_CG_EVENT_TAP_DISABLED_BY_USER_INPUT
    {
        if !user_info.is_null() {
            let state = unsafe { &*(user_info as *const TapState) };
            let tap = state.tap.load(Ordering::Acquire);
            if !tap.is_null() {
                unsafe {
                    CGEventTapEnable(tap, true);
                }
            }
        }
        return event;
    }

    if event_type as u64 != K_CG_EVENT_KEY_DOWN || event.is_null() || user_info.is_null() {
        return event;
    }

    let flags = unsafe { CGEventGetFlags(event) };
    let keycode = unsafe { CGEventGetIntegerValueField(event, K_CG_KEYBOARD_EVENT_KEYCODE) };
    let state = unsafe { &*(user_info as *const TapState) };

    let all_four_mods = K_CG_EVENT_FLAG_MASK_SHIFT
        | K_CG_EVENT_FLAG_MASK_CONTROL
        | K_CG_EVENT_FLAG_MASK_ALTERNATE
        | K_CG_EVENT_FLAG_MASK_COMMAND;

    // 1. Hardware Fail-Safe: Ctrl+Opt+Cmd+Shift+Esc 3x within 2s
    if keycode == KEYCODE_ESCAPE && (flags & all_four_mods) == all_four_mods {
        let now = Instant::now();
        let mut taps = state.failsafe_taps.lock();
        taps.retain(|t| now.duration_since(*t) <= Duration::from_secs(2));
        taps.push(now);
        if taps.len() >= 3 {
            taps.clear();
            let _ = state.tx.send(PlatformEvent::EmergencyFailSafeChord);
        }
        return event;
    }

    // 2. Pre-Break HUD defer hotkey: Cmd+. (without other modifiers) while PreBreakCue is active
    let cmd_only = (flags & K_CG_EVENT_FLAG_MASK_COMMAND) != 0
        && (flags & (K_CG_EVENT_FLAG_MASK_SHIFT | K_CG_EVENT_FLAG_MASK_CONTROL | K_CG_EVENT_FLAG_MASK_ALTERNATE)) == 0;
    if PRE_CUE_ACTIVE.load(Ordering::Relaxed) && keycode == KEYCODE_PERIOD && cmd_only {
        let _ = state.tx.send(PlatformEvent::PreBreakDeferHotkey);
    }

    event
}
