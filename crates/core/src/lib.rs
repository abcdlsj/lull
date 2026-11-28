pub mod config;
pub mod friction;
pub mod fsm;
pub mod signals;

pub use config::{
    AntiHabitConfig, Appearance, Config, Language, RuntimeState, ScheduleConfig, SuppressionConfig,
    UnlockMode,
};
pub use friction::{FrictionParams, RandomKeyChallenge, UnlockChallenge};
pub use fsm::{BreakKind, Command, DismissReason, FsmEngine, Phase, UiSnapshot};
pub use signals::{DisplayFingerprint, SignalSnapshot, SuppressionReason, SuppressionTracker};
