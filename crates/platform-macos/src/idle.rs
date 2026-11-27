use lull_platform_api::IdleProbe;
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION_STATE: i32 = 0;
const K_CG_ANY_INPUT_EVENT_TYPE: u32 = u32::MAX;
const K_CG_EVENT_KEY_DOWN: u32 = 10;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state_id: i32, event_type: u32) -> f64;
}

/// Tracks global HID idle time and keystroke pulse cadence without ever reading keycodes
/// or requiring Input Monitoring permission.
pub struct MacIdleProbe {
    high_freq: Arc<AtomicBool>,
    pulse_timestamps: Arc<Mutex<VecDeque<Instant>>>,
}

impl MacIdleProbe {
    pub fn new() -> Arc<Self> {
        let high_freq = Arc::new(AtomicBool::new(false));
        let pulse_timestamps = Arc::new(Mutex::new(VecDeque::with_capacity(64)));

        let hf = Arc::clone(&high_freq);
        let pulses = Arc::clone(&pulse_timestamps);

        // High-frequency cadence observer sleeps completely during Focusing (0% CPU)
        // and activates only during the 15s PreBreakCue window.
        thread::Builder::new()
            .name("lull-cadence".into())
            .spawn(move || {
                let mut prev_secs = f64::INFINITY;
                loop {
                    if !hf.load(Ordering::Relaxed) {
                        prev_secs = f64::INFINITY;
                        pulses.lock().clear();
                        thread::sleep(Duration::from_millis(250));
                        continue;
                    }
                    let cur = unsafe {
                        CGEventSourceSecondsSinceLastEventType(
                            K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION_STATE,
                            K_CG_EVENT_KEY_DOWN,
                        )
                    };
                    // A drop in seconds-since-last-keydown indicates a fresh keystroke pulse.
                    if cur < prev_secs && cur < 0.25 {
                        let now = Instant::now();
                        let mut q = pulses.lock();
                        q.push_back(now);
                        while let Some(&front) = q.front() {
                            if now.duration_since(front) > Duration::from_secs(2) {
                                q.pop_front();
                            } else {
                                break;
                            }
                        }
                    }
                    prev_secs = cur;
                    thread::sleep(Duration::from_millis(55));
                }
            })
            .ok();

        Arc::new(Self {
            high_freq,
            pulse_timestamps,
        })
    }
}

impl IdleProbe for MacIdleProbe {
    fn idle_seconds(&self) -> f64 {
        let secs = unsafe {
            CGEventSourceSecondsSinceLastEventType(
                K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION_STATE,
                K_CG_ANY_INPUT_EVENT_TYPE,
            )
        };
        if secs.is_finite() && secs >= 0.0 {
            secs
        } else {
            0.0
        }
    }

    fn keystroke_cadence(&self) -> (f64, f64) {
        let secs_since_key = unsafe {
            CGEventSourceSecondsSinceLastEventType(
                K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION_STATE,
                K_CG_EVENT_KEY_DOWN,
            )
        };
        let secs_since_key = if secs_since_key.is_finite() && secs_since_key >= 0.0 {
            secs_since_key
        } else {
            999.0
        };

        let now = Instant::now();
        let mut q = self.pulse_timestamps.lock();
        while let Some(&front) = q.front() {
            if now.duration_since(front) > Duration::from_secs(1) {
                q.pop_front();
            } else {
                break;
            }
        }
        (q.len() as f64, secs_since_key)
    }

    fn set_high_freq_cadence(&self, enabled: bool) {
        self.high_freq.store(enabled, Ordering::Relaxed);
    }
}
