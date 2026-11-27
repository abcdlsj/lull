use crate::config::{Config, UnlockMode};
use crate::fsm::BreakKind;
use rand::Rng;
use serde::{Deserialize, Serialize};

/// Unambiguous uppercase alphabet (omits I, O, L to avoid visual confusion under dim frost).
const CHALLENGE_ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrictionParams {
    pub locked_calm_sec: u32,
    pub random_key_len: usize,
    pub hold_esc_ms: u32,
    /// Shortened next micro-break interval after skipping (fatigue debt retention).
    pub debt_next_interval_sec: u32,
}

impl FrictionParams {
    /// Computes adaptive friction escalating across consecutive skips (DESIGN.md Section 3.3.4):
    /// - 1st skip (`consecutive_skips == 0`): 5s micro / 8s long calm, 3 keys or 2.5s hold, next in 8m
    /// - 2nd skip (`consecutive_skips == 1`): 8s calm, 5 keys or 3.5s hold, next in 5m
    /// - 3rd+ skip (`consecutive_skips >= 2`): 12s calm, 6 keys or 5.0s hold, next in 5m
    pub fn for_skips(consecutive_skips: u32, kind: BreakKind, config: &Config) -> Self {
        let base_calm = match kind {
            BreakKind::Micro => config.anti_habit.locked_calm_micro_sec,
            BreakKind::Long => config.anti_habit.locked_calm_long_sec,
        };
        let break_dur = match kind {
            BreakKind::Micro => config.schedule.micro_duration_sec,
            BreakKind::Long => config.schedule.long_duration_sec,
        };
        let max_calm = break_dur.saturating_sub(2);

        let (calm, key_len, hold_ms, debt_interval) = match consecutive_skips {
            0 => (base_calm, 3, 2500, 480),
            1 => (base_calm.max(8), 5, 3500, 300),
            _ => (base_calm.max(12), 6, 5000, 300),
        };

        Self {
            locked_calm_sec: calm.min(max_calm),
            random_key_len: key_len,
            hold_esc_ms: hold_ms,
            debt_next_interval_sec: debt_interval.min(config.schedule.micro_interval_sec),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RandomKeyChallenge {
    pub sequence: Vec<char>,
    pub matched: usize,
}

impl RandomKeyChallenge {
    pub fn generate(len: usize) -> Self {
        let mut rng = rand::thread_rng();
        Self::generate_with_rng(len, &mut rng)
    }

    pub fn generate_with_rng<R: Rng>(len: usize, rng: &mut R) -> Self {
        let count = len.clamp(3, 8);
        let mut sequence = Vec::with_capacity(count);
        while sequence.len() < count {
            let idx = rng.gen_range(0..CHALLENGE_ALPHABET.len());
            let ch = CHALLENGE_ALPHABET[idx] as char;
            // Prevent adjacent duplicates so the user must deliberately move fingers.
            if sequence.last().copied() != Some(ch) {
                sequence.push(ch);
            }
        }
        Self {
            sequence,
            matched: 0,
        }
    }

    /// Processes a typed character. Returns `Some(true)` if the challenge is now complete,
    /// `Some(false)` if the key matched the next character, or `None` if it missed and
    /// regenerated a fresh sequence.
    pub fn submit_key(&mut self, input: char) -> KeySubmitOutcome {
        let upper = input.to_ascii_uppercase();
        if !upper.is_ascii_alphabetic() {
            return KeySubmitOutcome::Ignored;
        }
        if let Some(&expected) = self.sequence.get(self.matched) {
            if upper == expected {
                self.matched += 1;
                if self.matched >= self.sequence.len() {
                    return KeySubmitOutcome::Completed;
                }
                return KeySubmitOutcome::Advanced;
            }
        }
        // Wrong key regenerates the sequence so muscle memory / mashing cannot brute-force it.
        *self = Self::generate(self.sequence.len());
        KeySubmitOutcome::Reset
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeySubmitOutcome {
    Ignored,
    Advanced,
    Reset,
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum UnlockChallenge {
    RandomKeys {
        sequence: Vec<char>,
        matched: usize,
    },
    HoldEsc {
        required_ms: u32,
    },
}

impl UnlockChallenge {
    pub fn new(mode: UnlockMode, params: FrictionParams) -> Self {
        match mode {
            UnlockMode::RandomKeys => {
                let c = RandomKeyChallenge::generate(params.random_key_len);
                Self::RandomKeys {
                    sequence: c.sequence,
                    matched: c.matched,
                }
            }
            UnlockMode::HoldEsc => Self::HoldEsc {
                required_ms: params.hold_esc_ms,
            },
        }
    }
}
