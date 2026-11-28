use crate::DaemonState;
use lull_core::{BreakKind, Language, Phase, UiSnapshot};
use lull_platform_api::DisplayProbe;
use std::sync::atomic::Ordering;
use tauri::image::Image;
use tauri::menu::{Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager};

pub const TRAY_ID: &str = "lull-tray";

const ID_STATUS: &str = "status";
const ID_BREAK_NOW: &str = "break_now";
const ID_PAUSE_30M: &str = "pause_30m";
const ID_PAUSE_1H: &str = "pause_1h";
const ID_PAUSE_UNTIL_UNPLUG: &str = "pause_until_unplug";
const ID_RESUME: &str = "resume";
const ID_TRUST_DISPLAY: &str = "trust_display";
const ID_SETTINGS: &str = "settings";
const ID_QUIT: &str = "quit";

const ICON_ACTIVE_BYTES: &[u8] = include_bytes!("../icons/tray-active.png");
const ICON_SUPPRESSED_BYTES: &[u8] = include_bytes!("../icons/tray-suppressed.png");

fn load_tray_image(suppressed: bool) -> Image<'static> {
    let bytes = if suppressed {
        ICON_SUPPRESSED_BYTES
    } else {
        ICON_ACTIVE_BYTES
    };
    Image::from_bytes(bytes).expect("embedded tray icon PNG must decode")
}

pub fn init_tray(app: &AppHandle) -> tauri::Result<()> {
    let state = app.state::<DaemonState>();
    let snap = state.snapshot();
    let menu = build_menu(app, &snap)?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(load_tray_image(false))
        .icon_as_template(true)
        .menu(&menu)
        .show_menu_on_left_click(true)
        .tooltip("Lull")
        .on_menu_event(|app, event| {
            handle_menu_action(app, event.id().as_ref());
        })
        .build(app)?;

    Ok(())
}

/// Synchronizes the monochrome template icon & minimal localized menu with current FSM state.
/// Only updates when the rendered signature actually changes to keep idle CPU near 0%.
pub fn sync_tray(app: &AppHandle, snap: &UiSnapshot) {
    let state = app.state::<DaemonState>();
    let is_suppressed = matches!(snap.phase, Phase::Suppressed | Phase::PostSuppressionGrace);

    let untrusted = find_first_untrusted_external(&state);
    let status_text = format_status_line(snap);
    let signature = format!(
        "{:?}|{}|{}|{}|{}",
        snap.language,
        is_suppressed,
        status_text,
        snap.manual_pause_remaining_sec.is_some(),
        untrusted
            .as_ref()
            .map(|(id, _)| id.as_str())
            .unwrap_or("none")
    );

    {
        let mut last = state.last_tray_signature.lock();
        if *last == signature {
            return;
        }
        *last = signature;
    }

    let app_clone = app.clone();
    let snap_clone = snap.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(tray) = app_clone.tray_by_id(TRAY_ID) else {
            return;
        };
        let state = app_clone.state::<DaemonState>();
        let prev_suppressed = state.tray_suppressed.swap(is_suppressed, Ordering::Relaxed);
        if prev_suppressed != is_suppressed {
            let _ = tray.set_icon(Some(load_tray_image(is_suppressed)));
            let _ = tray.set_icon_as_template(true);
        }
        if let Ok(menu) = build_menu(&app_clone, &snap_clone) {
            let _ = tray.set_menu(Some(menu));
        }
    });
}

fn find_first_untrusted_external(state: &DaemonState) -> Option<(String, String)> {
    let cfg = state.fsm.lock().config().clone();
    state
        .platform
        .list_displays()
        .into_iter()
        .find(|d| {
            !d.fingerprint.is_builtin
                && !d.fingerprint.is_virtual_or_airplay
                && !cfg.is_display_trusted(&d.fingerprint.id)
        })
        .map(|d| (d.fingerprint.id, d.fingerprint.name))
}

fn format_status_line(snap: &UiSnapshot) -> String {
    match snap.language {
        Language::Zh => match snap.phase {
            Phase::Focusing => {
                let mins = snap.next_break_in_sec.div_ceil(60).max(1);
                let label = match snap.break_kind {
                    BreakKind::Micro => "下次远眺",
                    BreakKind::Long => "下次长休",
                };
                format!("{label} · 约 {mins} 分钟后")
            }
            Phase::PreBreakCue => "即将进入护眼休息".to_string(),
            Phase::BreakLocked | Phase::BreakSkippable => "护眼休息进行中".to_string(),
            Phase::Suppressed => {
                let reason = snap
                    .suppression_reasons
                    .first()
                    .map(|r| r.summary_label(Language::Zh))
                    .unwrap_or_else(|| "防打扰静默中".to_string());
                format!("静默保护 · {reason}")
            }
            Phase::PostSuppressionGrace => {
                let mins = snap.grace_remaining_sec.div_ceil(60).max(1);
                format!("会后缓冲 · 约 {mins} 分钟后恢复")
            }
        },
        Language::En => match snap.phase {
            Phase::Focusing => {
                let mins = snap.next_break_in_sec.div_ceil(60).max(1);
                let label = match snap.break_kind {
                    BreakKind::Micro => "Next rest",
                    BreakKind::Long => "Next long break",
                };
                format!("{label} · ~{mins} min")
            }
            Phase::PreBreakCue => "Rest starting soon".to_string(),
            Phase::BreakLocked | Phase::BreakSkippable => "Resting eyes".to_string(),
            Phase::Suppressed => {
                let reason = snap
                    .suppression_reasons
                    .first()
                    .map(|r| r.summary_label(Language::En))
                    .unwrap_or_else(|| "Silenced".to_string());
                format!("Shield active · {reason}")
            }
            Phase::PostSuppressionGrace => {
                let mins = snap.grace_remaining_sec.div_ceil(60).max(1);
                format!("Soft landing · ~{mins} min")
            }
        },
    }
}

fn build_menu(app: &AppHandle, snap: &UiSnapshot) -> tauri::Result<Menu<tauri::Wry>> {
    let state = app.state::<DaemonState>();
    let en = snap.language == Language::En;

    let status_item = MenuItemBuilder::with_id(ID_STATUS, format_status_line(snap))
        .enabled(false)
        .build(app)?;

    let break_now_item = MenuItemBuilder::with_id(
        ID_BREAK_NOW,
        if en { "Take a Micro-Break Now" } else { "立即进入微休" },
    )
    .build(app)?;

    let has_external = state
        .platform
        .list_displays()
        .iter()
        .any(|d| !d.fingerprint.is_builtin);
    let mut pause_sub = SubmenuBuilder::new(app, if en { "Pause" } else { "暂停护眼" });
    if snap.phase == Phase::Suppressed && snap.manual_pause_remaining_sec.is_some()
        || snap.suppression_reasons.iter().any(|r| {
            matches!(
                r,
                lull_core::SuppressionReason::ManualPause
                    | lull_core::SuppressionReason::PausedUntilDisplayDisconnect
            )
        })
    {
        pause_sub = pause_sub
            .item(
                &MenuItemBuilder::with_id(
                    ID_RESUME,
                    if en { "Resume Now" } else { "立即恢复护眼" },
                )
                .build(app)?,
            )
            .separator();
    }
    pause_sub = pause_sub
        .item(
            &MenuItemBuilder::with_id(
                ID_PAUSE_30M,
                if en { "For 30 Minutes" } else { "暂停 30 分钟" },
            )
            .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id(
                ID_PAUSE_1H,
                if en { "For 1 Hour" } else { "暂停 1 小时" },
            )
            .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id(
                ID_PAUSE_UNTIL_UNPLUG,
                if en {
                    "Until External Display Unplugs"
                } else {
                    "直至当前外接屏断开"
                },
            )
            .enabled(has_external)
            .build(app)?,
        );
    let pause_submenu = pause_sub.build()?;

    let untrusted = find_first_untrusted_external(&state);
    let trust_item = match untrusted {
        Some((_, name)) => MenuItemBuilder::with_id(
            ID_TRUST_DISPLAY,
            if en {
                format!("Trust Display: {name}")
            } else {
                format!("信任外接屏：{name}")
            },
        )
        .build(app)?,
        None => MenuItemBuilder::with_id(
            ID_TRUST_DISPLAY,
            if en {
                "Trust External Display"
            } else {
                "信任当前外接显示器"
            },
        )
        .enabled(false)
        .build(app)?,
    };

    let settings_item = MenuItemBuilder::with_id(
        ID_SETTINGS,
        if en { "Preferences…" } else { "偏好设置…" },
    )
    .build(app)?;
    let quit_item =
        MenuItemBuilder::with_id(ID_QUIT, if en { "Quit Lull" } else { "退出 Lull" }).build(app)?;

    MenuBuilder::new(app)
        .item(&status_item)
        .separator()
        .item(&break_now_item)
        .item(&pause_submenu)
        .item(&trust_item)
        .separator()
        .item(&settings_item)
        .item(&quit_item)
        .build()
}

fn handle_menu_action(app: &AppHandle, id: &str) {
    tracing::info!(menu_id = id, "tray menu item clicked");
    let state = app.state::<DaemonState>();
    match id {
        ID_BREAK_NOW => {
            let now = state.now_ms();
            let cmds = state.fsm.lock().trigger_break_now(now, BreakKind::Micro);
            state.execute_commands(app, cmds);
        }
        ID_PAUSE_30M => {
            let now = state.now_ms();
            let cmds = state.fsm.lock().pause_for(now, 30 * 60);
            state.execute_commands(app, cmds);
        }
        ID_PAUSE_1H => {
            let now = state.now_ms();
            let cmds = state.fsm.lock().pause_for(now, 60 * 60);
            state.execute_commands(app, cmds);
        }
        ID_PAUSE_UNTIL_UNPLUG => {
            let now = state.now_ms();
            let ext_ids: Vec<String> = state
                .platform
                .list_displays()
                .into_iter()
                .filter(|d| !d.fingerprint.is_builtin)
                .map(|d| d.fingerprint.id)
                .collect();
            let cmds = state
                .fsm
                .lock()
                .pause_until_display_disconnect(now, ext_ids);
            state.execute_commands(app, cmds);
        }
        ID_RESUME => {
            state.fsm.lock().resume_manual_pause();
            let snap = state.snapshot();
            sync_tray(app, &snap);
        }
        ID_TRUST_DISPLAY => {
            if let Some((fp_id, _)) = find_first_untrusted_external(&state) {
                let _ = state.trust_display_fingerprint(fp_id);
                let snap = state.snapshot();
                sync_tray(app, &snap);
            }
        }
        ID_SETTINGS => {
            crate::windows::open_settings_window(app);
        }
        ID_QUIT => {
            crate::windows::destroy_all_ephemeral_windows(app);
            app.exit(0);
        }
        _ => {}
    }
}
