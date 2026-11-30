use core::ffi::c_void;
use lull_platform_api::DisplayInfo;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSAutoresizingMaskOptions, NSColor,
    NSRunningApplication, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView, NSWindow, NSWindowCollectionBehavior, NSWindowOrderingMode,
    NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize};
use std::sync::atomic::{AtomicI32, Ordering};

/// Above menu bar, Dock, and fullscreen Spaces, below the real macOS lock screen.
const K_CG_SCREEN_SAVER_WINDOW_LEVEL: isize = 1000;
/// Floating HUD capsule level (above normal & fullscreen windows).
const K_HUD_PANEL_LEVEL: isize = 101;
/// Top margin below menu bar for the Pre-Break HUD capsule (DESIGN.md Section 5.2.2).
const HUD_TOP_OFFSET_PX: f64 = 40.0;
const HUD_WIDTH: f64 = 248.0;
const HUD_HEIGHT: f64 = 34.0;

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
    fn CGMainDisplayID() -> u32;
    fn CGDisplayBounds(display: u32) -> CGRectRaw;
}

static PREVIOUS_APP_PID: AtomicI32 = AtomicI32::new(0);

/// Saves the currently frontmost application PID right before taking overlay focus.
pub fn remember_previous_frontmost_app() {
    let my_pid = std::process::id() as i32;
    if let Some(app) = NSWorkspace::sharedWorkspace().frontmostApplication() {
        let pid = app.processIdentifier();
        if pid > 0 && pid != my_pid {
            PREVIOUS_APP_PID.store(pid, Ordering::SeqCst);
        }
    }
}

/// Restores keyboard focus seamlessly to the app active before the break overlay appeared.
pub fn restore_previous_frontmost_app() {
    let pid = PREVIOUS_APP_PID.swap(0, Ordering::SeqCst);
    if pid > 0 {
        if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
            if let Some(mtm) = MainThreadMarker::new() {
                let ns_app = NSApplication::sharedApplication(mtm);
                unsafe {
                    let can_yield: bool =
                        msg_send![&*ns_app, respondsToSelector: sel!(yieldActivationToApplication:)];
                    if can_yield {
                        let _: () = msg_send![&*ns_app, yieldActivationToApplication: &*app];
                    }
                }
            }
            #[allow(deprecated)]
            let opts = NSApplicationActivationOptions::ActivateIgnoringOtherApps;
            let _ = app.activateWithOptions(opts);
        }
    }
}

/// Converts top-left CoreGraphics display coordinates into bottom-left AppKit screen coordinates.
fn cg_rect_to_appkit_rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    let primary = unsafe { CGDisplayBounds(CGMainDisplayID()) };
    let primary_h = primary.size.height;
    let appkit_y = primary_h - (y + h);
    NSRect::new(NSPoint::new(x, appkit_y), NSSize::new(w, h))
}

fn attach_vibrancy(win: &NSWindow, material: NSVisualEffectMaterial, corner_radius: f64) {
    let Some(content_view) = win.contentView() else {
        return;
    };
    let target_cls = class!(NSVisualEffectView);
    let already_has_vev = content_view
        .subviews()
        .iter()
        .any(|v| unsafe { msg_send![&*v, isKindOfClass: target_cls] });
    if already_has_vev {
        return;
    }

    let mtm = unsafe { MainThreadMarker::new_unchecked() };
    let bounds = content_view.bounds();
    let effect_view = NSVisualEffectView::initWithFrame(mtm.alloc(), bounds);
    effect_view.setMaterial(material);
    effect_view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    effect_view.setState(NSVisualEffectState::Active);
    effect_view.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    effect_view.setWantsLayer(true);

    if corner_radius > 0.0 {
        unsafe {
            let layer: *mut AnyObject = msg_send![&*effect_view, layer];
            if !layer.is_null() {
                let _: () = msg_send![layer, setCornerRadius: corner_radius];
                let _: () = msg_send![layer, setMasksToBounds: true];
            }
        }
    }

    let subviews = content_view.subviews();
    if let Some(first) = subviews.iter().next() {
        content_view.addSubview_positioned_relativeTo(
            &effect_view,
            NSWindowOrderingMode::Below,
            Some(&first),
        );
    } else {
        content_view.addSubview(&effect_view);
    }
}

/// Activates the accessory app and brings a regular window (such as Settings) to the front.
///
/// # Safety
/// Must be called on the main thread with a valid `NSWindow*`.
pub unsafe fn activate_app_and_focus_window(ns_window_ptr: *mut c_void) {
    let mtm = MainThreadMarker::new_unchecked();
    let app = NSApplication::sharedApplication(mtm);
    let responds_activate: bool = msg_send![&*app, respondsToSelector: sel!(activate)];
    if responds_activate {
        let _: () = msg_send![&*app, activate];
    } else {
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
    }
    if !ns_window_ptr.is_null() {
        let win: &NSWindow = &*(ns_window_ptr as *const NSWindow);
        win.makeKeyAndOrderFront(None);
    }
}

/// Configures the Pre-Break HUD capsule as a floating panel that never
/// interrupts Chinese IME candidate windows or steals editor focus.
///
/// # Safety
/// Must be called on the main thread with a valid `NSWindow*`.
pub unsafe fn configure_pre_break_hud(ns_window_ptr: *mut c_void, display: &DisplayInfo) {
    if ns_window_ptr.is_null() {
        return;
    }
    let win: &NSWindow = &*(ns_window_ptr as *const NSWindow);
    let mut mask = win.styleMask();
    mask |= NSWindowStyleMask::FullSizeContentView;
    win.setStyleMask(mask);
    win.setLevel(K_HUD_PANEL_LEVEL);
    win.setHidesOnDeactivate(false);
    win.setOpaque(false);
    win.setHasShadow(true);
    win.setBackgroundColor(Some(&NSColor::clearColor()));
    win.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );

    attach_vibrancy(win, NSVisualEffectMaterial::HUDWindow, HUD_HEIGHT / 2.0);

    let x = display.x + ((display.width - HUD_WIDTH) * 0.5).round();
    let y = display.y + HUD_TOP_OFFSET_PX;
    let rect = cg_rect_to_appkit_rect(x, y, HUD_WIDTH, HUD_HEIGHT);
    win.setFrame_display(rect, true);
    win.setIgnoresMouseEvents(false);
    win.setAlphaValue(1.0);
    // Order front without activating app or stealing keyboard/IME focus.
    win.orderFrontRegardless();
}

/// Configures a per-display Break Overlay window in pre-warmed invisible state (`alpha = 0`,
/// `ignoresMouseEvents = true`), positioned cleanly over `display` without triggering Space swipes.
///
/// # Safety
/// Must be called on the main thread with a valid `NSWindow*`.
pub unsafe fn configure_break_overlay_prewarm(ns_window_ptr: *mut c_void, display: &DisplayInfo) {
    if ns_window_ptr.is_null() {
        return;
    }
    let win: &NSWindow = &*(ns_window_ptr as *const NSWindow);
    let mut mask = win.styleMask();
    mask |= NSWindowStyleMask::FullSizeContentView;
    win.setStyleMask(mask);
    win.setLevel(K_CG_SCREEN_SAVER_WINDOW_LEVEL);
    win.setHidesOnDeactivate(false);
    win.setOpaque(false);
    win.setHasShadow(false);
    win.setBackgroundColor(Some(&NSColor::clearColor()));
    win.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );

    attach_vibrancy(win, NSVisualEffectMaterial::HUDWindow, 0.0);

    let rect = cg_rect_to_appkit_rect(display.x, display.y, display.width, display.height);
    win.setFrame_display(rect, true);
    win.setIgnoresMouseEvents(true);
    win.setAlphaValue(0.0);
    win.orderFrontRegardless();
}

/// Recursively locates the embedded `WKWebView` inside `contentView` and assigns it as
/// the window's `firstResponder` so keyboard events work immediately without a mouse click.
unsafe fn make_webview_first_responder(win: &NSWindow) {
    let Some(content_view) = win.contentView() else {
        return;
    };
    let wk_cls = objc2::runtime::AnyClass::get(c"WKWebView");
    let Some(wk_cls) = wk_cls else {
        return;
    };

    fn find_wk(view: &objc2_app_kit::NSView, target: &objc2::runtime::AnyClass) -> *mut AnyObject {
        let is_match: bool = unsafe { msg_send![view, isKindOfClass: target] };
        if is_match {
            return (view as *const objc2_app_kit::NSView) as *mut AnyObject;
        }
        for sub in view.subviews().iter() {
            let found = find_wk(&sub, target);
            if !found.is_null() {
                return found;
            }
        }
        std::ptr::null_mut()
    }

    let webview = find_wk(&content_view, wk_cls);
    if !webview.is_null() {
        let _: bool = msg_send![win, makeFirstResponder: webview];
    }
}

/// Ensures the accessory app is active, the overlay window is key, and its `WKWebView`
/// holds first-responder keyboard focus (crucial after NSMenu dismissal or initial page load).
///
/// # Safety
/// Must be called on the main thread with a valid `NSWindow*`.
pub unsafe fn focus_overlay_webview(ns_window_ptr: *mut c_void) {
    if ns_window_ptr.is_null() {
        return;
    }
    let win: &NSWindow = &*(ns_window_ptr as *const NSWindow);
    let mtm = MainThreadMarker::new_unchecked();
    let app = NSApplication::sharedApplication(mtm);
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    win.makeKeyAndOrderFront(None);
    make_webview_first_responder(win);
}

/// Smoothly reveals a Break Overlay over 300ms (or immediately if freshly spawned).
/// Primary overlay activates key focus so stray keystrokes never leak into the underlying editor.
///
/// # Safety
/// Must be called on the main thread with a valid `NSWindow*`.
pub unsafe fn reveal_break_overlay(
    ns_window_ptr: *mut c_void,
    display: &DisplayInfo,
    take_focus: bool,
    animate: bool,
) {
    if ns_window_ptr.is_null() {
        return;
    }
    let win: &NSWindow = &*(ns_window_ptr as *const NSWindow);
    let rect = cg_rect_to_appkit_rect(display.x, display.y, display.width, display.height);
    win.setFrame_display(rect, true);
    win.setIgnoresMouseEvents(false);
    win.orderFrontRegardless();

    if take_focus {
        remember_previous_frontmost_app();
        focus_overlay_webview(ns_window_ptr);
    }

    if animate {
        animate_window_alpha(win, 1.0, 0.30);
    } else {
        win.setAlphaValue(1.0);
    }
}

/// Immediately hides an overlay window (<10ms) for sudden meeting preemption or fail-safe escape.
///
/// # Safety
/// Must be called on the main thread with a valid `NSWindow*`.
pub unsafe fn hide_window_immediate(ns_window_ptr: *mut c_void) {
    if ns_window_ptr.is_null() {
        return;
    }
    let win: &NSWindow = &*(ns_window_ptr as *const NSWindow);
    win.setIgnoresMouseEvents(true);
    win.setAlphaValue(0.0);
    win.orderOut(None);
}

/// Smoothly fades out an overlay over 300ms before T+3s WebView teardown.
///
/// # Safety
/// Must be called on the main thread with a valid `NSWindow*`.
pub unsafe fn fade_out_overlay(ns_window_ptr: *mut c_void) {
    if ns_window_ptr.is_null() {
        return;
    }
    let win: &NSWindow = &*(ns_window_ptr as *const NSWindow);
    win.setIgnoresMouseEvents(true);
    animate_window_alpha(win, 0.0, 0.30);
}

unsafe fn animate_window_alpha(win: &NSWindow, target_alpha: f64, duration_sec: f64) {
    let ctx_cls = class!(NSAnimationContext);
    let _: () = msg_send![ctx_cls, beginGrouping];
    let current: *mut AnyObject = msg_send![ctx_cls, currentContext];
    if !current.is_null() {
        let _: () = msg_send![current, setDuration: duration_sec];
    }
    let animator: *mut AnyObject = msg_send![win, animator];
    if !animator.is_null() {
        let _: () = msg_send![animator, setAlphaValue: target_alpha];
    } else {
        win.setAlphaValue(target_alpha);
    }
    let _: () = msg_send![ctx_cls, endGrouping];
}
