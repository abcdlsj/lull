#[cfg(target_os = "macos")]
pub mod apps;
#[cfg(target_os = "macos")]
pub mod display;
#[cfg(target_os = "macos")]
pub mod failsafe;
#[cfg(target_os = "macos")]
pub mod hotkey;
#[cfg(target_os = "macos")]
pub mod idle;
#[cfg(target_os = "macos")]
pub mod media;
#[cfg(target_os = "macos")]
pub mod panel;
#[cfg(target_os = "macos")]
pub mod window;

#[cfg(target_os = "macos")]
mod backend {
    use crate::{display, failsafe, hotkey, idle, media, window};
    use lull_core::SignalSnapshot;
    use lull_platform_api::{
        DisplayInfo, DisplayProbe, IdleProbe, MediaProbe, PlatformBackend, PlatformEvent,
        WindowProbe,
    };
    use parking_lot::Mutex;
    use std::sync::mpsc::Sender;
    use std::sync::Arc;

    pub struct MacOsPlatform {
        idle_probe: Arc<idle::MacIdleProbe>,
        media_probe: Arc<media::MacMediaProbe>,
        display_probe: Arc<display::MacDisplayProbe>,
        window_probe: Arc<window::MacWindowProbe>,
        cached_window_state: Mutex<(bool, bool, Option<String>, bool, bool)>,
    }

    impl MacOsPlatform {
        pub fn new(event_tx: Sender<PlatformEvent>) -> Arc<Self> {
            let idle_probe = idle::MacIdleProbe::new();
            let media_probe = media::MacMediaProbe::new(event_tx.clone());
            let display_probe = display::MacDisplayProbe::new(event_tx.clone());
            let window_probe = window::MacWindowProbe::new();

            // Zero-permission Carbon hotkey (`Cmd + .`) dynamically registered only during PreBreakCue.
            hotkey::init(event_tx.clone());

            // Start passive fail-safe watcher (graceful no-op if unprivileged).
            failsafe::start_failsafe_monitor(event_tx);

            Arc::new(Self {
                idle_probe,
                media_probe,
                display_probe,
                window_probe,
                cached_window_state: Mutex::new((false, false, None, false, false)),
            })
        }

        pub fn request_pre_cue_hotkey_active(&self, active: bool) -> bool {
            hotkey::request_active(active)
        }

        pub fn sync_pre_cue_hotkey_on_main_thread(&self) {
            hotkey::sync_on_main_thread();
        }
    }

    impl IdleProbe for MacOsPlatform {
        fn idle_seconds(&self) -> f64 {
            self.idle_probe.idle_seconds()
        }

        fn keystroke_cadence(&self) -> (f64, f64) {
            self.idle_probe.keystroke_cadence()
        }

        fn set_high_freq_cadence(&self, enabled: bool) {
            self.idle_probe.set_high_freq_cadence(enabled);
        }
    }

    impl MediaProbe for MacOsPlatform {
        fn is_mic_active(&self) -> bool {
            self.media_probe.is_mic_active()
        }

        fn is_camera_active(&self) -> bool {
            self.media_probe.is_camera_active()
        }
    }

    impl DisplayProbe for MacOsPlatform {
        fn list_displays(&self) -> Vec<DisplayInfo> {
            self.display_probe.list_displays()
        }

        fn is_mirrored(&self) -> bool {
            self.display_probe.is_mirrored()
        }

        fn is_airplay_active(&self) -> bool {
            self.display_probe.is_airplay_active()
        }
    }

    impl WindowProbe for MacOsPlatform {
        fn is_meeting_window_active(&self) -> bool {
            self.window_probe.is_meeting_window_active()
        }

        fn is_screen_sharing_active(&self) -> bool {
            self.window_probe.is_screen_sharing_active()
        }

        fn frontmost_app(&self) -> (Option<String>, bool) {
            self.window_probe.frontmost_app()
        }

        fn is_system_dnd_active(&self) -> bool {
            self.window_probe.is_system_dnd_active()
        }

        fn is_screen_locked_or_asleep(&self) -> bool {
            self.window_probe.is_screen_locked_or_asleep()
        }
    }

    impl PlatformBackend for MacOsPlatform {
        fn collect_signals(&self, include_window_heuristics: bool) -> SignalSnapshot {
            let idle_sec = self.idle_seconds();
            let (keystrokes_per_sec, secs_since_last_keystroke) = self.keystroke_cadence();
            let mic_active = self.is_mic_active();
            let camera_active = self.is_camera_active();
            let display_mirrored = self.is_mirrored();
            let airplay_active = self.is_airplay_active();
            let external_displays = self
                .list_displays()
                .into_iter()
                .filter(|d| !d.fingerprint.is_builtin)
                .map(|d| d.fingerprint)
                .collect();
            let screen_locked_or_asleep = self.is_screen_locked_or_asleep();

            let (meeting_window_active, screen_sharing_active, frontmost_bundle_id, frontmost_is_fullscreen, system_dnd_active) =
                if include_window_heuristics {
                    let scan = self.window_probe.scan_all();
                    *self.cached_window_state.lock() = scan.clone();
                    scan
                } else {
                    self.cached_window_state.lock().clone()
                };

            SignalSnapshot {
                idle_sec,
                keystrokes_per_sec,
                secs_since_last_keystroke,
                screen_locked_or_asleep,
                mic_active,
                camera_active,
                display_mirrored,
                airplay_active,
                external_displays,
                meeting_window_active,
                screen_sharing_active,
                frontmost_bundle_id,
                frontmost_is_fullscreen,
                system_dnd_active,
            }
        }

        fn cursor_display(&self) -> Option<DisplayInfo> {
            self.display_probe.cursor_display()
        }
    }
}

#[cfg(target_os = "macos")]
pub use backend::MacOsPlatform;
