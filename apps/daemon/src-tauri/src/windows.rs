use crate::DaemonState;
use lull_core::UiSnapshot;
use lull_platform_api::{DisplayInfo, DisplayProbe, PlatformBackend};
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub const HUD_LABEL: &str = "hud";
pub const SETTINGS_LABEL: &str = "settings";

/// Emits the latest FSM snapshot to any currently alive WebViews (HUD / Overlays / Settings).
pub fn broadcast_snapshot(app: &AppHandle, snap: &UiSnapshot) {
    let _ = app.emit("lull://snapshot", snap);
}

/// Lazily creates or updates the non-activating top Pre-Break HUD capsule.
/// Built hidden (`visible(false)`) and revealed after the first snapshot paints via `reveal_hud`
/// (with a short Rust fallback timer so it never stalls).
pub fn show_pre_break_hud(app: &AppHandle, snap: &UiSnapshot) {
    let app_clone = app.clone();
    let snap_clone = snap.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_clone.get_webview_window(HUD_LABEL) {
            #[cfg(target_os = "macos")]
            if let Ok(ptr) = win.ns_window() {
                unsafe {
                    lull_platform_macos::panel::sync_window_appearance(ptr, snap_clone.appearance);
                }
            }
            let _ = win.emit("lull://snapshot", &snap_clone);
            return;
        }
        let state = app_clone.state::<DaemonState>();
        let Some(display) = state.platform.cursor_display() else {
            return;
        };

        let builder = WebviewWindowBuilder::new(
            &app_clone,
            HUD_LABEL,
            WebviewUrl::App("hud.html".into()),
        )
        .title("Lull")
        .inner_size(248.0, 34.0)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false);

        match builder.build() {
            Ok(win) => {
                #[cfg(target_os = "macos")]
                if let Ok(ptr) = win.ns_window() {
                    unsafe {
                        lull_platform_macos::panel::configure_pre_break_hud(
                            ptr,
                            &display,
                            snap_clone.appearance,
                        );
                    }
                }
                let _ = win.emit("lull://snapshot", &snap_clone);

                // Safety fallback: reveal promptly if WebView hasn't invoked `reveal_hud` yet.
                let fallback_app = app_clone.clone();
                thread::Builder::new()
                    .name("lull-hud-reveal-fallback".into())
                    .spawn(move || {
                        thread::sleep(Duration::from_millis(350));
                        if let Some(hud) = fallback_app.get_webview_window(HUD_LABEL) {
                            if !hud.is_visible().unwrap_or(true) {
                                reveal_pre_break_hud(&fallback_app);
                            }
                        }
                    })
                    .ok();
            }
            Err(e) => {
                tracing::error!(error = %e, "failed to create pre-break HUD window");
            }
        }
    });
}

/// Reveals the hidden Pre-Break HUD capsule without activating Lull or stealing IME/editor focus.
pub fn reveal_pre_break_hud(app: &AppHandle) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_clone.get_webview_window(HUD_LABEL) {
            #[cfg(target_os = "macos")]
            if let Ok(ptr) = win.ns_window() {
                unsafe {
                    lull_platform_macos::panel::reveal_pre_break_hud(ptr);
                }
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = win.show();
            }
        }
    });
}

/// Immediately closes and destroys the Pre-Break HUD WebView to keep idle RSS minimal.
pub fn hide_pre_break_hud(app: &AppHandle) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_clone.get_webview_window(HUD_LABEL) {
            #[cfg(target_os = "macos")]
            if let Ok(ptr) = win.ns_window() {
                unsafe {
                    lull_platform_macos::panel::hide_window_immediate(ptr);
                }
            }
            let _ = win.destroy();
        }
    });
}

/// Main-thread helper that builds pre-warmed overlay windows for every connected display.
/// Returns `true` if new windows were freshly built (vs. already pre-warmed).
fn ensure_overlays_built_on_main(app: &AppHandle) -> (Vec<DisplayInfo>, u32, bool) {
    let state = app.state::<DaemonState>();
    let displays = state.platform.list_displays();
    if displays.is_empty() {
        return (Vec::new(), 0, false);
    }

    let primary_id = state
        .platform
        .cursor_display()
        .map(|d| d.display_id)
        .unwrap_or(displays[0].display_id);

    {
        let existing = state.overlay_labels.lock();
        if existing.len() == displays.len()
            && !existing.is_empty()
            && existing
                .iter()
                .all(|lbl| app.get_webview_window(lbl).is_some())
        {
            return (displays, primary_id, false);
        }
    }

    // Tear down any stale overlays before rebuilding for the current display topology.
    let stale = std::mem::take(&mut *state.overlay_labels.lock());
    for lbl in stale {
        if let Some(win) = app.get_webview_window(&lbl) {
            let _ = win.destroy();
        }
    }

    let mut labels = Vec::with_capacity(displays.len());
    for (idx, disp) in displays.iter().enumerate() {
        let is_primary = disp.display_id == primary_id;
        let role = if is_primary { "primary" } else { "secondary" };
        let label = format!("overlay-{idx}");
        let url = format!("overlay.html?role={role}");

        let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(url.into()))
            .title("Lull")
            .position(disp.x, disp.y)
            .inner_size(disp.width.max(320.0), disp.height.max(240.0))
            .resizable(false)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .focused(false)
            .visible(false);

        match builder.build() {
            Ok(win) => {
                #[cfg(target_os = "macos")]
                if let Ok(ptr) = win.ns_window() {
                    unsafe {
                        lull_platform_macos::panel::configure_break_overlay_prewarm(ptr, disp);
                    }
                }
                labels.push(label);
            }
            Err(e) => {
                tracing::error!(label, error = %e, "failed to create overlay window");
            }
        }
    }

    *state.overlay_labels.lock() = labels;
    (displays, primary_id, true)
}

/// T-15s JIT Pre-Warm: spawns transparent (`alpha = 0`, `ignoresMouseEvents = true`)
/// overlay WebViews for every connected physical display so T-0 fade-in has 0ms flash.
pub fn prewarm_overlays(app: &AppHandle) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        let state = app_clone.state::<DaemonState>();
        state.overlay_gen.fetch_add(1, Ordering::SeqCst);
        let _ = ensure_overlays_built_on_main(&app_clone);
    });
}

/// T-0 reveal across all displays + independent Rust-native Watchdog Timer
/// (DESIGN.md Section 6.2.1: guarantees overlay destruction even if WebView freezes).
pub fn reveal_overlays_with_watchdog(app: &AppHandle, snap: &UiSnapshot, watchdog_sec: u32) {
    let state = app.state::<DaemonState>();
    let gen = state.overlay_gen.fetch_add(1, Ordering::SeqCst) + 1;

    let app_reveal = app.clone();
    let snap_reveal = snap.clone();
    let _ = app.run_on_main_thread(move || {
        let (displays, primary_id, freshly_built) = ensure_overlays_built_on_main(&app_reveal);
        let state = app_reveal.state::<DaemonState>();
        let labels = state.overlay_labels.lock().clone();

        for (idx, label) in labels.iter().enumerate() {
            if let (Some(win), Some(disp)) = (app_reveal.get_webview_window(label), displays.get(idx))
            {
                let is_primary = disp.display_id == primary_id;
                let _ = win.emit("lull://snapshot", &snap_reveal);
                #[cfg(target_os = "macos")]
                if let Ok(ptr) = win.ns_window() {
                    unsafe {
                        lull_platform_macos::panel::reveal_break_overlay(
                            ptr,
                            disp,
                            is_primary,
                            !freshly_built,
                        );
                    }
                }
                #[cfg(not(target_os = "macos"))]
                {
                    let _ = win.show();
                    if is_primary {
                        let _ = win.set_focus();
                    }
                }
            }
        }
    });

    // Re-assert keyboard focus on the primary overlay after NSMenu dismissal / initial
    // WKWebView navigation only if it is not already active and key.
    let app_focus = app.clone();
    thread::Builder::new()
        .name("lull-focus-assert".into())
        .spawn(move || {
            for delay_ms in [120u64, 320u64] {
                thread::sleep(Duration::from_millis(delay_ms));
                let state = app_focus.state::<DaemonState>();
                if state.overlay_gen.load(Ordering::SeqCst) != gen {
                    return;
                }
                focus_primary_overlay_internal(&app_focus, true);
            }
        })
        .ok();

    // Independent Rust Watchdog Thread (never relies on JS timers).
    let app_wd = app.clone();
    thread::Builder::new()
        .name("lull-watchdog".into())
        .spawn(move || {
            thread::sleep(Duration::from_secs(u64::from(watchdog_sec)));
            let state = app_wd.state::<DaemonState>();
            if state.overlay_gen.load(Ordering::SeqCst) == gen {
                tracing::warn!(
                    watchdog_sec,
                    "Rust watchdog expired; forcing immediate overlay teardown"
                );
                let _ = state.fsm.lock().emergency_failsafe();
                dismiss_overlays_immediately(&app_wd);
                let snap = state.snapshot();
                crate::tray::sync_tray(&app_wd, &snap);
            }
        })
        .ok();
}

/// Claims macOS key focus and WKWebView first-responder status on the primary overlay window.
pub fn focus_primary_overlay(app: &AppHandle) {
    focus_primary_overlay_internal(app, false);
}

fn focus_primary_overlay_internal(app: &AppHandle, only_if_needed: bool) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        let state = app_clone.state::<DaemonState>();
        let displays = state.platform.list_displays();
        let primary_id = state
            .platform
            .cursor_display()
            .map(|d| d.display_id)
            .or_else(|| displays.first().map(|d| d.display_id))
            .unwrap_or(0);
        let labels = state.overlay_labels.lock().clone();
        let primary_label = labels
            .iter()
            .enumerate()
            .find(|(idx, _)| {
                displays
                    .get(*idx)
                    .map(|d| d.display_id == primary_id)
                    .unwrap_or(*idx == 0)
            })
            .map(|(_, lbl)| lbl.clone())
            .or_else(|| labels.into_iter().next());

        if let Some(label) = primary_label {
            if let Some(win) = app_clone.get_webview_window(&label) {
                #[cfg(target_os = "macos")]
                if let Ok(ptr) = win.ns_window() {
                    unsafe {
                        if only_if_needed {
                            let _ =
                                lull_platform_macos::panel::focus_overlay_webview_if_needed(ptr);
                        } else {
                            lull_platform_macos::panel::focus_overlay_webview(ptr);
                        }
                    }
                }
                #[cfg(not(target_os = "macos"))]
                {
                    let _ = only_if_needed;
                    let _ = win.set_focus();
                }
            }
        }
    });
}

/// Immediately hides and destroys all overlay windows (<50ms) and restores previous app focus.
pub fn dismiss_overlays_immediately(app: &AppHandle) {
    let state = app.state::<DaemonState>();
    state.overlay_gen.fetch_add(1, Ordering::SeqCst);

    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        let state = app_clone.state::<DaemonState>();
        let labels = std::mem::take(&mut *state.overlay_labels.lock());
        for label in labels {
            if let Some(win) = app_clone.get_webview_window(&label) {
                #[cfg(target_os = "macos")]
                if let Ok(ptr) = win.ns_window() {
                    unsafe {
                        lull_platform_macos::panel::hide_window_immediate(ptr);
                    }
                }
                let _ = win.destroy();
            }
        }
        #[cfg(target_os = "macos")]
        lull_platform_macos::panel::restore_previous_frontmost_app();
    });
}

/// Smoothly fades out overlays, restores previous frontmost app focus immediately,
/// and destroys WebView instances after `delay_sec` (default 3s) so RSS returns to baseline.
pub fn fade_and_schedule_teardown(app: &AppHandle, delay_sec: u32) {
    let state = app.state::<DaemonState>();
    let gen = state.overlay_gen.fetch_add(1, Ordering::SeqCst) + 1;

    let app_fade = app.clone();
    let _ = app.run_on_main_thread(move || {
        let state = app_fade.state::<DaemonState>();
        #[cfg(target_os = "macos")]
        lull_platform_macos::panel::restore_previous_frontmost_app();

        let labels = state.overlay_labels.lock().clone();
        for label in labels {
            if let Some(win) = app_fade.get_webview_window(&label) {
                #[cfg(target_os = "macos")]
                if let Ok(ptr) = win.ns_window() {
                    unsafe {
                        lull_platform_macos::panel::fade_out_overlay(ptr);
                    }
                }
                #[cfg(not(target_os = "macos"))]
                {
                    let _ = win.hide();
                }
            }
        }
    });

    let app_td = app.clone();
    thread::Builder::new()
        .name("lull-teardown".into())
        .spawn(move || {
            thread::sleep(Duration::from_secs(u64::from(delay_sec)));
            let state = app_td.state::<DaemonState>();
            if state.overlay_gen.load(Ordering::SeqCst) != gen {
                return;
            }
            let app_inner = app_td.clone();
            let _ = app_td.run_on_main_thread(move || {
                let state = app_inner.state::<DaemonState>();
                if state.overlay_gen.load(Ordering::SeqCst) != gen {
                    return;
                }
                let labels = std::mem::take(&mut *state.overlay_labels.lock());
                for label in labels {
                    if let Some(win) = app_inner.get_webview_window(&label) {
                        let _ = win.destroy();
                    }
                }
            });
        })
        .ok();
}

/// Realigns overlay frames if displays are reconfigured mid-break without triggering suppression.
pub fn refresh_overlay_bounds(app: &AppHandle, displays: &[DisplayInfo]) {
    let app_clone = app.clone();
    let displays = displays.to_vec();
    let _ = app.run_on_main_thread(move || {
        let state = app_clone.state::<DaemonState>();
        let labels = state.overlay_labels.lock().clone();
        if labels.is_empty() {
            return;
        }
        for (idx, label) in labels.iter().enumerate() {
            if let (Some(win), Some(disp)) = (app_clone.get_webview_window(label), displays.get(idx))
            {
                #[cfg(target_os = "macos")]
                if let Ok(ptr) = win.ns_window() {
                    unsafe {
                        lull_platform_macos::panel::reveal_break_overlay(
                            ptr,
                            disp,
                            idx == 0,
                            false,
                        );
                    }
                }
                #[cfg(not(target_os = "macos"))]
                {
                    let _ = (win, disp);
                }
            }
        }
    });
}

fn tauri_theme(appearance: lull_core::Appearance) -> Option<tauri::Theme> {
    match appearance {
        lull_core::Appearance::System => None,
        lull_core::Appearance::Light => Some(tauri::Theme::Light),
        lull_core::Appearance::Dark => Some(tauri::Theme::Dark),
    }
}

/// Applies the configured Light / Dark / System window theme to the open Settings & HUD windows.
pub fn sync_settings_theme(app: &AppHandle, appearance: lull_core::Appearance) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_clone.get_webview_window(SETTINGS_LABEL) {
            let _ = win.set_theme(tauri_theme(appearance));
        }
        #[cfg(target_os = "macos")]
        if let Some(hud) = app_clone.get_webview_window(HUD_LABEL) {
            if let Ok(ptr) = hud.ns_window() {
                unsafe {
                    lull_platform_macos::panel::sync_window_appearance(ptr, appearance);
                }
            }
        }
    });
}

/// Reveals and focuses the Settings window cleanly once its first themed frame has painted.
pub fn reveal_settings_window(app: &AppHandle) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_clone.get_webview_window(SETTINGS_LABEL) {
            #[cfg(target_os = "macos")]
            if let Ok(ptr) = win.ns_window() {
                unsafe {
                    lull_platform_macos::panel::install_settings_traffic_light_keeper(ptr);
                    lull_platform_macos::panel::activate_app_and_focus_window(ptr);
                }
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = win.set_focus();
            }
        }
    });
}

/// Opens the declarative Settings window on-demand and activates the app so it always
/// rises above fullscreen or active foreground apps.
pub fn open_settings_window(app: &AppHandle) {
    open_settings_window_with_geometry(app, None);
}

/// Opens the declarative Settings window on-demand, optionally restoring exact
/// window geometry captured during a seamless auto-update handoff.
pub fn open_settings_window_with_geometry(
    app: &AppHandle,
    geometry: Option<crate::updater::WindowGeometry>,
) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        let appearance = app_clone.state::<DaemonState>().fsm.lock().config().appearance;
        if let Some(win) = app_clone.get_webview_window(SETTINGS_LABEL) {
            let _ = win.set_theme(tauri_theme(appearance));
            #[cfg(target_os = "macos")]
            if let Ok(ptr) = win.ns_window() {
                unsafe {
                    lull_platform_macos::panel::install_settings_traffic_light_keeper(ptr);
                    lull_platform_macos::panel::activate_app_and_focus_window(ptr);
                }
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = win.set_focus();
            }
            return;
        }
        #[allow(unused_mut)]
        let mut builder = WebviewWindowBuilder::new(
            &app_clone,
            SETTINGS_LABEL,
            WebviewUrl::App("settings.html".into()),
        )
        .title("Lull")
        .inner_size(640.0, 654.0)
        .min_inner_size(580.0, 560.0)
        .resizable(true)
        .theme(tauri_theme(appearance))
        .visible(false);

        if let Some(geom) = geometry.as_ref() {
            builder = builder
                .inner_size(f64::from(geom.width.max(580)), f64::from(geom.height.max(560)))
                .position(f64::from(geom.x), f64::from(geom.y));
        } else {
            builder = builder.center();
        }

        #[cfg(target_os = "macos")]
        {
            builder = builder
                .title_bar_style(tauri::TitleBarStyle::Overlay)
                .hidden_title(true);
        }

        match builder.build() {
            Ok(win) => {
                #[cfg(target_os = "macos")]
                if let Ok(ptr) = win.ns_window() {
                    unsafe {
                        lull_platform_macos::panel::install_settings_traffic_light_keeper(ptr);
                    }
                }
                if let Some(geom) = geometry.as_ref() {
                    if geom.maximized {
                        let _ = win.maximize();
                    }
                    if geom.fullscreen {
                        let _ = win.set_fullscreen(true);
                    }
                }

                // Safety fallback: reveal Settings even if the WebView ever stalls before `reveal_settings`.
                let fallback_app = app_clone.clone();
                thread::Builder::new()
                    .name("lull-settings-reveal-fallback".into())
                    .spawn(move || {
                        thread::sleep(Duration::from_millis(600));
                        if let Some(settings) = fallback_app.get_webview_window(SETTINGS_LABEL) {
                            if !settings.is_visible().unwrap_or(true) {
                                reveal_settings_window(&fallback_app);
                            }
                        }
                    })
                    .ok();
            }
            Err(e) => {
                tracing::error!(error = %e, "failed to create settings window");
            }
        }
    });
}

pub fn destroy_all_ephemeral_windows(app: &AppHandle) {
    hide_pre_break_hud(app);
    dismiss_overlays_immediately(app);
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_clone.get_webview_window(SETTINGS_LABEL) {
            let _ = win.destroy();
        }
    });
}
