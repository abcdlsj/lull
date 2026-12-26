mod tray;
mod updater;
mod windows;

use lull_core::{BreakKind, Command, Config, FsmEngine, Phase, RuntimeState, UiSnapshot};
use lull_platform_api::{DisplayInfo, DisplayProbe, IdleProbe, PlatformBackend, PlatformEvent};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::Mutex;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, RunEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use updater::{UpdateHandoffPayload, UpdateManager, UpdatePhase, UpdateStatus};

#[cfg(target_os = "macos")]
type PlatformImpl = lull_platform_macos::MacOsPlatform;

#[cfg(not(target_os = "macos"))]
type PlatformImpl = lull_platform_windows::WindowsPlatformStub;

pub struct DaemonState {
    pub started_at: Instant,
    pub fsm: Mutex<FsmEngine>,
    pub platform: Arc<PlatformImpl>,
    pub updater: Arc<UpdateManager>,
    pub config_path: PathBuf,
    pub config_load_error: Mutex<Option<String>>,
    pub runtime_state_path: PathBuf,
    pub overlay_gen: AtomicU64,
    pub snapshot_seq: AtomicU64,
    pub overlay_labels: Mutex<Vec<String>>,
    pub tray_suppressed: AtomicBool,
    pub last_tray_signature: Mutex<String>,
    _config_watcher: Mutex<Option<RecommendedWatcher>>,
}

impl DaemonState {
    pub fn now_ms(&self) -> u64 {
        self.started_at.elapsed().as_millis() as u64
    }

    pub fn snapshot(&self) -> UiSnapshot {
        // Numbered while the FSM lock is held, so a higher seq always reflects
        // a state at least as new as a lower one.
        let fsm = self.fsm.lock();
        let mut snap = fsm.snapshot(self.now_ms());
        snap.seq = self.snapshot_seq.fetch_add(1, Ordering::Relaxed) + 1;
        snap
    }

    pub fn persist_config(&self, cfg: &Config) -> anyhow::Result<()> {
        if let Some(err) = self.config_load_error.lock().as_ref() {
            anyhow::bail!(
                "refusing to overwrite {} while existing config has a parse error: {err}",
                self.config_path.display()
            );
        }
        cfg.save_to(&self.config_path)
    }

    pub fn trust_display_fingerprint(&self, fingerprint: String) -> anyhow::Result<Config> {
        let mut cfg = self.fsm.lock().config().clone();
        cfg.trust_display(fingerprint);
        self.persist_config(&cfg)?;
        self.fsm.lock().update_config(cfg.clone());
        Ok(cfg)
    }

    pub fn untrust_display_fingerprint(&self, fingerprint: &str) -> anyhow::Result<Config> {
        let mut cfg = self.fsm.lock().config().clone();
        cfg.suppression
            .trusted_displays
            .retain(|id| id != fingerprint);
        self.persist_config(&cfg)?;
        self.fsm.lock().update_config(cfg.clone());
        Ok(cfg)
    }

    pub fn execute_commands(&self, app: &AppHandle, cmds: Vec<Command>) {
        let snap = self.snapshot();

        // Toggle high-frequency cadence during PreBreakCue, and dynamically register
        // the zero-permission `Cmd + .` defer hotkey only while defer is actually available.
        let in_pre_cue = snap.phase == Phase::PreBreakCue;
        self.platform.set_high_freq_cadence(in_pre_cue);
        #[cfg(target_os = "macos")]
        {
            let defer_hotkey_active = in_pre_cue && snap.can_defer;
            if self
                .platform
                .request_pre_cue_hotkey_active(defer_hotkey_active)
            {
                let platform = Arc::clone(&self.platform);
                let _ = app.run_on_main_thread(move || {
                    platform.sync_pre_cue_hotkey_on_main_thread();
                });
            }
        }

        for cmd in cmds {
            match cmd {
                Command::PreWarmOverlays { .. } => {
                    windows::prewarm_overlays(app);
                }
                Command::ShowPreBreakHud { .. } => {
                    windows::show_pre_break_hud(app, &snap);
                }
                Command::HidePreBreakHud => {
                    windows::hide_pre_break_hud(app);
                }
                Command::EnterBreakOverlay { watchdog_sec, .. } => {
                    windows::reveal_overlays_with_watchdog(app, &snap, watchdog_sec);
                }
                Command::UnlockBreakOverlay { .. } => {
                    windows::broadcast_snapshot(app, &snap);
                }
                Command::DismissOverlaysImmediately { .. } => {
                    windows::dismiss_overlays_immediately(app);
                }
                Command::ScheduleOverlayTeardown { delay_sec } => {
                    windows::fade_and_schedule_teardown(app, delay_sec);
                }
                Command::PersistRuntimeState(runtime) => {
                    let _ = runtime.save_to(&self.runtime_state_path);
                }
            }
        }

        // Keep any visible overlay/HUD/settings window synced with the latest 1 Hz tick.
        if matches!(
            snap.phase,
            Phase::PreBreakCue | Phase::BreakLocked | Phase::BreakSkippable
        ) || app.get_webview_window(windows::SETTINGS_LABEL).is_some()
        {
            windows::broadcast_snapshot(app, &snap);
        }

        tray::sync_tray(app, &snap);
    }
}

#[cfg(target_os = "macos")]
use lull_platform_macos::apps::ResolvedAppInfo;
#[cfg(target_os = "macos")]
use lull_platform_macos::window::BuiltinShieldApp;

#[cfg(not(target_os = "macos"))]
#[derive(Debug, Clone, Serialize)]
struct ResolvedAppInfo {
    bundle_id: String,
    name: String,
    icon_data_url: Option<String>,
    installed: bool,
}

#[cfg(not(target_os = "macos"))]
#[derive(Debug, Clone, Serialize)]
struct BuiltinShieldApp {
    name_zh: &'static str,
    name_en: &'static str,
    category: &'static str,
    keywords: &'static str,
}

#[derive(Debug, Serialize)]
struct SettingsPayload {
    config: Config,
    config_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    config_error: Option<String>,
    displays: Vec<DisplayInfo>,
    presentation_app_infos: Vec<ResolvedAppInfo>,
    builtin_shield_apps: Vec<BuiltinShieldApp>,
    snapshot: UiSnapshot,
}

#[tauri::command]
fn get_snapshot(state: tauri::State<'_, DaemonState>) -> UiSnapshot {
    state.snapshot()
}

#[tauri::command]
fn defer_pre_break(app: AppHandle, state: tauri::State<'_, DaemonState>) -> UiSnapshot {
    let cmds = state.fsm.lock().defer_pre_break();
    state.execute_commands(&app, cmds);
    state.snapshot()
}

#[tauri::command]
fn submit_unlock_key(
    app: AppHandle,
    state: tauri::State<'_, DaemonState>,
    ch: String,
) -> UiSnapshot {
    let mut cmds = Vec::new();
    if let Some(c) = ch.chars().next() {
        cmds = state.fsm.lock().submit_unlock_key(c);
    }
    state.execute_commands(&app, cmds);
    let snap = state.snapshot();
    windows::broadcast_snapshot(&app, &snap);
    snap
}

#[tauri::command]
fn complete_hold_esc(app: AppHandle, state: tauri::State<'_, DaemonState>) -> UiSnapshot {
    let cmds = state.fsm.lock().complete_hold_esc();
    state.execute_commands(&app, cmds);
    state.snapshot()
}

#[tauri::command]
fn trigger_emergency_failsafe(app: AppHandle, state: tauri::State<'_, DaemonState>) -> UiSnapshot {
    let cmds = state.fsm.lock().emergency_failsafe();
    state.execute_commands(&app, cmds);
    state.snapshot()
}

#[tauri::command]
fn trigger_break_now(
    app: AppHandle,
    state: tauri::State<'_, DaemonState>,
    kind: BreakKind,
) -> UiSnapshot {
    let now = state.now_ms();
    let cmds = state.fsm.lock().trigger_break_now(now, kind);
    state.execute_commands(&app, cmds);
    state.snapshot()
}

#[tauri::command]
fn claim_overlay_focus(app: AppHandle) {
    windows::focus_primary_overlay(&app);
}

#[tauri::command]
fn reveal_hud(app: AppHandle) {
    windows::reveal_pre_break_hud(&app);
}

#[tauri::command]
fn reveal_settings(app: AppHandle) {
    windows::reveal_settings_window(&app);
}

fn sync_launch_at_login_from_os(app: &AppHandle, state: &DaemonState) -> Config {
    let mut config = state.fsm.lock().config().clone();
    match app.autolaunch().is_enabled() {
        Ok(actual) if actual != config.launch_at_login => {
            config.launch_at_login = actual;
            state.fsm.lock().update_config(config.clone());
            if let Err(err) = state.persist_config(&config) {
                tracing::warn!(error = %err, "failed to persist synced launch_at_login state");
            }
        }
        Ok(_) => {}
        Err(err) => {
            tracing::warn!(error = %err, "failed to query autolaunch state");
        }
    }
    config
}

#[tauri::command]
fn get_settings_payload(app: AppHandle, state: tauri::State<'_, DaemonState>) -> SettingsPayload {
    let config = sync_launch_at_login_from_os(&app, &state);
    #[cfg(target_os = "macos")]
    let presentation_app_infos =
        lull_platform_macos::apps::resolve_apps_by_bundle_ids(&config.suppression.presentation_apps);
    #[cfg(not(target_os = "macos"))]
    let presentation_app_infos = config
        .suppression
        .presentation_apps
        .iter()
        .map(|bid| ResolvedAppInfo {
            bundle_id: bid.clone(),
            name: bid.rsplit('.').next().unwrap_or(bid).to_string(),
            icon_data_url: None,
            installed: false,
        })
        .collect();

    #[cfg(target_os = "macos")]
    let builtin_shield_apps = lull_platform_macos::window::builtin_shield_apps().to_vec();
    #[cfg(not(target_os = "macos"))]
    let builtin_shield_apps = Vec::new();

    SettingsPayload {
        config,
        config_path: state.config_path.display().to_string(),
        config_error: state.config_load_error.lock().clone(),
        displays: state.platform.list_displays(),
        presentation_app_infos,
        builtin_shield_apps,
        snapshot: state.snapshot(),
    }
}

#[tauri::command]
fn resolve_dropped_apps(paths: Vec<String>) -> Vec<ResolvedAppInfo> {
    #[cfg(target_os = "macos")]
    {
        lull_platform_macos::apps::resolve_apps_from_paths(&paths)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = paths;
        Vec::new()
    }
}

#[tauri::command]
async fn pick_presentation_apps(app: AppHandle) -> Result<Vec<ResolvedAppInfo>, String> {
    #[cfg(target_os = "macos")]
    {
        let (tx, rx) = mpsc::channel();
        app.run_on_main_thread(move || {
            let picked = lull_platform_macos::apps::pick_apps_on_main_thread();
            let _ = tx.send(picked);
        })
        .map_err(|e| e.to_string())?;
        tauri::async_runtime::spawn_blocking(move || rx.recv().unwrap_or_default())
            .await
            .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        Ok(Vec::new())
    }
}

#[tauri::command]
fn save_config(
    app: AppHandle,
    state: tauri::State<'_, DaemonState>,
    config: Config,
) -> Result<Config, String> {
    let clean = config.sanitized();
    let prev_launch = state.fsm.lock().config().launch_at_login;
    let actual_launch = app.autolaunch().is_enabled().unwrap_or(prev_launch);
    if clean.launch_at_login != actual_launch {
        let res = if clean.launch_at_login {
            app.autolaunch().enable()
        } else {
            app.autolaunch().disable()
        };
        res.map_err(|e| format!("failed to update launch at login: {e}"))?;
    }
    state
        .persist_config(&clean)
        .map_err(|e| e.to_string())?;
    state.fsm.lock().update_config(clean.clone());
    windows::sync_settings_theme(&app, clean.appearance);
    let snap = state.snapshot();
    tray::sync_tray(&app, &snap);
    windows::broadcast_snapshot(&app, &snap);
    Ok(clean)
}

#[tauri::command]
fn trust_display(
    app: AppHandle,
    state: tauri::State<'_, DaemonState>,
    fingerprint: String,
) -> Result<Config, String> {
    let cfg = state
        .trust_display_fingerprint(fingerprint)
        .map_err(|e| e.to_string())?;
    let snap = state.snapshot();
    tray::sync_tray(&app, &snap);
    Ok(cfg)
}

#[tauri::command]
fn untrust_display(
    app: AppHandle,
    state: tauri::State<'_, DaemonState>,
    fingerprint: String,
) -> Result<Config, String> {
    let cfg = state
        .untrust_display_fingerprint(&fingerprint)
        .map_err(|e| e.to_string())?;
    let snap = state.snapshot();
    tray::sync_tray(&app, &snap);
    Ok(cfg)
}

/// Called by `UpdateManager` on every state change (100% Rust, zero WebViews needed).
pub(crate) fn on_updater_status_changed(app: &AppHandle, status: &UpdateStatus) {
    let state = app.state::<DaemonState>();
    let snap = state.snapshot();
    tray::sync_tray(app, &snap);

    if status.state == UpdatePhase::ReadyToRestart
        && state.updater.consume_tray_auto_restart_intent()
    {
        if updater::is_restart_blocked_phase(snap.phase) {
            tracing::info!(
                phase = ?snap.phase,
                "update staged; deferring auto-restart during active break"
            );
            return;
        }
        if let Err(err) = perform_commit_restart(app, None) {
            tracing::warn!(error = %err, "auto-restart after tray download failed");
        }
    }
}

/// Persists runtime state + focus countdown + settings window state, spawns the detached
/// atomic swap helper, and exits cleanly. Enforces the break-lock safety guard.
pub(crate) fn perform_commit_restart(
    app: &AppHandle,
    extra_app_state: Option<serde_json::Value>,
) -> Result<(), String> {
    let state = app.state::<DaemonState>();

    // Break-Lock Safety Guard: never restart during PreBreakCue / BreakLocked / BreakSkippable.
    let (runtime_snapshot, focus_active_ms, focus_target_interval_ms, focus_defers_used) = {
        let fsm = state.fsm.lock();
        let phase = fsm.phase();
        if updater::is_restart_blocked_phase(phase) {
            return Err("Cannot restart during an active eye-care break".to_string());
        }
        let (active_ms, target_ms, defers) = fsm.focus_progress();
        (fsm.runtime_state().clone(), active_ms, target_ms, defers)
    };

    // Immediately persist RuntimeState so streak counters survive cleanly.
    let _ = runtime_snapshot.save_to(&state.runtime_state_path);

    // Drop config watcher cleanly before exiting.
    state._config_watcher.lock().take();

    let settings_open = app.get_webview_window(windows::SETTINGS_LABEL).is_some();
    let window_geom = if settings_open {
        updater::capture_settings_window_geometry(app)
    } else {
        None
    };

    let mut merged = match extra_app_state {
        Some(serde_json::Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    };
    merged.insert("settings_open".to_string(), serde_json::json!(settings_open));
    merged.insert(
        "focus_active_ms".to_string(),
        serde_json::json!(focus_active_ms),
    );
    merged.insert(
        "focus_target_interval_ms".to_string(),
        serde_json::json!(focus_target_interval_ms),
    );
    merged.insert(
        "focus_defers_used".to_string(),
        serde_json::json!(focus_defers_used),
    );

    state
        .updater
        .commit_restart(app, serde_json::Value::Object(merged), window_geom)?;

    windows::destroy_all_ephemeral_windows(app);
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn updater_get_status(state: tauri::State<'_, DaemonState>) -> UpdateStatus {
    state.updater.status()
}

#[tauri::command]
async fn updater_check_now(
    app: AppHandle,
    state: tauri::State<'_, DaemonState>,
) -> Result<UpdateStatus, String> {
    let mgr = Arc::clone(&state.updater);
    tauri::async_runtime::spawn_blocking(move || mgr.check_manual(&app))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn updater_download_update(
    app: AppHandle,
    state: tauri::State<'_, DaemonState>,
) -> Result<UpdateStatus, String> {
    state.updater.start_download(app)
}

#[tauri::command]
async fn updater_commit_restart(
    app: AppHandle,
    app_state: Option<serde_json::Value>,
) -> Result<(), String> {
    let app_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || perform_commit_restart(&app_clone, app_state))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn updater_take_handoff(state: tauri::State<'_, DaemonState>) -> Option<UpdateHandoffPayload> {
    state.updater.take_startup_handoff()
}

#[tauri::command]
fn updater_open_release_url(state: tauri::State<'_, DaemonState>) -> Result<(), String> {
    state.updater.open_release_url()
}

#[tauri::command]
fn open_github_repo() -> Result<(), String> {
    const REPO_URL: &str = "https://github.com/abcdlsj/lull";
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/open")
            .arg(REPO_URL)
            .spawn()
            .map_err(|e| format!("failed to open GitHub URL: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err(format!("Open {REPO_URL} in your browser"))
    }
}

fn start_config_watcher(app: AppHandle, config_path: PathBuf) -> Option<RecommendedWatcher> {
    let watch_dir = config_path.parent()?.to_path_buf();
    let target_name = config_path.file_name()?.to_os_string();
    let path_clone = config_path.clone();

    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(ev) = res else {
            return;
        };
        if !matches!(ev.kind, EventKind::Modify(_) | EventKind::Create(_)) {
            return;
        }
        let touched = ev
            .paths
            .iter()
            .any(|p| p.file_name().map(|n| n == target_name).unwrap_or(false));
        if !touched {
            return;
        }
        match Config::load_or_create(&path_clone) {
            Ok(new_cfg) => {
                let state = app.state::<DaemonState>();
                *state.config_load_error.lock() = None;
                let prev_launch = state.fsm.lock().config().launch_at_login;
                if new_cfg.launch_at_login != prev_launch {
                    let autolaunch = app.autolaunch();
                    if autolaunch.is_enabled().ok() != Some(new_cfg.launch_at_login) {
                        let res = if new_cfg.launch_at_login {
                            autolaunch.enable()
                        } else {
                            autolaunch.disable()
                        };
                        if let Err(err) = res {
                            tracing::warn!(error = %err, "failed to sync launch_at_login from config.toml");
                        }
                    }
                }
                state.fsm.lock().update_config(new_cfg);
                let snap = state.snapshot();
                tray::sync_tray(&app, &snap);
                windows::broadcast_snapshot(&app, &snap);
            }
            Err(err) => {
                let state = app.state::<DaemonState>();
                tracing::warn!(
                    path = %path_clone.display(),
                    error = %err,
                    "failed to reload config.toml; keeping previous config in memory and protecting file from overwrite"
                );
                *state.config_load_error.lock() = Some(err.to_string());
            }
        }
    })
    .ok()?;

    let _ = watcher.watch(&watch_dir, RecursiveMode::NonRecursive);
    Some(watcher)
}

fn start_scheduler_loop(app: AppHandle, event_rx: mpsc::Receiver<PlatformEvent>) {
    thread::Builder::new()
        .name("lull-scheduler".into())
        .spawn(move || {
            let mut tick_count: u64 = 0;
            loop {
                let state = app.state::<DaemonState>();
                let phase = state.fsm.lock().phase();
                let wait_dur = match phase {
                    Phase::PreBreakCue | Phase::BreakLocked | Phase::BreakSkippable => {
                        Duration::from_millis(500)
                    }
                    _ => Duration::from_secs(1),
                };

                let event = event_rx.recv_timeout(wait_dur).ok();
                let mut immediate_scan = false;

                if let Some(ev) = event {
                    match ev {
                        PlatformEvent::EmergencyFailSafeChord => {
                            let cmds = state.fsm.lock().emergency_failsafe();
                            state.execute_commands(&app, cmds);
                            continue;
                        }
                        PlatformEvent::PreBreakDeferHotkey => {
                            let cmds = state.fsm.lock().defer_pre_break();
                            state.execute_commands(&app, cmds);
                            continue;
                        }
                        PlatformEvent::DisplayTopologyChanged => {
                            immediate_scan = true;
                            if matches!(phase, Phase::BreakLocked | Phase::BreakSkippable) {
                                let displays = state.platform.list_displays();
                                windows::refresh_overlay_bounds(&app, &displays);
                            }
                        }
                        PlatformEvent::MediaActivityChanged { .. }
                        | PlatformEvent::ScreenLockChanged(_) => {
                            immediate_scan = true;
                        }
                    }
                }

                tick_count = tick_count.wrapping_add(1);
                // Window heuristics scan every ~3s (DESIGN.md Section 4.1.3), or immediately on OS event.
                let scan_windows = immediate_scan || tick_count % 3 == 0;
                let signals = state.platform.collect_signals(scan_windows);
                let now = state.now_ms();
                let cmds = state.fsm.lock().tick(now, &signals);
                state.execute_commands(&app, cmds);
            }
        })
        .ok();
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "lull_daemon=info".into()),
        )
        .init();

    let config_path = Config::default_path();
    let runtime_state_path = RuntimeState::default_path();
    let (config, initial_config_error) = match Config::load_or_create(&config_path) {
        Ok(cfg) => (cfg, None),
        Err(err) => {
            tracing::error!(
                path = %config_path.display(),
                error = %err,
                "failed to load config.toml; using defaults in memory without overwriting file"
            );
            (Config::default().sanitized(), Some(err.to_string()))
        }
    };
    let runtime_state = RuntimeState::load_or_default(&runtime_state_path);

    let app_data_dir = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("dev.abcdlsj.lull");
    let app_cache_dir = dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("dev.abcdlsj.lull");
    let updater = Arc::new(UpdateManager::new(
        env!("CARGO_PKG_VERSION"),
        app_data_dir,
        app_cache_dir,
    ));

    let mut fsm_engine = FsmEngine::new(config, runtime_state);
    let startup_handoff = updater.peek_startup_handoff();
    if let Some(ref handoff) = startup_handoff {
        if let (Some(active_ms), Some(target_ms)) = (
            handoff.app_state.get("focus_active_ms").and_then(|v| v.as_u64()),
            handoff
                .app_state
                .get("focus_target_interval_ms")
                .and_then(|v| v.as_u64()),
        ) {
            let defers = handoff
                .app_state
                .get("focus_defers_used")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            fsm_engine.restore_focus_progress(active_ms, target_ms, defers);
        }
    }
    let restore_settings_open = startup_handoff
        .as_ref()
        .and_then(|h| h.app_state.get("settings_open").and_then(|v| v.as_bool()))
        .unwrap_or(false);
    let restore_settings_geom = startup_handoff.and_then(|h| h.window);

    let (event_tx, event_rx) = mpsc::channel::<PlatformEvent>();

    #[cfg(target_os = "macos")]
    let platform = lull_platform_macos::MacOsPlatform::new(event_tx);
    #[cfg(not(target_os = "macos"))]
    let platform = {
        let _ = event_tx;
        Arc::new(lull_platform_windows::WindowsPlatformStub)
    };

    let daemon_state = DaemonState {
        started_at: Instant::now(),
        fsm: Mutex::new(fsm_engine),
        platform,
        updater: Arc::clone(&updater),
        config_path: config_path.clone(),
        config_load_error: Mutex::new(initial_config_error),
        runtime_state_path,
        overlay_gen: AtomicU64::new(0),
        snapshot_seq: AtomicU64::new(0),
        overlay_labels: Mutex::new(Vec::new()),
        tray_suppressed: AtomicBool::new(false),
        last_tray_signature: Mutex::new(String::new()),
        _config_watcher: Mutex::new(None),
    };

    let mut app = tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .manage(daemon_state)
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            defer_pre_break,
            submit_unlock_key,
            complete_hold_esc,
            trigger_emergency_failsafe,
            trigger_break_now,
            claim_overlay_focus,
            reveal_hud,
            reveal_settings,
            get_settings_payload,
            resolve_dropped_apps,
            pick_presentation_apps,
            save_config,
            trust_display,
            untrust_display,
            updater_get_status,
            updater_check_now,
            updater_download_update,
            updater_commit_restart,
            updater_take_handoff,
            updater_open_release_url,
            open_github_repo,
        ])
        .setup(move |app| {
            // ActivationPolicy::Accessory is set on `app` before `app.run()` below so tao enters
            // Accessory during `applicationDidFinishLaunching:` and preserves fullscreen-Space
            // eligibility for HUD and Break Overlay windows.
            let handle = app.handle().clone();
            tray::init_tray(&handle)?;

            let watcher = start_config_watcher(handle.clone(), config_path.clone());
            *handle.state::<DaemonState>()._config_watcher.lock() = watcher;

            let state = handle.state::<DaemonState>();
            let _ = sync_launch_at_login_from_os(&handle, &state);
            state.updater.start_background(handle.clone());

            if restore_settings_open {
                windows::open_settings_window_with_geometry(&handle, restore_settings_geom);
            } else {
                // Consume unused startup handoff so opening Settings much later stays clean.
                let _ = state.updater.take_startup_handoff();
            }

            start_scheduler_loop(handle, event_rx);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Lull daemon");

    // Must be configured before `app.run()` so tao's `applicationDidFinishLaunching:` applies
    // Accessory instead of defaulting to Regular and stripping fullscreen-Space eligibility.
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);

    // Keep the daemon resident with 0 WebViews whenever dynamic windows close,
    // and open Settings when the user explicitly re-launches Lull.app from Finder/Spotlight.
    app.run(|app_handle, event| match event {
        RunEvent::ExitRequested { api, code, .. } => {
            if code.is_none() {
                api.prevent_exit();
            }
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => {
            windows::open_settings_window(app_handle);
        }
        _ => {}
    });
}
