use lull_core::{DisplayFingerprint, SignalSnapshot};
use serde::{Deserialize, Serialize};

/// Logical geometry and identity of a connected physical display.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayInfo {
    pub display_id: u32,
    pub fingerprint: DisplayFingerprint,
    /// Origin X in logical points (top-left global desktop coordinates).
    pub x: f64,
    /// Origin Y in logical points (top-left global desktop coordinates).
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub is_primary: bool,
}

/// Instantaneous OS-callback events emitted asynchronously for <50ms reaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlatformEvent {
    DisplayTopologyChanged,
    MediaActivityChanged { mic_active: bool, camera_active: bool },
    ScreenLockChanged(bool),
    PreBreakDeferHotkey,
    EmergencyFailSafeChord,
}

pub trait IdleProbe: Send + Sync {
    /// Global keyboard/mouse/trackpad inactivity seconds.
    fn idle_seconds(&self) -> f64;
    /// Trailing 1-second keystroke count rate (never reads keycodes).
    fn keystroke_cadence(&self) -> (f64, f64);
    /// Enables higher-resolution cadence sampling during `PreBreakCue`.
    fn set_high_freq_cadence(&self, enabled: bool);
}

pub trait MediaProbe: Send + Sync {
    fn is_mic_active(&self) -> bool;
    fn is_camera_active(&self) -> bool;
}

pub trait DisplayProbe: Send + Sync {
    fn list_displays(&self) -> Vec<DisplayInfo>;
    fn is_mirrored(&self) -> bool;
    fn is_airplay_active(&self) -> bool;
}

pub trait WindowProbe: Send + Sync {
    fn is_meeting_window_active(&self) -> bool;
    fn is_screen_sharing_active(&self) -> bool;
    fn frontmost_app(&self) -> (Option<String>, bool);
    fn is_system_dnd_active(&self) -> bool;
    fn is_screen_locked_or_asleep(&self) -> bool;
}

/// Unified platform backend facade consumed by the daemon shell.
pub trait PlatformBackend: IdleProbe + MediaProbe + DisplayProbe + WindowProbe {
    /// Collects a full signal snapshot without blocking the UI thread.
    fn collect_signals(&self, include_window_heuristics: bool) -> SignalSnapshot;
    /// Returns the display currently containing the mouse cursor (falls back to primary).
    fn cursor_display(&self) -> Option<DisplayInfo>;
}
