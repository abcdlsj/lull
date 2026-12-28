use crate::config::{Config, Language};
use serde::{Deserialize, Serialize};

/// Stable hardware identity of a connected physical display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayFingerprint {
    /// Canonical string fingerprint, e.g. `vendor:10ac-model:d0b3-serial:849201`.
    pub id: String,
    /// Human-readable display label for the menu bar & Settings UI.
    pub name: String,
    pub is_builtin: bool,
    pub is_virtual_or_airplay: bool,
}

/// Platform-agnostic observation fed into the FSM at 1 Hz or on OS callbacks.
/// Intentionally contains zero keycodes, zero audio samples, and zero screen pixels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SignalSnapshot {
    /// Global keyboard/mouse/trackpad inactivity duration in seconds.
    pub idle_sec: f64,
    /// Keystrokes observed in the trailing 1-second window (count only, no keycodes).
    pub keystrokes_per_sec: f64,
    /// Seconds elapsed since the most recent keystroke pulse.
    pub secs_since_last_keystroke: f64,
    /// True if the screen is locked, display is asleep, or lid is closed.
    pub screen_locked_or_asleep: bool,
    /// CoreAudio input device running state.
    pub mic_active: bool,
    /// CoreMediaIO camera device running state.
    pub camera_active: bool,
    /// True if any active display is in a hardware mirror set.
    pub display_mirrored: bool,
    /// True if AirPlay / Sidecar / wireless mirroring display is active.
    pub airplay_active: bool,
    /// External displays currently connected (excluding the built-in laptop panel).
    pub external_displays: Vec<DisplayFingerprint>,
    /// True if an active meeting room window (Zoom CptHost, Tencent Meeting, Feishu call) is on-screen.
    pub meeting_window_active: bool,
    /// True if an on-screen screen-sharing border/control bar is detected.
    pub screen_sharing_active: bool,
    /// Bundle ID (macOS) or process name of the frontmost application.
    pub frontmost_bundle_id: Option<String>,
    /// Whether the frontmost application occupies a fullscreen Space / presentation viewport.
    pub frontmost_is_fullscreen: bool,
    /// True if OS-level Focus / Do Not Disturb presentation mode is active.
    pub system_dnd_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum SuppressionReason {
    MicOrCamera,
    DisplayMirrored,
    AirPlayActive,
    UnfamiliarDisplay(String),
    MeetingWindow,
    ScreenSharing,
    PresentationApp(String),
    SystemDnd,
    ManualPause,
    PausedUntilDisplayDisconnect,
}

impl SuppressionReason {
    pub fn summary_label(&self, lang: Language) -> String {
        match lang {
            Language::Zh => match self {
                Self::MicOrCamera => "音视频通话中".to_string(),
                Self::DisplayMirrored => "屏幕镜像投屏中".to_string(),
                Self::AirPlayActive => "无线投屏中".to_string(),
                Self::UnfamiliarDisplay(name) => format!("陌生外接屏（{name}）"),
                Self::MeetingWindow => "线上会议进行中".to_string(),
                Self::ScreenSharing => "屏幕共享中".to_string(),
                Self::PresentationApp(_) => "演示放映中".to_string(),
                Self::SystemDnd => "系统勿扰已开启".to_string(),
                Self::ManualPause => "已手动暂停".to_string(),
                Self::PausedUntilDisplayDisconnect => "暂停至外接屏断开".to_string(),
            },
            Language::En => match self {
                Self::MicOrCamera => "Call / Mic Active".to_string(),
                Self::DisplayMirrored => "Screen Mirroring".to_string(),
                Self::AirPlayActive => "AirPlay Casting".to_string(),
                Self::UnfamiliarDisplay(name) => format!("Unfamiliar Display ({name})"),
                Self::MeetingWindow => "Meeting in Progress".to_string(),
                Self::ScreenSharing => "Screen Sharing".to_string(),
                Self::PresentationApp(_) => "Presenting".to_string(),
                Self::SystemDnd => "Do Not Disturb".to_string(),
                Self::ManualPause => "Paused".to_string(),
                Self::PausedUntilDisplayDisconnect => "Paused Until Display Unplugs".to_string(),
            },
        }
    }
    pub fn grace_cause_label(&self, lang: Language) -> String {
        match lang {
            Language::Zh => match self {
                Self::MicOrCamera => "音视频通话".to_string(),
                Self::DisplayMirrored => "屏幕镜像".to_string(),
                Self::AirPlayActive => "无线投屏".to_string(),
                Self::UnfamiliarDisplay(name) => format!("陌生外接屏 {name}"),
                Self::MeetingWindow => "线上会议".to_string(),
                Self::ScreenSharing => "屏幕共享".to_string(),
                Self::PresentationApp(_) => "演示放映".to_string(),
                Self::SystemDnd => "系统勿扰".to_string(),
                Self::ManualPause => "手动暂停".to_string(),
                Self::PausedUntilDisplayDisconnect => "外接屏暂停".to_string(),
            },
            Language::En => match self {
                Self::MicOrCamera => "Call / Mic".to_string(),
                Self::DisplayMirrored => "Mirroring".to_string(),
                Self::AirPlayActive => "AirPlay".to_string(),
                Self::UnfamiliarDisplay(name) => format!("Display {name}"),
                Self::MeetingWindow => "Meeting".to_string(),
                Self::ScreenSharing => "Screen Sharing".to_string(),
                Self::PresentationApp(_) => "Presentation".to_string(),
                Self::SystemDnd => "Do Not Disturb".to_string(),
                Self::ManualPause => "Manual Pause".to_string(),
                Self::PausedUntilDisplayDisconnect => "Display Pause".to_string(),
            },
        }
    }
}

/// Minimum continuous duration (seconds) a window-based meeting or screen-sharing heuristic
/// must persist before suppressing breaks. Because macOS window scans run every 3 seconds,
/// 5 seconds guarantees at least two independent window scans confirm the window, preventing
/// single-scan transient popups (e.g. pre-meeting reminder cards) from false-triggering.
pub const WINDOW_SIGNAL_DEBOUNCE_SEC: u64 = 5;

/// Evaluates raw hardware/window signals with debounce filters so short voice messages,
/// dictation bursts, and single-scan transient IM popups never falsely freeze the timer.
#[derive(Debug, Default, Clone)]
pub struct SuppressionTracker {
    media_active_since_ms: Option<u64>,
    meeting_window_since_ms: Option<u64>,
    screen_sharing_since_ms: Option<u64>,
    manual_pause_until_ms: Option<u64>,
    pause_until_disconnect_ids: Option<Vec<String>>,
}

impl SuppressionTracker {
    pub fn pause_for(&mut self, now_ms: u64, duration_sec: u64) {
        self.pause_until_disconnect_ids = None;
        self.manual_pause_until_ms = Some(now_ms.saturating_add(duration_sec * 1000));
    }

    pub fn pause_until_display_disconnect(&mut self, current_external_ids: Vec<String>) {
        self.manual_pause_until_ms = None;
        if current_external_ids.is_empty() {
            // Fall back to a 1-hour pause if no external display is currently attached.
            self.pause_until_disconnect_ids = None;
        } else {
            self.pause_until_disconnect_ids = Some(current_external_ids);
        }
    }

    pub fn clear_manual_pause(&mut self) {
        self.manual_pause_until_ms = None;
        self.pause_until_disconnect_ids = None;
    }

    pub fn is_manually_paused(&self, now_ms: u64) -> bool {
        if let Some(until) = self.manual_pause_until_ms {
            if now_ms < until {
                return true;
            }
        }
        self.pause_until_disconnect_ids.is_some()
    }

    pub fn manual_pause_remaining_sec(&self, now_ms: u64) -> Option<u64> {
        self.manual_pause_until_ms
            .and_then(|until| until.checked_sub(now_ms))
            .map(|ms| ms.div_ceil(1000))
    }

    /// Computes all currently active suppression reasons at `now_ms`.
    pub fn evaluate(
        &mut self,
        now_ms: u64,
        signals: &SignalSnapshot,
        config: &Config,
    ) -> Vec<SuppressionReason> {
        let mut reasons = Vec::new();

        // 1. Manual pause expiration & external-display disconnect watcher
        if let Some(until) = self.manual_pause_until_ms {
            if now_ms < until {
                reasons.push(SuppressionReason::ManualPause);
            } else {
                self.manual_pause_until_ms = None;
            }
        }

        if let Some(ref watched_ids) = self.pause_until_disconnect_ids {
            let still_attached = watched_ids
                .iter()
                .any(|id| signals.external_displays.iter().any(|d| &d.id == id));
            if still_attached {
                reasons.push(SuppressionReason::PausedUntilDisplayDisconnect);
            } else {
                self.pause_until_disconnect_ids = None;
            }
        }

        // 2. Display topology: mirror, AirPlay, unfamiliar conference display (instant 0ms)
        if config.suppression.suppress_on_mirror_or_airplay {
            if signals.display_mirrored {
                reasons.push(SuppressionReason::DisplayMirrored);
            }
            if signals.airplay_active
                || signals
                    .external_displays
                    .iter()
                    .any(|d| d.is_virtual_or_airplay)
            {
                reasons.push(SuppressionReason::AirPlayActive);
            }
        }

        if config.suppression.suppress_on_unfamiliar_display {
            for ext in &signals.external_displays {
                if !ext.is_builtin
                    && !ext.is_virtual_or_airplay
                    && !config.is_display_trusted(&ext.id)
                {
                    reasons.push(SuppressionReason::UnfamiliarDisplay(ext.name.clone()));
                }
            }
        }

        // 3. Hardware mic / camera with configurable debounce (default 4s)
        if config.suppression.suppress_on_mic_or_camera {
            if signals.mic_active || signals.camera_active {
                let start = *self.media_active_since_ms.get_or_insert(now_ms);
                let held_ms = now_ms.saturating_sub(start);
                if held_ms >= u64::from(config.suppression.mic_debounce_sec) * 1000 {
                    reasons.push(SuppressionReason::MicOrCamera);
                }
            } else {
                self.media_active_since_ms = None;
            }
        } else {
            self.media_active_since_ms = None;
        }

        // 4. Meeting window / screen-sharing overlay heuristics with continuous debounce
        // so single-scan transient popups (e.g. pre-meeting reminder cards) never trigger.
        if config.suppression.suppress_on_meeting_or_sharing {
            let window_debounce_ms = WINDOW_SIGNAL_DEBOUNCE_SEC * 1000;
            if signals.screen_sharing_active {
                let start = *self.screen_sharing_since_ms.get_or_insert(now_ms);
                if now_ms.saturating_sub(start) >= window_debounce_ms {
                    reasons.push(SuppressionReason::ScreenSharing);
                }
            } else {
                self.screen_sharing_since_ms = None;
            }
            if signals.meeting_window_active {
                let start = *self.meeting_window_since_ms.get_or_insert(now_ms);
                if now_ms.saturating_sub(start) >= window_debounce_ms {
                    reasons.push(SuppressionReason::MeetingWindow);
                }
            } else {
                self.meeting_window_since_ms = None;
            }
        } else {
            self.screen_sharing_since_ms = None;
            self.meeting_window_since_ms = None;
        }

        // 5. Presentation apps (strictly allowlisted, never general fullscreen IDEs/browsers)
        if signals.frontmost_is_fullscreen {
            if let Some(ref bundle) = signals.frontmost_bundle_id {
                if config
                    .suppression
                    .presentation_apps
                    .iter()
                    .any(|p| p.eq_ignore_ascii_case(bundle))
                {
                    reasons.push(SuppressionReason::PresentationApp(bundle.clone()));
                }
            }
        }

        // 6. System Focus / DND
        if signals.system_dnd_active {
            reasons.push(SuppressionReason::SystemDnd);
        }

        reasons
    }
}
