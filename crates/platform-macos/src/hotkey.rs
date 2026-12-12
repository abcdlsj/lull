use core::ffi::c_void;
use lull_platform_api::PlatformEvent;
use std::mem::size_of;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::mpsc::Sender;
use std::sync::OnceLock;

const fn fourcc(bytes: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*bytes)
}

const K_EVENT_CLASS_KEYBOARD: u32 = fourcc(b"keyb");
const K_EVENT_HOT_KEY_PRESSED: u32 = 5;
const K_EVENT_PARAM_DIRECT_OBJECT: u32 = fourcc(b"----");
const TYPE_EVENT_HOT_KEY_ID: u32 = fourcc(b"hkid");

const HOTKEY_SIGNATURE: u32 = fourcc(b"LULL");
const HOTKEY_ID_DEFER: u32 = 1;

/// macOS virtual key code for `.` (`kVK_ANSI_Period`).
const KEYCODE_PERIOD: u32 = 0x2F;
/// Carbon modifier mask for Command (`cmdKey`).
const MODIFIER_CMD: u32 = 0x0100;

const NO_ERR: i32 = 0;
const EVENT_NOT_HANDLED_ERR: i32 = -9874;

#[repr(C)]
struct EventTypeSpec {
    event_class: u32,
    event_kind: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct EventHotKeyID {
    signature: u32,
    id: u32,
}

type EventHandlerUPP = extern "C" fn(
    next_handler: *mut c_void,
    event: *mut c_void,
    user_data: *mut c_void,
) -> i32;

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(
        in_target: *mut c_void,
        in_handler: EventHandlerUPP,
        in_num_types: usize,
        in_list: *const EventTypeSpec,
        in_user_data: *mut c_void,
        out_ref: *mut *mut c_void,
    ) -> i32;
    fn GetEventParameter(
        in_event: *mut c_void,
        in_name: u32,
        in_desired_type: u32,
        out_actual_type: *mut u32,
        in_buffer_size: usize,
        out_actual_size: *mut usize,
        out_data: *mut c_void,
    ) -> i32;
    fn RegisterEventHotKey(
        in_hot_key_code: u32,
        in_hot_key_modifiers: u32,
        in_hot_key_id: EventHotKeyID,
        in_target: *mut c_void,
        in_options: u32,
        out_ref: *mut *mut c_void,
    ) -> i32;
    fn UnregisterEventHotKey(in_hot_key: *mut c_void) -> i32;
}

static HOTKEY_TX: OnceLock<Sender<PlatformEvent>> = OnceLock::new();
static HANDLER_INSTALLED: AtomicBool = AtomicBool::new(false);
static DESIRED_ACTIVE: AtomicBool = AtomicBool::new(false);
static HOTKEY_REF: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

/// Stores the platform event sender used by the Carbon `Cmd + .` hotkey handler.
///
/// Unlike `CGEventTap`, Carbon `RegisterEventHotKey` requires neither Accessibility
/// nor Input Monitoring permissions, and cleanly consumes `Cmd + .` only while registered.
pub fn init(tx: Sender<PlatformEvent>) {
    let _ = HOTKEY_TX.set(tx);
}

/// Records the desired registration state of the `PreBreakCue` defer hotkey (`Cmd + .`).
///
/// Returns `true` when the desired state changed and the caller should invoke
/// [`sync_on_main_thread`] on the macOS main thread.
pub fn request_active(active: bool) -> bool {
    DESIRED_ACTIVE.swap(active, Ordering::AcqRel) != active
}

/// Reconciles the live Carbon `RegisterEventHotKey` handle with the desired state.
///
/// MUST be invoked on the macOS main thread (Carbon HIToolbox is not thread-safe).
pub fn sync_on_main_thread() {
    let want = DESIRED_ACTIVE.load(Ordering::Acquire);
    let current = HOTKEY_REF.load(Ordering::Acquire);

    if want {
        if !current.is_null() {
            return;
        }
        if !ensure_handler_installed_on_main_thread() {
            return;
        }
        let hotkey_id = EventHotKeyID {
            signature: HOTKEY_SIGNATURE,
            id: HOTKEY_ID_DEFER,
        };
        let mut out_ref: *mut c_void = null_mut();
        let status = unsafe {
            RegisterEventHotKey(
                KEYCODE_PERIOD,
                MODIFIER_CMD,
                hotkey_id,
                GetApplicationEventTarget(),
                0,
                &mut out_ref,
            )
        };
        if status == NO_ERR && !out_ref.is_null() {
            HOTKEY_REF.store(out_ref, Ordering::Release);
            tracing::debug!("registered PreBreakCue defer hotkey (Cmd+.)");
        } else {
            tracing::warn!(status, "failed to register PreBreakCue defer hotkey (Cmd+.)");
        }
    } else if !current.is_null() {
        HOTKEY_REF.store(null_mut(), Ordering::Release);
        let status = unsafe { UnregisterEventHotKey(current) };
        if status == NO_ERR {
            tracing::debug!("unregistered PreBreakCue defer hotkey (Cmd+.)");
        } else {
            tracing::warn!(status, "failed to unregister PreBreakCue defer hotkey (Cmd+.)");
        }
    }
}

fn ensure_handler_installed_on_main_thread() -> bool {
    if HANDLER_INSTALLED.load(Ordering::Acquire) {
        return true;
    }
    let spec = EventTypeSpec {
        event_class: K_EVENT_CLASS_KEYBOARD,
        event_kind: K_EVENT_HOT_KEY_PRESSED,
    };
    let mut handler_ref: *mut c_void = null_mut();
    let status = unsafe {
        InstallEventHandler(
            GetApplicationEventTarget(),
            hotkey_handler,
            1,
            &spec,
            null_mut(),
            &mut handler_ref,
        )
    };
    if status == NO_ERR {
        HANDLER_INSTALLED.store(true, Ordering::Release);
        true
    } else {
        tracing::warn!(status, "failed to install Carbon hotkey event handler");
        false
    }
}

extern "C" fn hotkey_handler(
    _next_handler: *mut c_void,
    event: *mut c_void,
    _user_data: *mut c_void,
) -> i32 {
    if event.is_null() {
        return EVENT_NOT_HANDLED_ERR;
    }

    let mut hk_id = EventHotKeyID {
        signature: 0,
        id: 0,
    };
    let status = unsafe {
        GetEventParameter(
            event,
            K_EVENT_PARAM_DIRECT_OBJECT,
            TYPE_EVENT_HOT_KEY_ID,
            null_mut(),
            size_of::<EventHotKeyID>(),
            null_mut(),
            (&mut hk_id as *mut EventHotKeyID).cast::<c_void>(),
        )
    };
    if status == NO_ERR
        && hk_id.signature == HOTKEY_SIGNATURE
        && hk_id.id == HOTKEY_ID_DEFER
    {
        if let Some(tx) = HOTKEY_TX.get() {
            let _ = tx.send(PlatformEvent::PreBreakDeferHotkey);
        }
        return NO_ERR;
    }

    EVENT_NOT_HANDLED_ERR
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_active_reports_only_state_transitions() {
        DESIRED_ACTIVE.store(false, Ordering::SeqCst);

        assert!(!request_active(false));
        assert!(request_active(true));
        assert!(!request_active(true));
        assert!(request_active(false));
        assert!(!request_active(false));
    }

    #[test]
    fn carbon_constants_match_hitoolbox_values() {
        assert_eq!(K_EVENT_CLASS_KEYBOARD, 0x6B65_7962);
        assert_eq!(K_EVENT_PARAM_DIRECT_OBJECT, 0x2D2D_2D2D);
        assert_eq!(TYPE_EVENT_HOT_KEY_ID, 0x686B_6964);
        assert_eq!(KEYCODE_PERIOD, 0x2F);
        assert_eq!(MODIFIER_CMD, 0x0100);
    }
}
