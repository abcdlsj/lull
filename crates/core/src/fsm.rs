use crate::config::{Appearance, Config, Language, RuntimeState};
use crate::friction::{FrictionParams, KeySubmitOutcome, RandomKeyChallenge, UnlockChallenge};
use crate::signals::{SignalSnapshot, SuppressionReason, SuppressionTracker};
use serde::{Deserialize, Serialize};

/// Manual "+2m" wrap-up defer increment during `PreBreakCue` (DESIGN.md Section 3.3.2).
pub const PRE_BREAK_DEFER_SEC: u32 = 120;
/// Screen lock / display sleep micro-rest threshold: locking the screen is unambiguous off-screen rest.
const SCREEN_LOCK_MICRO_RESET_SEC: f64 = 30.0;
/// High-cadence typing burst threshold (DESIGN.md Section 3.3.1).
const TYPING_BURST_KEYS_PER_SEC: f64 = 3.0;
/// Required pause after a typing burst before entering the break overlay.
const TYPING_BURST_QUIET_GAP_SEC: f64 = 1.5;
/// Hard watchdog margin beyond nominal break duration (DESIGN.md Section 6.2).
pub const WATCHDOG_MARGIN_SEC: u32 = 5;
/// Overlay teardown delay after a break naturally finishes (DESIGN.md Section 2.2).
pub const TEARDOWN_DELAY_SEC: u32 = 3;
/// Minimum continuous suppression duration (in seconds) required before entering
/// `PostSuppressionGrace` ("会后缓冲"). Brief transient blips (< 30s) return
/// directly to `Focusing` without showing a 2.5-minute post-meeting buffer.
pub const MIN_SUPPRESSION_FOR_GRACE_SEC: u64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BreakKind {
    Micro,
    Long,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Focusing,
    PreBreakCue,
    BreakLocked,
    BreakSkippable,
    Suppressed,
    PostSuppressionGrace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DismissReason {
    Suppressed,
    ScreenLocked,
    Skipped,
    WatchdogExpired,
    EmergencyFailSafe,
}

/// Outbound side-effects produced by the pure FSM for the daemon host to execute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    PreWarmOverlays {
        kind: BreakKind,
    },
    ShowPreBreakHud {
        remaining_sec: u32,
        kind: BreakKind,
        can_defer: bool,
    },
    HidePreBreakHud,
    EnterBreakOverlay {
        kind: BreakKind,
        total_sec: u32,
        locked_sec: u32,
        watchdog_sec: u32,
    },
    UnlockBreakOverlay {
        challenge: UnlockChallenge,
    },
    DismissOverlaysImmediately {
        reason: DismissReason,
    },
    ScheduleOverlayTeardown {
        delay_sec: u32,
    },
    PersistRuntimeState(RuntimeState),
}

/// Immutable status snapshot sent to the menu bar, HUD capsule, overlay, and Settings UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiSnapshot {
    /// Order in which the daemon took this snapshot (0 when taken outside the
    /// daemon). Snapshots are emitted from several threads, so the UI uses this
    /// to drop one that was taken before the snapshot it already shows.
    #[serde(default)]
    pub seq: u64,
    pub language: Language,
    pub appearance: Appearance,
    pub phase: Phase,
    pub break_kind: BreakKind,
    /// Monotonic counter incremented on every break entry so multi-display themes stay in sync.
    pub break_seq: u32,
    /// Estimated remaining active seconds until the next break.
    pub next_break_in_sec: u32,
    /// Remaining seconds in `PreBreakCue` (0 if holding for typing cadence).
    pub pre_cue_remaining_sec: u32,
    pub waiting_for_typing_pause: bool,
    pub can_defer: bool,
    pub defers_used: u32,
    pub max_defers: u32,
    /// Current break timing when in `BreakLocked` or `BreakSkippable`.
    pub break_total_sec: u32,
    pub break_elapsed_sec: u32,
    pub break_remaining_sec: u32,
    pub locked_remaining_sec: u32,
    pub unlock_challenge: Option<UnlockChallenge>,
    pub suppression_reasons: Vec<SuppressionReason>,
    pub grace_remaining_sec: u32,
    #[serde(default)]
    pub grace_trigger_reason: Option<SuppressionReason>,
    pub consecutive_skips: u32,
    pub completed_micros_since_long: u32,
    pub long_every_n_micros: u32,
    pub manual_pause_remaining_sec: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct FsmEngine {
    config: Config,
    runtime: RuntimeState,
    suppression: SuppressionTracker,

    phase: Phase,
    last_tick_ms: Option<u64>,

    /// Effective active viewing time accumulated in milliseconds toward the current target interval.
    active_ms: u64,
    /// Target interval for the current cycle (normally `micro_interval_sec`, shortened after a skip).
    target_interval_ms: u64,
    /// How many "+2m" defers have been used in the current focus cycle.
    defers_used: u32,

    /// Active break / cue metadata.
    pending_kind: BreakKind,
    pre_cue_started_ms: u64,
    pre_cue_duration_ms: u64,
    typing_wait_started_ms: Option<u64>,
    saw_typing_burst: bool,

    break_started_ms: u64,
    break_total_ms: u64,
    break_locked_ms: u64,
    break_watchdog_deadline_ms: u64,
    break_seq: u32,
    active_friction: Option<FrictionParams>,
    active_challenge: Option<UnlockChallenge>,

    /// Soft-landing timer after suppression lifts.
    grace_started_ms: u64,
    suppressed_started_ms: Option<u64>,
    suppressed_primary_reason: Option<SuppressionReason>,
    grace_trigger_reason: Option<SuppressionReason>,
    last_suppression_reasons: Vec<SuppressionReason>,
    /// Suppression reasons already active when the user manually clicked "Break Now",
    /// so an explicit manual break is not aborted 500ms later by pre-existing suppression.
    manual_break_ignored_reasons: Vec<SuppressionReason>,
    /// Tracks continuous screen-lock duration during Focusing for idle credit.
    screen_locked_since_ms: Option<u64>,
}

impl FsmEngine {
    pub fn new(config: Config, runtime: RuntimeState) -> Self {
        let config = config.sanitized();
        let target_interval_ms = u64::from(config.schedule.micro_interval_sec) * 1000;
        let pending_kind = Self::compute_next_kind(&config, &runtime);
        Self {
            config,
            runtime,
            suppression: SuppressionTracker::default(),
            phase: Phase::Focusing,
            last_tick_ms: None,
            active_ms: 0,
            target_interval_ms,
            defers_used: 0,
            pending_kind,
            pre_cue_started_ms: 0,
            pre_cue_duration_ms: 0,
            typing_wait_started_ms: None,
            saw_typing_burst: false,
            break_started_ms: 0,
            break_total_ms: 0,
            break_locked_ms: 0,
            break_watchdog_deadline_ms: 0,
            break_seq: 0,
            active_friction: None,
            active_challenge: None,
            grace_started_ms: 0,
            suppressed_started_ms: None,
            suppressed_primary_reason: None,
            grace_trigger_reason: None,
            last_suppression_reasons: Vec::new(),
            manual_break_ignored_reasons: Vec::new(),
            screen_locked_since_ms: None,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn runtime_state(&self) -> &RuntimeState {
        &self.runtime
    }

    /// Captures exact in-cycle focus countdown progress for seamless auto-update handoff.
    pub fn focus_progress(&self) -> (u64, u64, u32) {
        (self.active_ms, self.target_interval_ms, self.defers_used)
    }

    /// Restores exact in-cycle focus countdown progress from a short-lived update handoff.
    pub fn restore_focus_progress(
        &mut self,
        active_ms: u64,
        target_interval_ms: u64,
        defers_used: u32,
    ) {
        let base_ms = u64::from(self.config.schedule.micro_interval_sec) * 1000;
        let max_defer_bonus_ms = u64::from(self.config.anti_habit.max_defer_count)
            * u64::from(PRE_BREAK_DEFER_SEC)
            * 1000;
        let max_interval_ms = base_ms.saturating_add(max_defer_bonus_ms).max(60_000);
        self.target_interval_ms = target_interval_ms.clamp(60_000, max_interval_ms);
        self.active_ms = active_ms.min(self.target_interval_ms);
        self.defers_used = defers_used.min(self.config.anti_habit.max_defer_count);
    }

    pub fn update_config(&mut self, config: Config) {
        let config = config.sanitized();
        let old_default_ms = u64::from(self.config.schedule.micro_interval_sec) * 1000;
        let new_default_ms = u64::from(config.schedule.micro_interval_sec) * 1000;
        if self.target_interval_ms == old_default_ms {
            self.target_interval_ms = new_default_ms;
        } else {
            self.target_interval_ms = self.target_interval_ms.min(new_default_ms);
        }
        self.config = config;
        self.pending_kind = Self::compute_next_kind(&self.config, &self.runtime);
    }

    fn compute_next_kind(config: &Config, runtime: &RuntimeState) -> BreakKind {
        let n = config.schedule.long_every_n_micros.max(1);
        if runtime.completed_micros_since_long + 1 >= n {
            BreakKind::Long
        } else {
            BreakKind::Micro
        }
    }

    fn break_duration_sec(&self, kind: BreakKind) -> u32 {
        match kind {
            BreakKind::Micro => self.config.schedule.micro_duration_sec,
            BreakKind::Long => self.config.schedule.long_duration_sec,
        }
    }

    fn long_idle_reset_sec(&self) -> f64 {
        // Default 3m long break + 1m margin = 4 minutes (DESIGN.md Section 3.2).
        f64::from(self.config.schedule.long_duration_sec + 60)
    }

    fn screen_lock_micro_reset_sec(&self) -> f64 {
        SCREEN_LOCK_MICRO_RESET_SEC.min(f64::from(self.config.schedule.natural_idle_reset_sec))
    }

    fn has_active_screen_suppression(&self) -> bool {
        self.last_suppression_reasons.iter().any(|r| {
            !matches!(
                r,
                SuppressionReason::ManualPause | SuppressionReason::PausedUntilDisplayDisconnect
            )
        })
    }

    /// Main 1 Hz (or event-driven) monotonic tick.
    pub fn tick(&mut self, now_ms: u64, signals: &SignalSnapshot) -> Vec<Command> {
        let delta_ms = match self.last_tick_ms {
            Some(prev) if now_ms >= prev => (now_ms - prev).min(5_000),
            _ => 0,
        };
        self.last_tick_ms = Some(now_ms);

        let mut cmds = Vec::new();
        let reasons = self.suppression.evaluate(now_ms, signals, &self.config);
        let suppressed_now = !reasons.is_empty();
        self.last_suppression_reasons = reasons;

        // Track continuous screen-lock duration.
        let lock_held_sec = if signals.screen_locked_or_asleep {
            let start = *self.screen_locked_since_ms.get_or_insert(now_ms);
            (now_ms.saturating_sub(start)) as f64 / 1000.0
        } else {
            self.screen_locked_since_ms = None;
            0.0
        };

        // Screen lock / lid close during an active break counts as completed rest
        // and immediately destroys overlays to prevent stale black windows on wake.
        if signals.screen_locked_or_asleep
            && matches!(
                self.phase,
                Phase::PreBreakCue | Phase::BreakLocked | Phase::BreakSkippable
            )
        {
            if matches!(self.phase, Phase::BreakLocked | Phase::BreakSkippable) {
                self.complete_break_state();
                cmds.push(Command::PersistRuntimeState(self.runtime.clone()));
            } else {
                self.reset_micro_progress();
            }
            cmds.push(Command::HidePreBreakHud);
            cmds.push(Command::DismissOverlaysImmediately {
                reason: DismissReason::ScreenLocked,
            });
            self.phase = Phase::Focusing;
            return cmds;
        }

        // Highest-priority preemption: any active suppression immediately aborts PreBreakCue or Break
        // (ignoring only pre-existing reasons snapshotted when the user manually clicked "Break Now").
        let preempt_suppressed = if matches!(self.phase, Phase::BreakLocked | Phase::BreakSkippable)
            && !self.manual_break_ignored_reasons.is_empty()
        {
            self.last_suppression_reasons
                .iter()
                .any(|r| !self.manual_break_ignored_reasons.contains(r))
        } else {
            suppressed_now
        };

        if preempt_suppressed {
            match self.phase {
                Phase::PreBreakCue => {
                    cmds.push(Command::HidePreBreakHud);
                    cmds.push(Command::DismissOverlaysImmediately {
                        reason: DismissReason::Suppressed,
                    });
                    self.enter_suppressed(now_ms, None);
                    return cmds;
                }
                Phase::BreakLocked | Phase::BreakSkippable => {
                    cmds.push(Command::DismissOverlaysImmediately {
                        reason: DismissReason::Suppressed,
                    });
                    self.active_challenge = None;
                    self.active_friction = None;
                    self.manual_break_ignored_reasons.clear();
                    self.enter_suppressed(now_ms, None);
                    return cmds;
                }
                Phase::Focusing | Phase::PostSuppressionGrace => {
                    self.enter_suppressed(now_ms, None);
                }
                Phase::Suppressed => {
                    if let Some(first) = self.last_suppression_reasons.first() {
                        self.suppressed_primary_reason = Some(first.clone());
                    }
                }
            }
        }

        match self.phase {
            Phase::Focusing => {
                self.tick_focusing(now_ms, delta_ms, signals, lock_held_sec, &mut cmds);
            }
            Phase::PreBreakCue => {
                self.tick_pre_break_cue(now_ms, signals, &mut cmds);
            }
            Phase::BreakLocked => {
                self.tick_break_locked(now_ms, &mut cmds);
            }
            Phase::BreakSkippable => {
                self.tick_break_skippable(now_ms, &mut cmds);
            }
            Phase::Suppressed => {
                // Core principle: outside explicit do-not-disturb windows, screen viewing always
                // builds eye-strain debt. During meetings/casting/presentations the user is often
                // watching the screen passively without moving the mouse, so accrue capped debt
                // whenever the display stays unlocked; for manual pauses, accrue while not away.
                let viewing_screen = !signals.screen_locked_or_asleep
                    && (self.has_active_screen_suppression()
                        || signals.idle_sec < f64::from(self.config.schedule.natural_idle_reset_sec));
                if viewing_screen {
                    self.active_ms = self
                        .active_ms
                        .saturating_add(delta_ms)
                        .min(self.target_interval_ms);
                }
                if !suppressed_now {
                    let suppressed_ms = self
                        .suppressed_started_ms
                        .map(|start| now_ms.saturating_sub(start))
                        .unwrap_or(0);
                    self.suppressed_started_ms = None;
                    let trigger_reason = self.suppressed_primary_reason.take();

                    if suppressed_ms >= MIN_SUPPRESSION_FOR_GRACE_SEC * 1000 {
                        self.phase = Phase::PostSuppressionGrace;
                        self.grace_started_ms = now_ms;
                        self.grace_trigger_reason = trigger_reason;
                    } else {
                        self.grace_trigger_reason = None;
                        self.phase = Phase::Focusing;
                    }
                }
            }
            Phase::PostSuppressionGrace => {
                // Allow the user a calm post-meeting buffer to save notes / unplug HDMI.
                if !signals.screen_locked_or_asleep
                    && signals.idle_sec < f64::from(self.config.schedule.natural_idle_reset_sec)
                {
                    self.active_ms = self
                        .active_ms
                        .saturating_add(delta_ms)
                        .min(self.target_interval_ms);
                }
                let grace_ms = u64::from(self.config.suppression.post_meeting_grace_sec) * 1000;
                if now_ms.saturating_sub(self.grace_started_ms) >= grace_ms {
                    self.grace_trigger_reason = None;
                    let pre_cue_ms = u64::from(self.config.anti_habit.pre_cue_sec) * 1000;
                    if self.active_ms >= self.target_interval_ms.saturating_sub(pre_cue_ms) {
                        self.enter_pre_break_cue(now_ms, &mut cmds);
                    } else {
                        self.phase = Phase::Focusing;
                    }
                }
            }
        }

        cmds
    }

    fn tick_focusing(
        &mut self,
        now_ms: u64,
        delta_ms: u64,
        signals: &SignalSnapshot,
        lock_held_sec: f64,
        cmds: &mut Vec<Command>,
    ) {
        // Long natural rest resets both micro and long progress (DESIGN.md Section 3.2).
        let long_lock_reset_sec = self.long_idle_reset_sec();
        let long_idle_reset_sec =
            long_lock_reset_sec.max(f64::from(self.config.schedule.natural_idle_reset_sec));
        if lock_held_sec >= long_lock_reset_sec || signals.idle_sec >= long_idle_reset_sec {
            if self.active_ms > 0 || self.runtime.completed_micros_since_long > 0 {
                self.active_ms = 0;
                self.defers_used = 0;
                self.target_interval_ms = u64::from(self.config.schedule.micro_interval_sec) * 1000;
                self.runtime.completed_micros_since_long = 0;
                self.pending_kind = Self::compute_next_kind(&self.config, &self.runtime);
                cmds.push(Command::PersistRuntimeState(self.runtime.clone()));
            }
            return;
        }

        // Natural micro-rest deduction:
        // - Screen locked / asleep >= 30s confirms genuine off-screen rest.
        // - Unlocked keyboard/mouse idle >= natural_idle_reset_sec (default 180s) avoids wiping
        //   focus progress during normal reading, thinking, or waiting pauses.
        if lock_held_sec >= self.screen_lock_micro_reset_sec()
            || signals.idle_sec >= f64::from(self.config.schedule.natural_idle_reset_sec)
        {
            self.reset_micro_progress();
            return;
        }

        // Core principle (Eye-Care First): while the display is unlocked and below the off-screen
        // reset threshold, count every second 1:1 (reading docs, watching video, waiting on builds
        // or AI all strain the eyes even without continuous mouse/keyboard input).
        if !signals.screen_locked_or_asleep {
            self.active_ms = self.active_ms.saturating_add(delta_ms);
        }

        let pre_cue_ms = u64::from(self.config.anti_habit.pre_cue_sec) * 1000;
        let trigger_threshold = self.target_interval_ms.saturating_sub(pre_cue_ms);
        if self.active_ms >= trigger_threshold {
            self.enter_pre_break_cue(now_ms, cmds);
        }
    }

    fn enter_pre_break_cue(&mut self, now_ms: u64, cmds: &mut Vec<Command>) {
        self.pending_kind = Self::compute_next_kind(&self.config, &self.runtime);
        self.phase = Phase::PreBreakCue;
        self.pre_cue_started_ms = now_ms;
        self.pre_cue_duration_ms = u64::from(self.config.anti_habit.pre_cue_sec) * 1000;
        self.typing_wait_started_ms = None;
        self.saw_typing_burst = false;

        cmds.push(Command::PreWarmOverlays {
            kind: self.pending_kind,
        });
        cmds.push(Command::ShowPreBreakHud {
            remaining_sec: self.config.anti_habit.pre_cue_sec,
            kind: self.pending_kind,
            can_defer: self.defers_used < self.config.anti_habit.max_defer_count,
        });
    }

    fn tick_pre_break_cue(
        &mut self,
        now_ms: u64,
        signals: &SignalSnapshot,
        cmds: &mut Vec<Command>,
    ) {
        // Natural idle deduction still applies if the user steps away during the 15s cue.
        if signals.idle_sec >= f64::from(self.config.schedule.natural_idle_reset_sec) {
            self.reset_micro_progress();
            self.phase = Phase::Focusing;
            cmds.push(Command::HidePreBreakHud);
            cmds.push(Command::DismissOverlaysImmediately {
                reason: DismissReason::Suppressed,
            });
            return;
        }

        if signals.keystrokes_per_sec >= TYPING_BURST_KEYS_PER_SEC {
            self.saw_typing_burst = true;
        }

        let elapsed_ms = now_ms.saturating_sub(self.pre_cue_started_ms);
        if elapsed_ms < self.pre_cue_duration_ms {
            let rem_sec = (self.pre_cue_duration_ms - elapsed_ms).div_ceil(1000) as u32;
            cmds.push(Command::ShowPreBreakHud {
                remaining_sec: rem_sec,
                kind: self.pending_kind,
                can_defer: self.defers_used < self.config.anti_habit.max_defer_count,
            });
            return;
        }

        // Pre-cue countdown reached 0: check typing cadence deferral (DESIGN.md Section 3.3.1).
        let actively_bursting = signals.keystrokes_per_sec >= TYPING_BURST_KEYS_PER_SEC
            || (self.saw_typing_burst && signals.secs_since_last_keystroke < TYPING_BURST_QUIET_GAP_SEC);

        let max_wait_ms = u64::from(self.config.anti_habit.typing_burst_max_wait_sec) * 1000;
        if actively_bursting && max_wait_ms > 0 {
            let wait_start = *self.typing_wait_started_ms.get_or_insert(now_ms);
            if now_ms.saturating_sub(wait_start) < max_wait_ms {
                cmds.push(Command::ShowPreBreakHud {
                    remaining_sec: 0,
                    kind: self.pending_kind,
                    can_defer: self.defers_used < self.config.anti_habit.max_defer_count,
                });
                return;
            }
        }

        self.enter_break_locked(now_ms, self.pending_kind, cmds);
    }

    fn enter_break_locked(&mut self, now_ms: u64, kind: BreakKind, cmds: &mut Vec<Command>) {
        let total_sec = self.break_duration_sec(kind);
        let friction = FrictionParams::for_skips(self.runtime.consecutive_skips, kind, &self.config);
        let watchdog_sec = total_sec.saturating_add(WATCHDOG_MARGIN_SEC);

        self.pending_kind = kind;
        self.phase = Phase::BreakLocked;
        self.break_seq = self.break_seq.wrapping_add(1);
        self.break_started_ms = now_ms;
        self.break_total_ms = u64::from(total_sec) * 1000;
        self.break_locked_ms = u64::from(friction.locked_calm_sec) * 1000;
        self.break_watchdog_deadline_ms = now_ms.saturating_add(u64::from(watchdog_sec) * 1000);
        self.active_friction = Some(friction);
        self.active_challenge = None;

        cmds.push(Command::HidePreBreakHud);
        cmds.push(Command::EnterBreakOverlay {
            kind,
            total_sec,
            locked_sec: friction.locked_calm_sec,
            watchdog_sec,
        });

        // If configured calm lock is 0, immediately transition to skippable.
        if self.break_locked_ms == 0 {
            self.promote_to_skippable(cmds);
        }
    }

    fn promote_to_skippable(&mut self, cmds: &mut Vec<Command>) {
        let friction = self.active_friction.unwrap_or_else(|| {
            FrictionParams::for_skips(
                self.runtime.consecutive_skips,
                self.pending_kind,
                &self.config,
            )
        });
        let challenge = UnlockChallenge::new(self.config.anti_habit.unlock_mode, friction);
        self.active_challenge = Some(challenge.clone());
        self.phase = Phase::BreakSkippable;
        cmds.push(Command::UnlockBreakOverlay { challenge });
    }

    fn tick_break_locked(&mut self, now_ms: u64, cmds: &mut Vec<Command>) {
        if now_ms >= self.break_watchdog_deadline_ms {
            self.abort_watchdog(cmds);
            return;
        }
        let elapsed_ms = now_ms.saturating_sub(self.break_started_ms);
        if elapsed_ms >= self.break_total_ms {
            self.finish_break_naturally(cmds);
            return;
        }
        if elapsed_ms >= self.break_locked_ms {
            self.promote_to_skippable(cmds);
        }
    }

    fn tick_break_skippable(&mut self, now_ms: u64, cmds: &mut Vec<Command>) {
        if now_ms >= self.break_watchdog_deadline_ms {
            self.abort_watchdog(cmds);
            return;
        }
        let elapsed_ms = now_ms.saturating_sub(self.break_started_ms);
        if elapsed_ms >= self.break_total_ms {
            self.finish_break_naturally(cmds);
        }
    }

    fn finish_break_naturally(&mut self, cmds: &mut Vec<Command>) {
        self.complete_break_state();
        self.phase = Phase::Focusing;
        cmds.push(Command::ScheduleOverlayTeardown {
            delay_sec: TEARDOWN_DELAY_SEC,
        });
        cmds.push(Command::PersistRuntimeState(self.runtime.clone()));
    }

    fn complete_break_state(&mut self) {
        self.active_ms = 0;
        self.defers_used = 0;
        self.target_interval_ms = u64::from(self.config.schedule.micro_interval_sec) * 1000;
        self.runtime.consecutive_skips = 0;
        match self.pending_kind {
            BreakKind::Micro => {
                self.runtime.completed_micros_since_long =
                    self.runtime.completed_micros_since_long.saturating_add(1);
            }
            BreakKind::Long => {
                self.runtime.completed_micros_since_long = 0;
            }
        }
        self.pending_kind = Self::compute_next_kind(&self.config, &self.runtime);
        self.active_challenge = None;
        self.active_friction = None;
        self.manual_break_ignored_reasons.clear();
    }

    fn reset_micro_progress(&mut self) {
        self.active_ms = 0;
        self.defers_used = 0;
        self.target_interval_ms = u64::from(self.config.schedule.micro_interval_sec) * 1000;
    }

    fn abort_watchdog(&mut self, cmds: &mut Vec<Command>) {
        self.reset_micro_progress();
        self.active_challenge = None;
        self.active_friction = None;
        self.phase = Phase::Focusing;
        cmds.push(Command::DismissOverlaysImmediately {
            reason: DismissReason::WatchdogExpired,
        });
    }

    /// Triggered by HUD `+2m` button or `⌘.` during `PreBreakCue`.
    pub fn defer_pre_break(&mut self) -> Vec<Command> {
        if self.phase != Phase::PreBreakCue {
            return Vec::new();
        }
        if self.defers_used >= self.config.anti_habit.max_defer_count {
            return Vec::new();
        }
        self.defers_used += 1;
        let defer_ms = u64::from(PRE_BREAK_DEFER_SEC) * 1000;
        self.target_interval_ms = self.active_ms.saturating_add(defer_ms);
        self.phase = Phase::Focusing;
        vec![
            Command::HidePreBreakHud,
            Command::DismissOverlaysImmediately {
                reason: DismissReason::Suppressed,
            },
        ]
    }

    /// Triggered from the menu bar ("立即进入微休").
    pub fn trigger_break_now(&mut self, now_ms: u64, kind: BreakKind) -> Vec<Command> {
        self.manual_break_ignored_reasons = self.last_suppression_reasons.clone();
        self.suppressed_started_ms = None;
        self.suppressed_primary_reason = None;
        self.grace_trigger_reason = None;
        let mut cmds = Vec::new();
        self.enter_break_locked(now_ms, kind, &mut cmds);
        cmds
    }

    /// Processes a single character during `BreakSkippable` when `unlock_mode == RandomKeys`.
    pub fn submit_unlock_key(&mut self, ch: char) -> Vec<Command> {
        if self.phase != Phase::BreakSkippable {
            return Vec::new();
        }
        let Some(UnlockChallenge::RandomKeys { sequence, matched }) =
            self.active_challenge.as_mut()
        else {
            return Vec::new();
        };
        let mut challenge = RandomKeyChallenge {
            sequence: sequence.clone(),
            matched: *matched,
        };
        match challenge.submit_key(ch) {
            KeySubmitOutcome::Ignored => Vec::new(),
            KeySubmitOutcome::Advanced | KeySubmitOutcome::Reset => {
                *sequence = challenge.sequence;
                *matched = challenge.matched;
                Vec::new()
            }
            KeySubmitOutcome::Completed => self.apply_skip_with_penalty(),
        }
    }

    /// Completes a damped `hold_esc` unlock after the frontend/native layer confirms the full hold.
    pub fn complete_hold_esc(&mut self) -> Vec<Command> {
        if self.phase != Phase::BreakSkippable {
            return Vec::new();
        }
        if !matches!(self.active_challenge, Some(UnlockChallenge::HoldEsc { .. })) {
            return Vec::new();
        }
        self.apply_skip_with_penalty()
    }

    fn apply_skip_with_penalty(&mut self) -> Vec<Command> {
        let friction = self.active_friction.unwrap_or_else(|| {
            FrictionParams::for_skips(
                self.runtime.consecutive_skips,
                self.pending_kind,
                &self.config,
            )
        });
        self.runtime.consecutive_skips = self.runtime.consecutive_skips.saturating_add(1);
        self.active_ms = 0;
        self.defers_used = 0;
        // Retain fatigue debt: remind again in 8m (1st skip) or 5m (2nd+ skip).
        self.target_interval_ms = u64::from(friction.debt_next_interval_sec) * 1000;
        self.active_challenge = None;
        self.active_friction = None;
        self.phase = Phase::Focusing;

        vec![
            Command::DismissOverlaysImmediately {
                reason: DismissReason::Skipped,
            },
            Command::PersistRuntimeState(self.runtime.clone()),
        ]
    }

    pub fn pause_for(&mut self, now_ms: u64, duration_sec: u64) -> Vec<Command> {
        self.suppression.pause_for(now_ms, duration_sec);
        self.force_enter_suppressed(now_ms, SuppressionReason::ManualPause)
    }

    pub fn pause_until_display_disconnect(
        &mut self,
        now_ms: u64,
        external_ids: Vec<String>,
    ) -> Vec<Command> {
        if external_ids.is_empty() {
            return self.pause_for(now_ms, 3600);
        }
        self.suppression
            .pause_until_display_disconnect(external_ids);
        self.force_enter_suppressed(now_ms, SuppressionReason::PausedUntilDisplayDisconnect)
    }

    fn enter_suppressed(&mut self, now_ms: u64, explicit_reason: Option<SuppressionReason>) {
        if self.phase != Phase::Suppressed {
            self.suppressed_started_ms = Some(now_ms);
            self.suppressed_primary_reason = explicit_reason
                .or_else(|| self.last_suppression_reasons.first().cloned());
            self.grace_trigger_reason = None;
        } else if let Some(reason) = explicit_reason {
            self.suppressed_primary_reason = Some(reason);
        }
        self.phase = Phase::Suppressed;
    }

    fn force_enter_suppressed(&mut self, now_ms: u64, reason: SuppressionReason) -> Vec<Command> {
        let mut cmds = Vec::new();
        if matches!(
            self.phase,
            Phase::PreBreakCue | Phase::BreakLocked | Phase::BreakSkippable
        ) {
            cmds.push(Command::HidePreBreakHud);
            cmds.push(Command::DismissOverlaysImmediately {
                reason: DismissReason::Suppressed,
            });
        }
        self.active_challenge = None;
        self.active_friction = None;
        self.enter_suppressed(now_ms, Some(reason));
        cmds
    }

    pub fn resume_manual_pause(&mut self) {
        self.suppression.clear_manual_pause();
        if self.phase == Phase::Suppressed && self.last_suppression_reasons.iter().all(|r| {
            matches!(
                r,
                SuppressionReason::ManualPause | SuppressionReason::PausedUntilDisplayDisconnect
            )
        }) {
            self.suppressed_started_ms = None;
            self.suppressed_primary_reason = None;
            self.grace_trigger_reason = None;
            self.phase = Phase::Focusing;
        }
    }

    /// Hardware fail-safe escape chord (DESIGN.md Section 6.2.2).
    pub fn emergency_failsafe(&mut self) -> Vec<Command> {
        self.reset_micro_progress();
        self.active_challenge = None;
        self.active_friction = None;
        self.suppressed_started_ms = None;
        self.suppressed_primary_reason = None;
        self.grace_trigger_reason = None;
        self.phase = Phase::Focusing;
        vec![
            Command::HidePreBreakHud,
            Command::DismissOverlaysImmediately {
                reason: DismissReason::EmergencyFailSafe,
            },
        ]
    }

    pub fn snapshot(&self, now_ms: u64) -> UiSnapshot {
        let next_break_in_sec = self
            .target_interval_ms
            .saturating_sub(self.active_ms)
            .div_ceil(1000) as u32;

        let (pre_cue_remaining_sec, waiting_for_typing_pause) = if self.phase == Phase::PreBreakCue
        {
            let elapsed = now_ms.saturating_sub(self.pre_cue_started_ms);
            if elapsed < self.pre_cue_duration_ms {
                (
                    (self.pre_cue_duration_ms - elapsed).div_ceil(1000) as u32,
                    false,
                )
            } else {
                (0, true)
            }
        } else {
            (0, false)
        };

        let (break_total_sec, break_elapsed_sec, break_remaining_sec, locked_remaining_sec) =
            if matches!(self.phase, Phase::BreakLocked | Phase::BreakSkippable) {
                let elapsed_ms = now_ms
                    .saturating_sub(self.break_started_ms)
                    .min(self.break_total_ms);
                let rem_ms = self.break_total_ms.saturating_sub(elapsed_ms);
                let lock_rem_ms = self.break_locked_ms.saturating_sub(elapsed_ms);
                (
                    (self.break_total_ms / 1000) as u32,
                    (elapsed_ms / 1000) as u32,
                    rem_ms.div_ceil(1000) as u32,
                    lock_rem_ms.div_ceil(1000) as u32,
                )
            } else {
                (0, 0, 0, 0)
            };

        let grace_remaining_sec = if self.phase == Phase::PostSuppressionGrace {
            let grace_ms = u64::from(self.config.suppression.post_meeting_grace_sec) * 1000;
            grace_ms
                .saturating_sub(now_ms.saturating_sub(self.grace_started_ms))
                .div_ceil(1000) as u32
        } else {
            0
        };

        UiSnapshot {
            seq: 0,
            language: self.config.language,
            appearance: self.config.appearance,
            phase: self.phase,
            break_kind: self.pending_kind,
            break_seq: self.break_seq,
            next_break_in_sec,
            pre_cue_remaining_sec,
            waiting_for_typing_pause,
            can_defer: self.defers_used < self.config.anti_habit.max_defer_count,
            defers_used: self.defers_used,
            max_defers: self.config.anti_habit.max_defer_count,
            break_total_sec,
            break_elapsed_sec,
            break_remaining_sec,
            locked_remaining_sec,
            unlock_challenge: self.active_challenge.clone(),
            suppression_reasons: self.last_suppression_reasons.clone(),
            grace_remaining_sec,
            grace_trigger_reason: if self.phase == Phase::PostSuppressionGrace {
                self.grace_trigger_reason.clone()
            } else {
                None
            },
            consecutive_skips: self.runtime.consecutive_skips,
            completed_micros_since_long: self.runtime.completed_micros_since_long,
            long_every_n_micros: self.config.schedule.long_every_n_micros,
            manual_pause_remaining_sec: self.suppression.manual_pause_remaining_sec(now_ms),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::UnlockMode;
    use crate::signals::DisplayFingerprint;

    fn active_signals() -> SignalSnapshot {
        SignalSnapshot {
            idle_sec: 0.2,
            keystrokes_per_sec: 0.0,
            secs_since_last_keystroke: 5.0,
            ..Default::default()
        }
    }

    fn fast_config() -> Config {
        let mut cfg = Config::default();
        cfg.schedule.micro_interval_sec = 60;
        cfg.schedule.micro_duration_sec = 20;
        cfg.schedule.long_every_n_micros = 4;
        cfg.schedule.long_duration_sec = 60;
        cfg.schedule.natural_idle_reset_sec = 30;
        cfg.anti_habit.pre_cue_sec = 10;
        cfg.anti_habit.locked_calm_micro_sec = 5;
        cfg.anti_habit.locked_calm_long_sec = 8;
        cfg.anti_habit.typing_burst_max_wait_sec = 30;
        cfg.suppression.mic_debounce_sec = 4;
        cfg.suppression.post_meeting_grace_sec = 15;
        cfg.sanitized()
    }

    fn step_seconds(
        fsm: &mut FsmEngine,
        start_ms: u64,
        secs: u64,
        sig: &SignalSnapshot,
    ) -> (u64, Vec<Command>) {
        let mut all = Vec::new();
        let mut t = start_ms;
        for _ in 0..secs {
            t += 1000;
            all.extend(fsm.tick(t, sig));
        }
        (t, all)
    }

    #[test]
    fn full_micro_break_lifecycle_and_natural_completion() {
        let mut fsm = FsmEngine::new(fast_config(), RuntimeState::default());
        let sig = active_signals();
        fsm.tick(0, &sig);

        // 49s -> still Focusing
        let (t, _) = step_seconds(&mut fsm, 0, 49, &sig);
        assert_eq!(fsm.phase(), Phase::Focusing);

        // 50s (= 60 - 10 pre_cue_sec) -> PreBreakCue + PreWarmOverlays
        let (t, cmds) = step_seconds(&mut fsm, t, 1, &sig);
        assert_eq!(fsm.phase(), Phase::PreBreakCue);
        assert!(cmds
            .iter()
            .any(|c| matches!(c, Command::PreWarmOverlays { kind: BreakKind::Micro })));

        // 10s later -> BreakLocked
        let (t, cmds) = step_seconds(&mut fsm, t, 10, &sig);
        assert_eq!(fsm.phase(), Phase::BreakLocked);
        assert!(cmds.iter().any(|c| matches!(
            c,
            Command::EnterBreakOverlay {
                kind: BreakKind::Micro,
                total_sec: 20,
                locked_sec: 5,
                watchdog_sec: 25
            }
        )));

        // Locked vacuum period: submitting random keys does nothing
        assert!(fsm.submit_unlock_key('A').is_empty());

        // After 5s calm lock -> BreakSkippable
        let (t, cmds) = step_seconds(&mut fsm, t, 5, &sig);
        assert_eq!(fsm.phase(), Phase::BreakSkippable);
        assert!(cmds
            .iter()
            .any(|c| matches!(c, Command::UnlockBreakOverlay { .. })));

        // Remaining 15s -> completes naturally, schedules T+3s teardown
        let (_, cmds) = step_seconds(&mut fsm, t, 15, &sig);
        assert_eq!(fsm.phase(), Phase::Focusing);
        assert_eq!(fsm.runtime_state().completed_micros_since_long, 1);
        assert_eq!(fsm.runtime_state().consecutive_skips, 0);
        assert!(cmds
            .iter()
            .any(|c| matches!(c, Command::ScheduleOverlayTeardown { delay_sec: 3 })));
    }

    #[test]
    fn natural_idle_deducts_micro_and_long_progress() {
        let mut fsm = FsmEngine::new(fast_config(), RuntimeState {
            consecutive_skips: 0,
            completed_micros_since_long: 2,
        });
        let active = active_signals();
        fsm.tick(0, &active);

        let (t, _) = step_seconds(&mut fsm, 0, 40, &active);
        assert!(fsm.snapshot(t).next_break_in_sec <= 20);

        // 30s natural idle resets micro timer back to full 60s
        let mut idle_micro = active.clone();
        idle_micro.idle_sec = 30.0;
        let (t, _) = step_seconds(&mut fsm, t, 1, &idle_micro);
        assert_eq!(fsm.snapshot(t).next_break_in_sec, 60);
        assert_eq!(fsm.runtime_state().completed_micros_since_long, 2);

        // Long idle (>= long_duration_sec + 60 = 120s) also clears long-break counter
        let mut idle_long = active.clone();
        idle_long.idle_sec = 120.0;
        fsm.tick(t + 1000, &idle_long);
        assert_eq!(fsm.runtime_state().completed_micros_since_long, 0);
    }

    #[test]
    fn reading_pauses_keep_progress_and_screen_lock_resets_at_30s() {
        let mut cfg = Config::default();
        cfg.schedule.micro_interval_sec = 1200;
        assert_eq!(cfg.schedule.natural_idle_reset_sec, 180);

        let mut fsm = FsmEngine::new(
            cfg,
            RuntimeState {
                consecutive_skips: 0,
                completed_micros_since_long: 2,
            },
        );
        let active = active_signals();
        fsm.tick(0, &active);

        // 600s active interaction -> 600s remaining
        let (t, _) = step_seconds(&mut fsm, 0, 600, &active);
        assert_eq!(fsm.snapshot(t).next_break_in_sec, 600);

        // Reading / thinking / watching video without touching mouse or keyboard (< 180s)
        // still counts 1:1 toward eye-strain so breaks always arrive on time.
        let mut reading = active.clone();
        reading.idle_sec = 35.0;
        let (t, _) = step_seconds(&mut fsm, t, 30, &reading);
        assert_eq!(fsm.snapshot(t).next_break_in_sec, 570);

        let mut passive_viewing = active.clone();
        passive_viewing.idle_sec = 120.0;
        let (t, _) = step_seconds(&mut fsm, t, 20, &passive_viewing);
        assert_eq!(fsm.snapshot(t).next_break_in_sec, 550);

        // Brief screen lock (< 30s) pauses without resetting micro progress.
        let mut locked = active.clone();
        locked.screen_locked_or_asleep = true;
        locked.idle_sec = 10.0;
        let (t, _) = step_seconds(&mut fsm, t, 20, &locked);
        assert_eq!(fsm.snapshot(t).next_break_in_sec, 550);

        // Continuing screen lock past 30s resets micro progress while keeping long counter.
        let (t, _) = step_seconds(&mut fsm, t, 11, &locked);
        assert_eq!(fsm.snapshot(t).next_break_in_sec, 1200);
        assert_eq!(fsm.runtime_state().completed_micros_since_long, 2);

        // Unlocked idle >= natural_idle_reset_sec (180s) also resets micro progress.
        let (t, _) = step_seconds(&mut fsm, t, 100, &active);
        assert_eq!(fsm.snapshot(t).next_break_in_sec, 1100);
        let mut away = active.clone();
        away.idle_sec = 180.0;
        let (t, _) = step_seconds(&mut fsm, t, 1, &away);
        assert_eq!(fsm.snapshot(t).next_break_in_sec, 1200);
        assert_eq!(fsm.runtime_state().completed_micros_since_long, 2);
    }

    #[test]
    fn passive_meeting_viewing_accrues_debt_and_triggers_post_grace_break() {
        let mut fsm = FsmEngine::new(fast_config(), RuntimeState::default());
        let mut meeting = active_signals();
        meeting.meeting_window_active = true;
        // Listening / watching shared screen for 10 minutes without touching keyboard or mouse.
        meeting.idle_sec = 600.0;

        fsm.tick(0, &meeting);
        // 5s window debounce + 60s passive meeting viewing fills the full micro interval debt.
        let (t, _) = step_seconds(&mut fsm, 0, 65, &meeting);
        assert_eq!(fsm.phase(), Phase::Suppressed);
        assert_eq!(fsm.snapshot(t).next_break_in_sec, 0);

        // Meeting ends after >= 30s suppression -> soft landing grace (15s in fast_config)
        // preserving the trigger reason -> immediately enters PreBreakCue.
        let mut after = active_signals();
        after.idle_sec = 10.0;
        let (t, _) = step_seconds(&mut fsm, t, 1, &after);
        assert_eq!(fsm.phase(), Phase::PostSuppressionGrace);
        assert_eq!(
            fsm.snapshot(t).grace_trigger_reason,
            Some(SuppressionReason::MeetingWindow)
        );
        let (t, _) = step_seconds(&mut fsm, t, 15, &after);
        assert_eq!(fsm.phase(), Phase::PreBreakCue);
        assert_eq!(fsm.snapshot(t).grace_trigger_reason, None);
    }

    #[test]
    fn typing_cadence_defers_break_until_pause_or_30s_cap() {
        let mut fsm = FsmEngine::new(fast_config(), RuntimeState::default());
        let sig = active_signals();
        fsm.tick(0, &sig);
        let (t, _) = step_seconds(&mut fsm, 0, 50, &sig);
        assert_eq!(fsm.phase(), Phase::PreBreakCue);

        // Rapid typing throughout cue and past T-0
        let mut burst = active_signals();
        burst.keystrokes_per_sec = 5.0;
        burst.secs_since_last_keystroke = 0.1;
        let (t, _) = step_seconds(&mut fsm, t, 20, &burst);
        assert_eq!(fsm.phase(), Phase::PreBreakCue);
        assert!(fsm.snapshot(t).waiting_for_typing_pause);

        // Pause >= 1.5s -> enters BreakLocked cleanly on the sentence boundary
        let mut paused = active_signals();
        paused.keystrokes_per_sec = 0.0;
        paused.secs_since_last_keystroke = 1.6;
        fsm.tick(t + 1000, &paused);
        assert_eq!(fsm.phase(), Phase::BreakLocked);
    }

    #[test]
    fn typing_cadence_respects_30s_hard_cap() {
        let mut fsm = FsmEngine::new(fast_config(), RuntimeState::default());
        let sig = active_signals();
        fsm.tick(0, &sig);
        let (t, _) = step_seconds(&mut fsm, 0, 50, &sig);

        let mut burst = active_signals();
        burst.keystrokes_per_sec = 6.0;
        burst.secs_since_last_keystroke = 0.05;
        // 10s pre_cue + 30s hard cap -> enters BreakLocked even if still typing
        let (t, _) = step_seconds(&mut fsm, t, 39, &burst);
        assert_eq!(fsm.phase(), Phase::PreBreakCue);
        fsm.tick(t + 1000, &burst);
        assert_eq!(fsm.phase(), Phase::BreakLocked);
    }

    #[test]
    fn pre_break_defer_limited_to_max_defer_count() {
        let mut fsm = FsmEngine::new(fast_config(), RuntimeState::default());
        let sig = active_signals();
        fsm.tick(0, &sig);
        let (t, _) = step_seconds(&mut fsm, 0, 50, &sig);
        assert_eq!(fsm.phase(), Phase::PreBreakCue);

        // 1st defer (+120s) succeeds
        let cmds = fsm.defer_pre_break();
        assert_eq!(fsm.phase(), Phase::Focusing);
        assert!(cmds.iter().any(|c| matches!(c, Command::HidePreBreakHud)));
        assert_eq!(fsm.snapshot(t).next_break_in_sec, 120);

        // Advance to next cue -> can_defer is now false
        let (t, _) = step_seconds(&mut fsm, t, 110, &sig);
        assert_eq!(fsm.phase(), Phase::PreBreakCue);
        assert!(!fsm.snapshot(t).can_defer);
        assert!(fsm.defer_pre_break().is_empty());
    }

    #[test]
    fn adaptive_friction_escalates_and_retains_debt_on_consecutive_skips() {
        let mut cfg = fast_config();
        cfg.schedule.micro_interval_sec = 1200;
        let mut fsm = FsmEngine::new(cfg, RuntimeState::default());
        let sig = active_signals();
        fsm.tick(0, &sig);

        // 1st break: 5s calm, 3 random keys -> skip -> debt interval 8m (480s)
        fsm.trigger_break_now(1000, BreakKind::Micro);
        let (t, _) = step_seconds(&mut fsm, 1000, 5, &sig);
        assert_eq!(fsm.phase(), Phase::BreakSkippable);
        let seq = match fsm.snapshot(t).unlock_challenge {
            Some(UnlockChallenge::RandomKeys { sequence, .. }) => sequence,
            other => panic!("expected random keys, got {other:?}"),
        };
        assert_eq!(seq.len(), 3);
        // Wrong key resets sequence instead of unlocking
        let wrong = if seq[0] == 'A' { 'B' } else { 'A' };
        assert!(fsm.submit_unlock_key(wrong).is_empty());
        assert_eq!(fsm.phase(), Phase::BreakSkippable);

        // Now enter the refreshed sequence correctly
        let seq = match fsm.snapshot(t).unlock_challenge {
            Some(UnlockChallenge::RandomKeys { sequence, .. }) => sequence,
            _ => unreachable!(),
        };
        let mut skip_cmds = Vec::new();
        for ch in seq {
            skip_cmds.extend(fsm.submit_unlock_key(ch));
        }
        assert_eq!(fsm.phase(), Phase::Focusing);
        assert_eq!(fsm.runtime_state().consecutive_skips, 1);
        assert_eq!(fsm.snapshot(t).next_break_in_sec, 480);
        assert!(skip_cmds.iter().any(|c| matches!(
            c,
            Command::DismissOverlaysImmediately {
                reason: DismissReason::Skipped
            }
        )));

        // 2nd consecutive break: calm escalates to 8s, 5 keys, debt interval 5m (300s)
        fsm.trigger_break_now(t + 1000, BreakKind::Micro);
        let (t2, _) = step_seconds(&mut fsm, t + 1000, 7, &sig);
        assert_eq!(fsm.phase(), Phase::BreakLocked);
        let (t2, _) = step_seconds(&mut fsm, t2, 1, &sig);
        assert_eq!(fsm.phase(), Phase::BreakSkippable);
        let seq2 = match fsm.snapshot(t2).unlock_challenge {
            Some(UnlockChallenge::RandomKeys { sequence, .. }) => sequence,
            _ => unreachable!(),
        };
        assert_eq!(seq2.len(), 5);
        for ch in seq2 {
            fsm.submit_unlock_key(ch);
        }
        assert_eq!(fsm.runtime_state().consecutive_skips, 2);
        assert_eq!(fsm.snapshot(t2).next_break_in_sec, 300);

        // 3rd consecutive break: calm escalates to 12s, 6 keys
        fsm.trigger_break_now(t2 + 1000, BreakKind::Micro);
        let (t3, _) = step_seconds(&mut fsm, t2 + 1000, 12, &sig);
        assert_eq!(fsm.phase(), Phase::BreakSkippable);
        let seq3 = match fsm.snapshot(t3).unlock_challenge {
            Some(UnlockChallenge::RandomKeys { sequence, .. }) => sequence,
            _ => unreachable!(),
        };
        assert_eq!(seq3.len(), 6);
    }

    #[test]
    fn hold_esc_mode_works_only_after_calm_period() {
        let mut cfg = fast_config();
        cfg.anti_habit.unlock_mode = UnlockMode::HoldEsc;
        let mut fsm = FsmEngine::new(cfg, RuntimeState::default());
        let sig = active_signals();
        fsm.tick(0, &sig);
        fsm.trigger_break_now(1000, BreakKind::Micro);
        assert!(fsm.complete_hold_esc().is_empty());

        let (t, _) = step_seconds(&mut fsm, 1000, 5, &sig);
        assert!(matches!(
            fsm.snapshot(t).unlock_challenge,
            Some(UnlockChallenge::HoldEsc { required_ms: 2500 })
        ));
        let cmds = fsm.complete_hold_esc();
        assert_eq!(fsm.phase(), Phase::Focusing);
        assert!(!cmds.is_empty());
    }

    #[test]
    fn mic_debounce_ignores_brief_voice_and_suppresses_real_call() {
        let mut cfg = fast_config();
        cfg.schedule.micro_interval_sec = 120;
        let mut fsm = FsmEngine::new(cfg, RuntimeState::default());
        let mut sig = active_signals();
        sig.mic_active = true;

        // 3s mic burst (< 4s debounce) does NOT trigger suppression
        fsm.tick(0, &sig);
        let (t, _) = step_seconds(&mut fsm, 0, 3, &sig);
        assert_eq!(fsm.phase(), Phase::Focusing);

        // At 4s continuous mic usage -> Suppressed
        let (t, _) = step_seconds(&mut fsm, t, 1, &sig);
        assert_eq!(fsm.phase(), Phase::Suppressed);

        // Sustaining call for >= 30s before hanging up enters PostSuppressionGrace with cause.
        let (t, _) = step_seconds(&mut fsm, t, 30, &sig);
        sig.mic_active = false;
        let (t, _) = step_seconds(&mut fsm, t, 1, &sig);
        assert_eq!(fsm.phase(), Phase::PostSuppressionGrace);
        assert_eq!(
            fsm.snapshot(t).grace_trigger_reason,
            Some(SuppressionReason::MicOrCamera)
        );

        let (t, _) = step_seconds(&mut fsm, t, 15, &sig);
        assert_eq!(fsm.phase(), Phase::Focusing);
        assert_eq!(fsm.snapshot(t).grace_trigger_reason, None);
    }

    #[test]
    fn transient_window_popup_debounced_and_brief_suppression_skips_grace() {
        let mut fsm = FsmEngine::new(fast_config(), RuntimeState::default());
        let mut popup = active_signals();
        popup.screen_sharing_active = true;

        // Single-scan transient popup lasting 4s (< 5s debounce) never suppresses or enters grace.
        fsm.tick(0, &popup);
        let (t, _) = step_seconds(&mut fsm, 0, 4, &popup);
        assert_eq!(fsm.phase(), Phase::Focusing);

        let clear = active_signals();
        let (t, _) = step_seconds(&mut fsm, t, 1, &clear);
        assert_eq!(fsm.phase(), Phase::Focusing);
        assert_eq!(fsm.snapshot(t).grace_trigger_reason, None);

        // Brief suppression (< 30s) returns straight to Focusing without a 150s post-meeting grace.
        let mut brief_meeting = active_signals();
        brief_meeting.meeting_window_active = true;
        let (t, _) = step_seconds(&mut fsm, t, 6, &brief_meeting);
        assert_eq!(fsm.phase(), Phase::Suppressed);
        let (t, _) = step_seconds(&mut fsm, t, 10, &brief_meeting);
        assert_eq!(fsm.phase(), Phase::Suppressed);

        let (t, _) = step_seconds(&mut fsm, t, 1, &clear);
        assert_eq!(fsm.phase(), Phase::Focusing);
        assert_eq!(fsm.snapshot(t).grace_trigger_reason, None);

        // Real sustained screen sharing (>= 30s suppressed) enters grace and exposes the reason.
        let (t, _) = step_seconds(&mut fsm, t, 36, &popup);
        assert_eq!(fsm.phase(), Phase::Suppressed);
        let (t, _) = step_seconds(&mut fsm, t, 1, &clear);
        assert_eq!(fsm.phase(), Phase::PostSuppressionGrace);
        assert_eq!(
            fsm.snapshot(t).grace_trigger_reason,
            Some(SuppressionReason::ScreenSharing)
        );
    }

    #[test]
    fn unfamiliar_display_and_mirror_preempt_active_break_immediately() {
        let mut cfg = fast_config();
        cfg.suppression
            .trusted_displays
            .push("vendor:10ac-model:d0b3-serial:1".to_string());
        let mut fsm = FsmEngine::new(cfg, RuntimeState::default());
        let sig = active_signals();
        fsm.tick(0, &sig);
        fsm.trigger_break_now(1000, BreakKind::Micro);
        assert_eq!(fsm.phase(), Phase::BreakLocked);

        // Plug in an untrusted conference projector -> instant dismissal
        let mut projector = active_signals();
        projector.external_displays.push(DisplayFingerprint {
            id: "vendor:9999-model:0001-serial:42".to_string(),
            name: "Boardroom HDMI".to_string(),
            is_builtin: false,
            is_virtual_or_airplay: false,
        });
        let cmds = fsm.tick(1050, &projector);
        assert_eq!(fsm.phase(), Phase::Suppressed);
        assert!(cmds.iter().any(|c| matches!(
            c,
            Command::DismissOverlaysImmediately {
                reason: DismissReason::Suppressed
            }
        )));
    }

    #[test]
    fn fullscreen_ide_is_not_suppressed_but_keynote_is() {
        let mut fsm = FsmEngine::new(fast_config(), RuntimeState::default());
        let mut vscode = active_signals();
        vscode.frontmost_bundle_id = Some("com.microsoft.VSCode".to_string());
        vscode.frontmost_is_fullscreen = true;
        fsm.tick(0, &vscode);
        fsm.tick(1000, &vscode);
        assert_eq!(fsm.phase(), Phase::Focusing);

        let mut keynote = vscode.clone();
        keynote.frontmost_bundle_id = Some("com.apple.iWork.Keynote".to_string());
        fsm.tick(2000, &keynote);
        assert_eq!(fsm.phase(), Phase::Suppressed);
    }

    #[test]
    fn config_roundtrip_and_sanitization() {
        let src = r#"
[schedule]
micro_interval_sec = 5
micro_duration_sec = 20

[anti_habit]
unlock_mode = "hold_esc"
"#;
        let cfg = Config::from_toml_str(src).unwrap();
        assert_eq!(cfg.schedule.micro_interval_sec, 60); // clamped safely
        assert_eq!(cfg.anti_habit.unlock_mode, UnlockMode::HoldEsc);
        let serialized = cfg.to_toml_string().unwrap();
        let reparsed = Config::from_toml_str(&serialized).unwrap();
        assert_eq!(cfg, reparsed);
        assert_eq!(cfg.language, Language::Zh);
        assert_eq!(cfg.appearance, Appearance::System);
        assert!(!cfg.launch_at_login);

        let en_cfg = Config::from_toml_str(
            "language = \"en\"\nappearance = \"dark\"\nlaunch_at_login = true\n",
        )
        .unwrap();
        assert_eq!(en_cfg.language, Language::En);
        assert_eq!(en_cfg.appearance, Appearance::Dark);
        assert!(en_cfg.launch_at_login);
        let en_roundtrip = Config::from_toml_str(&en_cfg.to_toml_string().unwrap()).unwrap();
        assert!(en_roundtrip.launch_at_login);
    }

    #[test]
    fn screen_lock_during_break_completes_rest_and_dismisses_immediately() {
        let mut fsm = FsmEngine::new(fast_config(), RuntimeState::default());
        let sig = active_signals();
        fsm.tick(0, &sig);
        fsm.trigger_break_now(1000, BreakKind::Micro);
        assert_eq!(fsm.phase(), Phase::BreakLocked);

        let mut locked = sig.clone();
        locked.screen_locked_or_asleep = true;
        let cmds = fsm.tick(2000, &locked);
        assert_eq!(fsm.phase(), Phase::Focusing);
        assert_eq!(fsm.runtime_state().completed_micros_since_long, 1);
        assert!(cmds.iter().any(|c| matches!(
            c,
            Command::DismissOverlaysImmediately {
                reason: DismissReason::ScreenLocked
            }
        )));
    }

    #[test]
    fn watchdog_aborts_break_if_elapsed_exceeds_hard_cap() {
        let mut fsm = FsmEngine::new(fast_config(), RuntimeState::default());
        let sig = active_signals();
        fsm.tick(0, &sig);
        fsm.trigger_break_now(1000, BreakKind::Micro);
        // micro_duration = 20s, watchdog = 25s -> jump past 26s
        let cmds = fsm.tick(27_000, &sig);
        assert_eq!(fsm.phase(), Phase::Focusing);
        assert!(cmds.iter().any(|c| matches!(
            c,
            Command::DismissOverlaysImmediately {
                reason: DismissReason::WatchdogExpired
            }
        )));
    }

    #[test]
    fn pause_until_display_disconnect_resumes_when_unplugged() {
        let mut cfg = fast_config();
        let disp_id = "vendor:10ac-model:d0b3-serial:77".to_string();
        cfg.suppression.trusted_displays.push(disp_id.clone());
        let mut fsm = FsmEngine::new(cfg, RuntimeState::default());

        let mut with_ext = active_signals();
        with_ext.external_displays.push(DisplayFingerprint {
            id: disp_id.clone(),
            name: "Dell".to_string(),
            is_builtin: false,
            is_virtual_or_airplay: false,
        });

        fsm.tick(0, &with_ext);
        fsm.pause_until_display_disconnect(1000, vec![disp_id]);
        assert_eq!(fsm.phase(), Phase::Suppressed);

        // Still plugged in for 30s -> stays Suppressed
        fsm.tick(31_000, &with_ext);
        assert_eq!(fsm.phase(), Phase::Suppressed);

        // Unplugged -> transitions to PostSuppressionGrace with cause preserved
        let unplugged = active_signals();
        fsm.tick(32_000, &unplugged);
        assert_eq!(fsm.phase(), Phase::PostSuppressionGrace);
        assert_eq!(
            fsm.snapshot(32_000).grace_trigger_reason,
            Some(SuppressionReason::PausedUntilDisplayDisconnect)
        );
    }

    #[test]
    fn fourth_cycle_promotes_to_long_break_and_resets_counter() {
        let mut fsm = FsmEngine::new(
            fast_config(),
            RuntimeState {
                consecutive_skips: 0,
                completed_micros_since_long: 3,
            },
        );
        let sig = active_signals();
        fsm.tick(0, &sig);
        let (t, cmds) = step_seconds(&mut fsm, 0, 50, &sig);
        assert!(cmds
            .iter()
            .any(|c| matches!(c, Command::PreWarmOverlays { kind: BreakKind::Long })));

        let (t, _) = step_seconds(&mut fsm, t, 10, &sig);
        assert_eq!(fsm.phase(), Phase::BreakLocked);
        // long_duration = 60s in fast_config
        let (_, _) = step_seconds(&mut fsm, t, 60, &sig);
        assert_eq!(fsm.phase(), Phase::Focusing);
        assert_eq!(fsm.runtime_state().completed_micros_since_long, 0);
    }

    #[test]
    fn manual_break_now_survives_preexisting_suppression_but_aborts_on_new_mirroring() {
        let mut fsm = FsmEngine::new(fast_config(), RuntimeState::default());
        let mut sig = active_signals();
        sig.external_displays.push(DisplayFingerprint {
            id: "vendor:1111-model:2222-serial:3".to_string(),
            name: "Desk HDMI".to_string(),
            is_builtin: false,
            is_virtual_or_airplay: false,
        });
        fsm.tick(0, &sig);
        fsm.tick(1000, &sig);
        assert_eq!(fsm.phase(), Phase::Suppressed);

        // User explicitly clicks "Break Now": must stay in BreakLocked across subsequent ticks
        fsm.trigger_break_now(2000, BreakKind::Micro);
        assert_eq!(fsm.phase(), Phase::BreakLocked);
        fsm.tick(3000, &sig);
        assert_eq!(fsm.phase(), Phase::BreakLocked);

        // If a NEW urgent suppression starts mid-break (e.g. mirroring turned on), still abort immediately
        let mut mirrored = sig.clone();
        mirrored.display_mirrored = true;
        let cmds = fsm.tick(3500, &mirrored);
        assert_eq!(fsm.phase(), Phase::Suppressed);
        assert!(cmds.iter().any(|c| matches!(
            c,
            Command::DismissOverlaysImmediately {
                reason: DismissReason::Suppressed
            }
        )));
    }

    #[test]
    fn focus_progress_roundtrip_and_clamping() {
        let mut fsm = FsmEngine::new(fast_config(), RuntimeState::default());
        let sig = active_signals();
        fsm.tick(0, &sig);
        let (t, _) = step_seconds(&mut fsm, 0, 25, &sig);
        let (active_ms, target_ms, defers_used) = fsm.focus_progress();
        assert_eq!(active_ms, 25_000);
        assert_eq!(target_ms, 60_000);
        assert_eq!(defers_used, 0);

        let mut restored = FsmEngine::new(fast_config(), RuntimeState::default());
        restored.restore_focus_progress(active_ms, target_ms, defers_used);
        assert_eq!(restored.focus_progress(), (25_000, 60_000, 0));
        assert_eq!(restored.snapshot(t).next_break_in_sec, 35);

        // Out-of-bounds values are clamped safely.
        restored.restore_focus_progress(99_999_999, 99_999_999, 99);
        let (clamped_active, clamped_target, clamped_defers) = restored.focus_progress();
        assert!(clamped_active <= clamped_target);
        assert_eq!(clamped_defers, fast_config().anti_habit.max_defer_count);
    }
}
