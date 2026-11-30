use core::ffi::c_void;
use lull_platform_api::DisplayInfo;
use objc2::ffi::{
    objc_getAssociatedObject, objc_setAssociatedObject, OBJC_ASSOCIATION_RETAIN_NONATOMIC,
};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{class, define_class, msg_send, sel, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSAutoresizingMaskOptions, NSColor,
    NSRunningApplication, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView, NSWindow, NSWindowButton, NSWindowCollectionBehavior, NSWindowOrderingMode,
    NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{
    MainThreadMarker, NSNotification, NSNotificationCenter, NSPoint, NSRect, NSSize, NSString,
};
use std::cell::Cell;
use std::sync::atomic::{AtomicI32, Ordering};

const SETTINGS_HEADER_HEIGHT: f64 = 56.0;
const SETTINGS_TRAFFIC_LIGHT_LEFT: f64 = 16.0;

static TRAFFIC_LIGHT_KEEPER_KEY: u8 = 0;

struct TrafficLightKeeperIvars {
    window: *const NSWindow, // non-owning; associated object releases when window deallocates
    header_height: f64,
    left_inset: f64,
    applying: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = TrafficLightKeeperIvars]
    #[name = "LullTrafficLightKeeper"]
    struct LullTrafficLightKeeper;

    impl LullTrafficLightKeeper {
        #[unsafe(method(realign:))]
        fn realign(&self, _note: Option<&NSNotification>) {
            self.realign_now();
        }
    }
);

impl Drop for LullTrafficLightKeeper {
    fn drop(&mut self) {
        let nc = NSNotificationCenter::defaultCenter();
        unsafe {
            nc.removeObserver(self);
        }
    }
}

impl LullTrafficLightKeeper {
    fn new(
        mtm: MainThreadMarker,
        window: &NSWindow,
        header_height: f64,
        left_inset: f64,
    ) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(TrafficLightKeeperIvars {
            window: window as *const NSWindow,
            header_height,
            left_inset,
            applying: Cell::new(false),
        });
        let keeper: Retained<Self> = unsafe { msg_send![super(this), init] };

        let nc = NSNotificationCenter::defaultCenter();
        let names = [
            "NSWindowDidResizeNotification",
            "NSWindowDidEndLiveResizeNotification",
            "NSWindowDidBecomeKeyNotification",
            "NSWindowDidResignKeyNotification",
            "NSWindowDidExitFullScreenNotification",
            "NSWindowDidDeminiaturizeNotification",
        ];
        let win_obj: &AnyObject = window;
        for name in names {
            let ns_name = NSString::from_str(name);
            unsafe {
                nc.addObserver_selector_name_object(
                    &keeper,
                    sel!(realign:),
                    Some(&ns_name),
                    Some(win_obj),
                );
            }
        }
        if let Some(container) = window
            .standardWindowButton(NSWindowButton::CloseButton)
            .and_then(|b| unsafe { b.superview() })
            .and_then(|tb| unsafe { tb.superview() })
        {
            container.setPostsFrameChangedNotifications(true);
            let container_obj: &AnyObject = &container;
            let frame_note = NSString::from_str("NSViewFrameDidChangeNotification");
            unsafe {
                nc.addObserver_selector_name_object(
                    &keeper,
                    sel!(realign:),
                    Some(&frame_note),
                    Some(container_obj),
                );
            }
        }
        keeper.realign_now();
        keeper
    }

    fn realign_now(&self) {
        let ivars = self.ivars();
        if ivars.applying.get() || ivars.window.is_null() {
            return;
        }
        ivars.applying.set(true);
        let win: &NSWindow = unsafe { &*ivars.window };
        align_traffic_lights_on_window(win, ivars.header_height, ivars.left_inset);
        ivars.applying.set(false);
    }
}

fn align_traffic_lights_on_window(window: &NSWindow, header_height: f64, left_inset: f64) -> bool {
    let mask = window.styleMask();
    if !mask.contains(NSWindowStyleMask::Titled) || mask.contains(NSWindowStyleMask::FullScreen) {
        return false;
    }
    let (Some(close_btn), Some(mini_btn), Some(zoom_btn)) = (
        window.standardWindowButton(NSWindowButton::CloseButton),
        window.standardWindowButton(NSWindowButton::MiniaturizeButton),
        window.standardWindowButton(NSWindowButton::ZoomButton),
    ) else {
        return false;
    };
    let Some(titlebar_view) = (unsafe { close_btn.superview() }) else {
        return false;
    };
    let Some(container) = (unsafe { titlebar_view.superview() }) else {
        return false;
    };
    let Some(theme_frame) = (unsafe { container.superview() }) else {
        return false;
    };

    let mut c_frame = container.frame();
    let tf_bounds = theme_frame.bounds();
    let close_frame = close_btn.frame();
    if c_frame.size.height <= 0.0 || close_frame.size.height <= 0.0 {
        return false;
    }

    let target_origin_y = tf_bounds.size.height - header_height;
    if (c_frame.origin.y - target_origin_y).abs() > 0.5
        || (c_frame.size.height - header_height).abs() > 0.5
    {
        c_frame.origin.y = target_origin_y;
        c_frame.size.height = header_height;
        container.setFrame(c_frame);
    }

    let tb_bounds = titlebar_view.bounds();
    let top_inset = ((header_height - close_frame.size.height) / 2.0).round();
    let target_y = (tb_bounds.size.height - top_inset - close_frame.size.height).round();
    let raw_pitch = mini_btn.frame().origin.x - close_frame.origin.x;
    let pitch = if raw_pitch > 0.0 { raw_pitch } else { 20.0 };

    for (i, btn) in [close_btn, mini_btn, zoom_btn].into_iter().enumerate() {
        let mut bf = btn.frame();
        let target_x = left_inset + pitch * (i as f64);
        if (bf.origin.x - target_x).abs() > 0.5 || (bf.origin.y - target_y).abs() > 0.5 {
            bf.origin.x = target_x;
            bf.origin.y = target_y;
            btn.setFrame(bf);
        }
    }
    true
}

/// Aligns the Settings window traffic lights vertically on its 56px titlebar axis
/// without attaching an `NSToolbar` (keeping macOS 26 corners compact).
///
/// # Safety
/// Must be called on the main thread with a valid `NSWindow*`.
pub unsafe fn install_settings_traffic_light_keeper(ns_window_ptr: *mut c_void) -> bool {
    if ns_window_ptr.is_null() {
        return false;
    }
    let mtm = MainThreadMarker::new_unchecked();
    let window: &NSWindow = &*(ns_window_ptr as *const NSWindow);
    install_traffic_light_keeper_on_window(
        mtm,
        window,
        SETTINGS_HEADER_HEIGHT,
        SETTINGS_TRAFFIC_LIGHT_LEFT,
    )
}

fn install_traffic_light_keeper_on_window(
    mtm: MainThreadMarker,
    window: &NSWindow,
    header_height: f64,
    left_inset: f64,
) -> bool {
    if !window.styleMask().contains(NSWindowStyleMask::Titled)
        || window
            .standardWindowButton(NSWindowButton::CloseButton)
            .is_none()
    {
        return false;
    }
    let win_ptr = (window as *const NSWindow) as *mut AnyObject;
    let key_ptr = &raw const TRAFFIC_LIGHT_KEEPER_KEY as *const c_void;
    let existing = unsafe { objc_getAssociatedObject(win_ptr, key_ptr) };
    if !existing.is_null() {
        let keeper: &LullTrafficLightKeeper =
            unsafe { &*(existing as *const LullTrafficLightKeeper) };
        keeper.realign_now();
        return true;
    }
    let keeper = LullTrafficLightKeeper::new(mtm, window, header_height, left_inset);
    unsafe {
        objc_setAssociatedObject(
            win_ptr,
            key_ptr,
            Retained::as_ptr(&keeper) as *mut AnyObject,
            OBJC_ASSOCIATION_RETAIN_NONATOMIC,
        );
    }
    true
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use objc2::ClassType;
    use objc2_app_kit::{NSBackingStoreType, NSWindowTitleVisibility};

    #[test]
    fn settings_traffic_light_keeper_centers_in_56px_titlebar() {
        let Some(mtm) = MainThreadMarker::new() else {
            let _ = LullTrafficLightKeeper::class();
            return;
        };

        let mask = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable
            | NSWindowStyleMask::FullSizeContentView;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                mtm.alloc(),
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(640.0, 654.0)),
                mask,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        window.setTitlebarAppearsTransparent(true);
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.layoutIfNeeded();

        assert!(install_traffic_light_keeper_on_window(
            mtm,
            &window,
            SETTINGS_HEADER_HEIGHT,
            SETTINGS_TRAFFIC_LIGHT_LEFT
        ));

        let close_btn = window
            .standardWindowButton(NSWindowButton::CloseButton)
            .expect("close button");
        let mini_btn = window
            .standardWindowButton(NSWindowButton::MiniaturizeButton)
            .expect("mini button");
        let container = unsafe { close_btn.superview().unwrap().superview().unwrap() };
        let theme_frame = unsafe { container.superview().unwrap() };

        let top_gap = theme_frame.bounds().size.height
            - (container.frame().origin.y + container.frame().size.height);
        assert!(top_gap.abs() <= 0.5, "container top gap={top_gap}");

        let btn_in_win = close_btn.convertRect_toView(close_btn.bounds(), None);
        let center_y =
            window.frame().size.height - (btn_in_win.origin.y + btn_in_win.size.height / 2.0);
        assert!(
            (center_y - 28.0).abs() <= 0.5,
            "expected center_y ~28pt for 56px titlebar, got {center_y}"
        );
        assert!(
            (btn_in_win.origin.x - SETTINGS_TRAFFIC_LIGHT_LEFT).abs() <= 0.5,
            "expected left ~16pt, got {}",
            btn_in_win.origin.x
        );
        let pitch = mini_btn.frame().origin.x - close_btn.frame().origin.x;
        assert!((19.0..=25.0).contains(&pitch), "unexpected pitch={pitch}");

        window.setFrame_display(
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(580.0, 560.0)),
            false,
        );
        window.layoutIfNeeded();
        let after_in_win = close_btn.convertRect_toView(close_btn.bounds(), None);
        let after_center_y =
            window.frame().size.height - (after_in_win.origin.y + after_in_win.size.height / 2.0);
        assert!(
            (after_center_y - 28.0).abs() <= 0.5,
            "expected keeper to preserve center_y ~28pt after resize, got {after_center_y}"
        );
    }
}
