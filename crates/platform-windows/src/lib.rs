//! Reserved Windows platform adapter implementing `lull-platform-api`.
//! Planned native bindings: WASAPI capture sessions, DXGI display topology,
//! `GetLastInputInfo`, and Win32 topmost layered overlays.

use lull_core::SignalSnapshot;
use lull_platform_api::{
    DisplayInfo, DisplayProbe, IdleProbe, MediaProbe, PlatformBackend, WindowProbe,
};

#[derive(Debug, Default)]
pub struct WindowsPlatformStub;

impl IdleProbe for WindowsPlatformStub {
    fn idle_seconds(&self) -> f64 {
        0.0
    }
    fn keystroke_cadence(&self) -> (f64, f64) {
        (0.0, 999.0)
    }
    fn set_high_freq_cadence(&self, _enabled: bool) {}
}

impl MediaProbe for WindowsPlatformStub {
    fn is_mic_active(&self) -> bool {
        false
    }
    fn is_camera_active(&self) -> bool {
        false
    }
}

impl DisplayProbe for WindowsPlatformStub {
    fn list_displays(&self) -> Vec<DisplayInfo> {
        Vec::new()
    }
    fn is_mirrored(&self) -> bool {
        false
    }
    fn is_airplay_active(&self) -> bool {
        false
    }
}

impl WindowProbe for WindowsPlatformStub {
    fn is_meeting_window_active(&self) -> bool {
        false
    }
    fn is_screen_sharing_active(&self) -> bool {
        false
    }
    fn frontmost_app(&self) -> (Option<String>, bool) {
        (None, false)
    }
    fn is_system_dnd_active(&self) -> bool {
        false
    }
    fn is_screen_locked_or_asleep(&self) -> bool {
        false
    }
}

impl PlatformBackend for WindowsPlatformStub {
    fn collect_signals(&self, _include_window_heuristics: bool) -> SignalSnapshot {
        SignalSnapshot::default()
    }
    fn cursor_display(&self) -> Option<DisplayInfo> {
        None
    }
}
