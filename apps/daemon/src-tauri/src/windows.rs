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
pub fn show_pre_break_hud(app: &AppHandle, snap: &UiSnapshot) {
    let app_clone = app.clone();
    let snap_clone = snap.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_clone.get_webview_window(HUD_LABEL) {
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

        if let Ok(win) = builder.build() {
            #[cfg(target_os = "macos")]
            if let Ok(ptr) = win.ns_window() {
                unsafe {
                    lull_platform_macos::panel::configure_pre_break_hud(ptr, &display);
                }
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = win.show();
            }
            let _ = win.emit("lull://snapshot", &snap_clone);
        }
    });
}

/// Immediately closes and destroys the Pre-Break HUD WebView to keep idle RSS < 15 MB.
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

/// T-15s JIT Pre-Warm: spawns transparent (`alpha = 0`, `ignoresMouseEvents = true`)
/// overlay WebViews for every connected physical display so T-0 fade-in has 0ms flash.
pub fn prewarm_overlays(app: &AppHandle) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        let state = app_clone.state::<DaemonState>();
        // Bump generation so any pending T+3s teardown from a prior break is cancelled.
        state.overlay_gen.fetch_add(1, Ordering::SeqCst);

        // If overlays already exist, simply ensure they stay pre-warmed.
        {
            let existing = state.overlay_labels.lock();
            if !existing.is_empty()
                && existing
                    .iter()
                    .all(|lbl| app_clone.get_webview_window(lbl).is_some())
            {
                return;
            }
        }

        let displays = state.platform.list_displays();
        if displays.is_empty() {
            return;
        }

        let primary_id = state
            .platform
            .cursor_display()
            .map(|d| d.display_id)
            .unwrap_or(displays[0].display_id);

        let mut labels = Vec::with_capacity(displays.len());
        for (idx, disp) in displays.iter().enumerate() {
            let is_primary = disp.display_id == primary_id;
            let role = if is_primary { "primary" } else { "secondary" };
            let label = format!("overlay-{idx}");
            let url = format!("overlay.html?role={role}");

            if let Some(old) = app_clone.get_webview_window(&label) {
                let _ = old.destroy();
            }

            let builder = WebviewWindowBuilder::new(
                &app_clone,
                &label,
                WebviewUrl::App(url.into()),
            )
            .title("Lull")
            .inner_size(disp.width.max(320.0), disp.height.max(240.0))
            .resizable(false)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .focused(false)
            .visible(false);

            if let Ok(win) = builder.build() {
                #[cfg(target_os = "macos")]
                if let Ok(ptr) = win.ns_window() {
                    unsafe {
                        lull_platform_macos::panel::configure_break_overlay_prewarm(ptr, disp);
                    }
                }
                labels.push(label);
            }
        }

        *state.overlay_labels.lock() = labels;
    });
}

/// T-0 smooth fade-in across all displays + independent Rust-native Watchdog Timer
/// (DESIGN.md Section 6.2.1: guarantees overlay destruction even if WebView freezes).
pub fn reveal_overlays_with_watchdog(app: &AppHandle, snap: &UiSnapshot, watchdog_sec: u32) {
    let state = app.state::<DaemonState>();
    let gen = state.overlay_gen.fetch_add(1, Ordering::SeqCst) + 1;

    // Ensure overlays exist (e.g., when triggered manually via "立即进入微休").
    let needs_prewarm = {
        let labels = state.overlay_labels.lock();
        labels.is_empty()
            || labels
                .iter()
                .any(|lbl| app.get_webview_window(lbl).is_none())
    };
    if needs_prewarm {
        prewarm_overlays(app);
    }

    let app_reveal = app.clone();
    let snap_reveal = snap.clone();
    let _ = app.run_on_main_thread(move || {
        let state = app_reveal.state::<DaemonState>();
        let displays = state.platform.list_displays();
        let primary_id = state
            .platform
            .cursor_display()
            .map(|d| d.display_id)
            .or_else(|| displays.first().map(|d| d.display_id))
            .unwrap_or(0);

        let labels = state.overlay_labels.lock().clone();
        for (idx, label) in labels.iter().enumerate() {
            if let Some(win) = app_reveal.get_webview_window(label) {
                let is_primary = displays
                    .get(idx)
                    .map(|d| d.display_id == primary_id)
                    .unwrap_or(idx == 0);
                let _ = win.emit("lull://snapshot", &snap_reveal);
                #[cfg(target_os = "macos")]
                if let Ok(ptr) = win.ns_window() {
                    unsafe {
                        lull_platform_macos::panel::reveal_break_overlay(ptr, is_primary);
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
                let cmds = state.fsm.lock().emergency_failsafe();
                dismiss_overlays_immediately(&app_wd);
                let snap = state.snapshot();
                crate::tray::sync_tray(&app_wd, &snap);
                let _ = cmds;
            }
        })
        .ok();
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
/// and destroys WebView instances after `delay_sec` (default 3s) so RSS returns < 15 MB.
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
                        lull_platform_macos::panel::configure_break_overlay_prewarm(ptr, disp);
                        lull_platform_macos::panel::reveal_break_overlay(ptr, idx == 0);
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

/// Opens the declarative Settings window on-demand; destroyed automatically when closed.
pub fn open_settings_window(app: &AppHandle) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_clone.get_webview_window(SETTINGS_LABEL) {
            let _ = win.show();
            let _ = win.set_focus();
            return;
        }
        let builder = WebviewWindowBuilder::new(
            &app_clone,
            SETTINGS_LABEL,
            WebviewUrl::App("settings.html".into()),
        )
        .title("Lull 偏好设置")
        .inner_size(560.0, 620.0)
        .min_inner_size(500.0, 520.0)
        .resizable(true)
        .center();

        if let Ok(win) = builder.build() {
            #[cfg(target_os = "macos")]
            {
                use tauri::ActivationPolicy;
                let _ = app_clone.set_activation_policy(ActivationPolicy::Accessory);
            }
            let _ = win.show();
            let _ = win.set_focus();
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
