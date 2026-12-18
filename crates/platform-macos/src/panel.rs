use core::ffi::c_void;
use lull_core::Appearance;
use lull_platform_api::DisplayInfo;
use objc2::ffi::{
    objc_getAssociatedObject, objc_setAssociatedObject, OBJC_ASSOCIATION_RETAIN_NONATOMIC,
};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
use objc2::{class, define_class, msg_send, sel, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSAutoresizingMaskOptions, NSColor, NSEvent,
    NSRunningApplication, NSScreen, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
    NSVisualEffectState, NSVisualEffectView, NSWindow, NSWindowAnimationBehavior, NSWindowButton,
    NSWindowCollectionBehavior, NSWindowOrderingMode, NSWindowStyleMask, NSWorkspace,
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

fn rect_approx_eq(a: NSRect, b: NSRect, eps: f64) -> bool {
    (a.origin.x - b.origin.x).abs() <= eps
        && (a.origin.y - b.origin.y).abs() <= eps
        && (a.size.width - b.size.width).abs() <= eps
        && (a.size.height - b.size.height).abs() <= eps
}

/// Canonical Space/Fullscreen collection behavior so HUD and Break Overlays float over
/// regular desktops and native fullscreen Spaces without triggering Space switches.
/// Deliberately omits `Stationary` because combining `Stationary` with `CanJoinAllSpaces` on
/// an ordered-out window can cause SkyLight to pin its `CGWindowID` to a stale Space across
/// sleep/wake or Mission Control Space churn.
pub(crate) fn floating_collection_behavior() -> NSWindowCollectionBehavior {
    NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::FullScreenAuxiliary
        | NSWindowCollectionBehavior::IgnoresCycle
}

fn point_in_rect_inclusive(pt: NSPoint, rect: NSRect) -> bool {
    pt.x >= rect.origin.x
        && pt.x <= rect.origin.x + rect.size.width
        && pt.y >= rect.origin.y
        && pt.y <= rect.origin.y + rect.size.height
}

fn rect_intersection(a: NSRect, b: NSRect) -> Option<NSRect> {
    let min_x = a.origin.x.max(b.origin.x);
    let min_y = a.origin.y.max(b.origin.y);
    let max_x = (a.origin.x + a.size.width).min(b.origin.x + b.size.width);
    let max_y = (a.origin.y + a.size.height).min(b.origin.y + b.size.height);
    if max_x > min_x && max_y > min_y {
        Some(NSRect::new(
            NSPoint::new(min_x, min_y),
            NSSize::new(max_x - min_x, max_y - min_y),
        ))
    } else {
        None
    }
}

/// Checks whether a regular window frame has sufficient visible overlap (including a reachable
/// titlebar) with any connected display's `visibleFrame`. Returns a centered/clamped replacement
/// on the cursor's screen (or `screens[0]` fallback) if the window drifted off-screen or its
/// monitor was disconnected.
pub(crate) fn heal_window_frame_for_screens(
    frame: NSRect,
    screens: &[(NSRect, NSRect)],
    cursor: NSPoint,
) -> Option<NSRect> {
    if screens.is_empty() {
        return None;
    }
    let min_vis_w = frame.size.width.clamp(1.0, 64.0);
    let min_vis_h = frame.size.height.clamp(1.0, 64.0);
    let top_y = frame.origin.y + frame.size.height;
    let is_reachable = screens.iter().any(|&(_, vis)| {
        let vis_min_y = vis.origin.y;
        let vis_max_y = vis.origin.y + vis.size.height;
        let titlebar_reachable = top_y >= vis_min_y + 32.0 && top_y <= vis_max_y + 24.0;
        if !titlebar_reachable {
            return false;
        }
        rect_intersection(frame, vis)
            .is_some_and(|inter| inter.size.width >= min_vis_w && inter.size.height >= min_vis_h)
    });
    if is_reachable {
        return None;
    }

    let (_, vis) = screens
        .iter()
        .find(|&&(screen_frame, _)| point_in_rect_inclusive(cursor, screen_frame))
        .copied()
        .unwrap_or(screens[0]);

    let w = frame.size.width.min(vis.size.width).max(1.0);
    let h = frame.size.height.min(vis.size.height).max(1.0);
    let x = (vis.origin.x + (vis.size.width - w) * 0.5).round();
    let y = (vis.origin.y + (vis.size.height - h) * 0.5).round();
    Some(NSRect::new(NSPoint::new(x, y), NSSize::new(w, h)))
}

fn ensure_window_on_visible_screen(mtm: MainThreadMarker, win: &NSWindow) -> bool {
    let screens: Vec<(NSRect, NSRect)> = NSScreen::screens(mtm)
        .iter()
        .map(|s| (s.frame(), s.visibleFrame()))
        .collect();
    if let Some(healed) =
        heal_window_frame_for_screens(win.frame(), &screens, NSEvent::mouseLocation())
    {
        win.setFrame_display(healed, true);
        win.invalidateShadow();
        true
    } else {
        false
    }
}

/// Forces SkyLight to detach a stale Space binding by cycling through `MoveToActiveSpace`
/// (mutually exclusive with `CanJoinAllSpaces`) and restoring the window's original
/// `collectionBehavior`.
fn rebind_window_to_active_space(win: &NSWindow, make_key: bool) {
    let orig = win.collectionBehavior();
    let rebind = (orig
        - NSWindowCollectionBehavior::CanJoinAllSpaces
        - NSWindowCollectionBehavior::Stationary)
        | NSWindowCollectionBehavior::MoveToActiveSpace;
    win.setCollectionBehavior(rebind);
    win.orderOut(None);
    if make_key {
        win.makeKeyAndOrderFront(None);
    } else {
        win.orderFrontRegardless();
    }
    win.setCollectionBehavior(orig);
    win.invalidateShadow();
}

/// Activates Lull on macOS, preferring macOS 14+ Cooperative Activation `[NSApp activate]`
/// with fallback to `activateIgnoringOtherApps:` on older macOS versions.
fn activate_application(mtm: MainThreadMarker) {
    let app = NSApplication::sharedApplication(mtm);
    unsafe {
        let responds_activate: bool = msg_send![&*app, respondsToSelector: sel!(activate)];
        if responds_activate {
            let _: () = msg_send![&*app, activate];
        } else {
            #[allow(deprecated)]
            app.activateIgnoringOtherApps(true);
        }
    }
}

fn is_app_active_and_window_key(mtm: MainThreadMarker, win: &NSWindow) -> bool {
    let app = NSApplication::sharedApplication(mtm);
    app.isActive() && win.isKeyWindow()
}

fn should_assert_overlay_focus(is_visible: bool, is_active_and_key: bool) -> bool {
    is_visible && !is_active_and_key
}

fn apply_circular_corner_clip(view: &NSView, corner_radius: f64) {
    if corner_radius <= 0.0 {
        return;
    }
    view.setWantsLayer(true);
    unsafe {
        let layer: *mut AnyObject = msg_send![view, layer];
        if !layer.is_null() {
            let _: () = msg_send![layer, setCornerRadius: corner_radius];
            let _: () = msg_send![layer, setMasksToBounds: Bool::YES];
            let has_curve: bool = msg_send![layer, respondsToSelector: sel!(setCornerCurve:)];
            if has_curve {
                let circular = NSString::from_str("circular");
                let _: () = msg_send![layer, setCornerCurve: &*circular];
            }
        }
    }
}

/// Syncs an `NSWindow`'s native `NSAppearance` (`DarkAqua`, `Aqua`, or `nil` for System)
/// so behind-window `NSVisualEffectView` vibrancy matches Lull's resolved theme.
///
/// # Safety
/// Must be called on the main thread with a valid `NSWindow*`.
pub unsafe fn sync_window_appearance(ns_window_ptr: *mut c_void, appearance: Appearance) {
    if ns_window_ptr.is_null() {
        return;
    }
    let win: &NSWindow = &*(ns_window_ptr as *const NSWindow);
    apply_ns_window_appearance(win, appearance);
}

fn apply_ns_window_appearance(win: &NSWindow, appearance: Appearance) {
    let target_name = match appearance {
        Appearance::Dark => Some("NSAppearanceNameDarkAqua"),
        Appearance::Light => Some("NSAppearanceNameAqua"),
        Appearance::System => None,
    };
    unsafe {
        match target_name {
            Some(name) => {
                if let Some(cls) = AnyClass::get(c"NSAppearance") {
                    let ns_name = NSString::from_str(name);
                    let app_obj: *mut AnyObject = msg_send![cls, appearanceNamed: &*ns_name];
                    if !app_obj.is_null() {
                        let _: () = msg_send![win, setAppearance: app_obj];
                    }
                }
            }
            None => {
                let nil: *mut AnyObject = std::ptr::null_mut();
                let _: () = msg_send![win, setAppearance: nil];
            }
        }
    }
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
        apply_circular_corner_clip(&effect_view, corner_radius);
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

/// Activates the accessory app and brings a regular window (such as Settings) to the front,
/// self-healing hidden-app, miniaturized, off-screen, or stale-Space states after long uptime.
///
/// # Safety
/// Must be called on the main thread with a valid `NSWindow*`.
pub unsafe fn activate_app_and_focus_window(ns_window_ptr: *mut c_void) {
    let mtm = MainThreadMarker::new_unchecked();
    let app = NSApplication::sharedApplication(mtm);
    if app.isHidden() {
        app.unhideWithoutActivation();
    }
    if !ns_window_ptr.is_null() {
        let win: &NSWindow = &*(ns_window_ptr as *const NSWindow);
        if win.isMiniaturized() {
            win.deminiaturize(None);
        }
        ensure_window_on_visible_screen(mtm, win);
        activate_application(mtm);
        win.makeKeyAndOrderFront(None);
        if !win.isOnActiveSpace() || !win.isVisible() {
            rebind_window_to_active_space(win, true);
            activate_application(mtm);
        }
    } else {
        activate_application(mtm);
    }
}

/// Configures the Pre-Break HUD capsule while hidden so it never flashes at the default position
/// or before the first snapshot paints; call `reveal_pre_break_hud` once the WebView is painted.
///
/// # Safety
/// Must be called on the main thread with a valid `NSWindow*`.
pub unsafe fn configure_pre_break_hud(
    ns_window_ptr: *mut c_void,
    display: &DisplayInfo,
    appearance: Appearance,
) {
    if ns_window_ptr.is_null() {
        return;
    }
    let win: &NSWindow = &*(ns_window_ptr as *const NSWindow);
    configure_pre_break_hud_ns_window(win, display, appearance);
}

fn configure_pre_break_hud_ns_window(
    win: &NSWindow,
    display: &DisplayInfo,
    appearance: Appearance,
) {
    let mut mask = win.styleMask();
    if !mask.contains(NSWindowStyleMask::FullSizeContentView) {
        mask |= NSWindowStyleMask::FullSizeContentView;
        win.setStyleMask(mask);
    }
    if win.animationBehavior() != NSWindowAnimationBehavior::None {
        win.setAnimationBehavior(NSWindowAnimationBehavior::None);
    }
    if win.level() != K_HUD_PANEL_LEVEL {
        win.setLevel(K_HUD_PANEL_LEVEL);
    }
    win.setHidesOnDeactivate(false);
    if win.isOpaque() {
        win.setOpaque(false);
    }
    if !win.hasShadow() {
        win.setHasShadow(true);
    }
    win.setBackgroundColor(Some(&NSColor::clearColor()));
    let behavior = floating_collection_behavior();
    if win.collectionBehavior() != behavior {
        win.setCollectionBehavior(behavior);
    }

    apply_ns_window_appearance(win, appearance);

    let radius = HUD_HEIGHT / 2.0;
    attach_vibrancy(win, NSVisualEffectMaterial::HUDWindow, radius);
    if let Some(content_view) = win.contentView() {
        apply_circular_corner_clip(&content_view, radius);
    }

    let x = display.x + ((display.width - HUD_WIDTH) * 0.5).round();
    let y = display.y + HUD_TOP_OFFSET_PX;
    let rect = cg_rect_to_appkit_rect(x, y, HUD_WIDTH, HUD_HEIGHT);
    if !rect_approx_eq(win.frame(), rect, 0.5) {
        win.setFrame_display(rect, false);
    }
    win.setIgnoresMouseEvents(false);
    win.setAlphaValue(1.0);
    win.invalidateShadow();
}

/// Reveals the configured Pre-Break HUD capsule without activating Lull or stealing IME/editor focus.
///
/// # Safety
/// Must be called on the main thread with a valid `NSWindow*`.
pub unsafe fn reveal_pre_break_hud(ns_window_ptr: *mut c_void) {
    if ns_window_ptr.is_null() {
        return;
    }
    let mtm = MainThreadMarker::new_unchecked();
    let app = NSApplication::sharedApplication(mtm);
    if app.isHidden() {
        app.unhideWithoutActivation();
    }
    let win: &NSWindow = &*(ns_window_ptr as *const NSWindow);
    let behavior = floating_collection_behavior();
    if win.collectionBehavior() != behavior {
        win.setCollectionBehavior(behavior);
    }
    win.orderFrontRegardless();
    if !win.isOnActiveSpace() || !win.isVisible() {
        rebind_window_to_active_space(win, false);
    }
    win.invalidateShadow();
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
    configure_break_overlay_prewarm_ns_window(win, display);
    win.orderFrontRegardless();
}

fn configure_break_overlay_prewarm_ns_window(win: &NSWindow, display: &DisplayInfo) {
    let mut mask = win.styleMask();
    if !mask.contains(NSWindowStyleMask::FullSizeContentView) {
        mask |= NSWindowStyleMask::FullSizeContentView;
        win.setStyleMask(mask);
    }
    if win.animationBehavior() != NSWindowAnimationBehavior::None {
        win.setAnimationBehavior(NSWindowAnimationBehavior::None);
    }
    if win.level() != K_CG_SCREEN_SAVER_WINDOW_LEVEL {
        win.setLevel(K_CG_SCREEN_SAVER_WINDOW_LEVEL);
    }
    win.setHidesOnDeactivate(false);
    if win.isOpaque() {
        win.setOpaque(false);
    }
    if win.hasShadow() {
        win.setHasShadow(false);
    }
    win.setBackgroundColor(Some(&NSColor::clearColor()));
    let behavior = floating_collection_behavior();
    if win.collectionBehavior() != behavior {
        win.setCollectionBehavior(behavior);
    }

    // All break overlay themes are dark atmospheric veils; pin vibrancy to DarkAqua.
    apply_ns_window_appearance(win, Appearance::Dark);
    attach_vibrancy(win, NSVisualEffectMaterial::HUDWindow, 0.0);

    let rect = cg_rect_to_appkit_rect(display.x, display.y, display.width, display.height);
    if !rect_approx_eq(win.frame(), rect, 0.5) {
        win.setFrame_display(rect, false);
    }
    win.setIgnoresMouseEvents(true);
    win.setAlphaValue(0.0);
}

/// Recursively locates the embedded `WKWebView` inside `contentView` and assigns it as
/// the window's `firstResponder` so keyboard events work immediately without a mouse click.
unsafe fn make_webview_first_responder(win: &NSWindow) {
    let Some(content_view) = win.contentView() else {
        return;
    };
    let wk_cls = AnyClass::get(c"WKWebView");
    let Some(wk_cls) = wk_cls else {
        return;
    };

    fn find_wk(view: &NSView, target: &AnyClass) -> *mut AnyObject {
        let is_match: bool = unsafe { msg_send![view, isKindOfClass: target] };
        if is_match {
            return (view as *const NSView) as *mut AnyObject;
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
    activate_application(mtm);
    win.makeKeyAndOrderFront(None);
    make_webview_first_responder(win);
}

/// Re-asserts overlay keyboard focus only when the overlay is visible and not already active & key.
///
/// # Safety
/// Must be called on the main thread with a valid `NSWindow*`.
pub unsafe fn focus_overlay_webview_if_needed(ns_window_ptr: *mut c_void) -> bool {
    if ns_window_ptr.is_null() {
        return false;
    }
    let win: &NSWindow = &*(ns_window_ptr as *const NSWindow);
    let mtm = MainThreadMarker::new_unchecked();
    if !should_assert_overlay_focus(win.isVisible(), is_app_active_and_window_key(mtm, win)) {
        return false;
    }
    focus_overlay_webview(ns_window_ptr);
    true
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
    let mtm = MainThreadMarker::new_unchecked();
    let app = NSApplication::sharedApplication(mtm);
    if app.isHidden() {
        app.unhideWithoutActivation();
    }
    let win: &NSWindow = &*(ns_window_ptr as *const NSWindow);
    let behavior = floating_collection_behavior();
    if win.collectionBehavior() != behavior {
        win.setCollectionBehavior(behavior);
    }
    let rect = cg_rect_to_appkit_rect(display.x, display.y, display.width, display.height);
    if !rect_approx_eq(win.frame(), rect, 0.5) {
        win.setFrame_display(rect, true);
    }
    win.setIgnoresMouseEvents(false);
    win.orderFrontRegardless();
    if !win.isOnActiveSpace() || !win.isVisible() {
        rebind_window_to_active_space(win, false);
    }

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
    fn floating_collection_behavior_and_hud_overlay_native_config() {
        use lull_core::DisplayFingerprint;

        let behavior = floating_collection_behavior();
        assert!(behavior.contains(NSWindowCollectionBehavior::CanJoinAllSpaces));
        assert!(behavior.contains(NSWindowCollectionBehavior::FullScreenAuxiliary));
        assert!(!behavior.contains(NSWindowCollectionBehavior::Stationary));
        assert!(behavior.contains(NSWindowCollectionBehavior::IgnoresCycle));

        assert!(should_assert_overlay_focus(true, false));
        assert!(!should_assert_overlay_focus(false, false));
        assert!(!should_assert_overlay_focus(true, true));

        let a = NSRect::new(NSPoint::new(100.0, 200.0), NSSize::new(248.0, 34.0));
        let b = NSRect::new(NSPoint::new(100.4, 199.7), NSSize::new(248.2, 34.0));
        let c = NSRect::new(NSPoint::new(102.0, 200.0), NSSize::new(248.0, 34.0));
        assert!(rect_approx_eq(a, b, 0.5));
        assert!(!rect_approx_eq(a, c, 0.5));

        let app_cls = AnyClass::get(c"NSApplication").expect("NSApplication class");
        let win_cls = AnyClass::get(c"NSWindow").expect("NSWindow class");
        let has_activate: bool =
            unsafe { msg_send![app_cls, instancesRespondToSelector: sel!(activate)] };
        let has_legacy: bool = unsafe {
            msg_send![
                app_cls,
                instancesRespondToSelector: sel!(activateIgnoringOtherApps:)
            ]
        };
        let has_is_active: bool =
            unsafe { msg_send![app_cls, instancesRespondToSelector: sel!(isActive)] };
        let has_is_key: bool =
            unsafe { msg_send![win_cls, instancesRespondToSelector: sel!(isKeyWindow)] };
        assert!(has_activate || has_legacy);
        assert!(has_is_active);
        assert!(has_is_key);

        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };

        let display = DisplayInfo {
            display_id: 1,
            fingerprint: DisplayFingerprint {
                id: "builtin".into(),
                name: "Built-in".into(),
                is_builtin: true,
                is_virtual_or_airplay: false,
            },
            x: 0.0,
            y: 0.0,
            width: 1440.0,
            height: 900.0,
            is_primary: true,
        };

        let hud_win = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                mtm.alloc(),
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(HUD_WIDTH, HUD_HEIGHT)),
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        configure_pre_break_hud_ns_window(&hud_win, &display, Appearance::Dark);
        assert_eq!(hud_win.animationBehavior(), NSWindowAnimationBehavior::None);
        assert_eq!(hud_win.collectionBehavior(), behavior);
        assert!(!hud_win.isOpaque());
        assert!(hud_win.hasShadow());
        assert!(!hud_win.isVisible(), "HUD must stay hidden until reveal_pre_break_hud");

        let content_view = hud_win.contentView().expect("hud contentView");
        unsafe {
            let layer: *mut AnyObject = msg_send![&*content_view, layer];
            assert!(!layer.is_null(), "HUD contentView must be layer-backed");
            let radius: f64 = msg_send![layer, cornerRadius];
            let masks: bool = msg_send![layer, masksToBounds];
            assert!(
                (radius - 17.0).abs() < 0.01,
                "expected 17pt pill radius, got {radius}"
            );
            assert!(masks, "HUD contentView.layer must clip to bounds");
            let has_curve: bool = msg_send![layer, respondsToSelector: sel!(cornerCurve)];
            if has_curve {
                let curve: *const NSString = msg_send![layer, cornerCurve];
                assert!(!curve.is_null());
                assert_eq!((*curve).to_string(), "circular");
            }

            let dark_app: *mut AnyObject = msg_send![&*hud_win, appearance];
            assert!(!dark_app.is_null());
            let dark_name: *const NSString = msg_send![dark_app, name];
            assert_eq!((*dark_name).to_string(), "NSAppearanceNameDarkAqua");

            apply_ns_window_appearance(&hud_win, Appearance::Light);
            let light_app: *mut AnyObject = msg_send![&*hud_win, appearance];
            assert!(!light_app.is_null());
            let light_name: *const NSString = msg_send![light_app, name];
            assert_eq!((*light_name).to_string(), "NSAppearanceNameAqua");

            apply_ns_window_appearance(&hud_win, Appearance::System);
            let sys_app: *mut AnyObject = msg_send![&*hud_win, appearance];
            assert!(sys_app.is_null(), "System appearance should clear explicit NSAppearance");
        }

        let overlay_win = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                mtm.alloc(),
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1440.0, 900.0)),
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        configure_break_overlay_prewarm_ns_window(&overlay_win, &display);
        assert_eq!(overlay_win.animationBehavior(), NSWindowAnimationBehavior::None);
        assert_eq!(overlay_win.collectionBehavior(), behavior);
        assert!(!overlay_win.isOpaque());
        assert!(!overlay_win.hasShadow());
        assert!(overlay_win.ignoresMouseEvents());
        assert!((overlay_win.alphaValue() - 0.0).abs() < 0.001);
    }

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

    #[test]
    fn regular_window_offscreen_heal_and_space_rebind() {
        let screens = vec![
            (
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1440.0, 900.0)),
                NSRect::new(NSPoint::new(0.0, 48.0), NSSize::new(1440.0, 828.0)),
            ),
            (
                NSRect::new(NSPoint::new(1440.0, 0.0), NSSize::new(1920.0, 1080.0)),
                NSRect::new(NSPoint::new(1440.0, 0.0), NSSize::new(1920.0, 1055.0)),
            ),
        ];

        // On-screen window stays untouched.
        let on_primary = NSRect::new(NSPoint::new(200.0, 140.0), NSSize::new(640.0, 654.0));
        assert!(heal_window_frame_for_screens(
            on_primary,
            &screens,
            NSPoint::new(400.0, 500.0)
        )
        .is_none());

        // Window stranded on disconnected external display is centered on cursor screen.
        let disconnected = NSRect::new(NSPoint::new(4000.0, 200.0), NSSize::new(640.0, 654.0));
        let healed = heal_window_frame_for_screens(
            disconnected,
            &screens,
            NSPoint::new(2200.0, 600.0),
        )
        .expect("off-screen window should be healed");
        assert!(healed.origin.x >= 1440.0 && healed.origin.x + healed.size.width <= 3360.0);
        assert!(healed.origin.y >= 0.0 && healed.origin.y + healed.size.height <= 1055.0);

        // Window with titlebar buried below visible bottom is pulled back.
        let buried_top = NSRect::new(NSPoint::new(200.0, -610.0), NSSize::new(640.0, 654.0));
        assert!(heal_window_frame_for_screens(
            buried_top,
            &screens,
            NSPoint::new(400.0, 500.0)
        )
        .is_some());

        // Empty display list is a no-op.
        assert!(heal_window_frame_for_screens(
            disconnected,
            &[],
            NSPoint::new(0.0, 0.0)
        )
        .is_none());

        // Real NSWindow Space rebind preserves both floating and regular collectionBehavior.
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let floating_win = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                mtm.alloc(),
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(HUD_WIDTH, HUD_HEIGHT)),
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        let expected_floating = floating_collection_behavior();
        floating_win.setCollectionBehavior(expected_floating);
        rebind_window_to_active_space(&floating_win, false);
        assert_eq!(floating_win.collectionBehavior(), expected_floating);
        floating_win.orderOut(None);

        let regular_win = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                mtm.alloc(),
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(640.0, 654.0)),
                NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        let orig_regular = regular_win.collectionBehavior();
        rebind_window_to_active_space(&regular_win, true);
        assert_eq!(regular_win.collectionBehavior(), orig_regular);
        regular_win.orderOut(None);
    }
}
