use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    Zh,
    En,
}

impl Default for Language {
    fn default() -> Self {
        Self::Zh
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Appearance {
    System,
    Light,
    Dark,
}

impl Default for Appearance {
    fn default() -> Self {
        Self::System
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnlockMode {
    RandomKeys,
    HoldEsc,
}

impl Default for UnlockMode {
    fn default() -> Self {
        Self::RandomKeys
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScheduleConfig {
    pub micro_interval_sec: u32,
    pub micro_duration_sec: u32,
    pub long_every_n_micros: u32,
    pub long_duration_sec: u32,
    pub natural_idle_reset_sec: u32,
}

impl Default for ScheduleConfig {
    fn default() -> Self {
        Self {
            micro_interval_sec: 1200,
            micro_duration_sec: 20,
            long_every_n_micros: 4,
            long_duration_sec: 180,
            natural_idle_reset_sec: 180,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AntiHabitConfig {
    pub pre_cue_sec: u32,
    pub max_defer_count: u32,
    pub typing_burst_max_wait_sec: u32,
    pub locked_calm_micro_sec: u32,
    pub locked_calm_long_sec: u32,
    pub unlock_mode: UnlockMode,
}

impl Default for AntiHabitConfig {
    fn default() -> Self {
        Self {
            pre_cue_sec: 15,
            max_defer_count: 1,
            typing_burst_max_wait_sec: 30,
            locked_calm_micro_sec: 5,
            locked_calm_long_sec: 8,
            unlock_mode: UnlockMode::RandomKeys,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SuppressionConfig {
    pub suppress_on_mic_or_camera: bool,
    pub mic_debounce_sec: u32,
    pub suppress_on_meeting_or_sharing: bool,
    pub suppress_on_mirror_or_airplay: bool,
    pub suppress_on_unfamiliar_display: bool,
    pub post_meeting_grace_sec: u32,
    pub trusted_displays: Vec<String>,
    pub presentation_apps: Vec<String>,
}

impl Default for SuppressionConfig {
    fn default() -> Self {
        Self {
            suppress_on_mic_or_camera: true,
            mic_debounce_sec: 4,
            suppress_on_meeting_or_sharing: true,
            suppress_on_mirror_or_airplay: true,
            suppress_on_unfamiliar_display: true,
            post_meeting_grace_sec: 150,
            trusted_displays: Vec::new(),
            presentation_apps: vec![
                "com.apple.iWork.Keynote".to_string(),
                "com.microsoft.Powerpoint".to_string(),
            ],
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub language: Language,
    pub appearance: Appearance,
    pub launch_at_login: bool,
    pub schedule: ScheduleConfig,
    pub anti_habit: AntiHabitConfig,
    pub suppression: SuppressionConfig,
}

impl Config {
    /// Clamps configuration parameters to safe operating invariants so a misconfigured
    /// TOML file can never create zero-second loops or permanently trap the screen.
    pub fn sanitized(mut self) -> Self {
        self.schedule.micro_interval_sec = self.schedule.micro_interval_sec.clamp(60, 7200);
        self.schedule.micro_duration_sec = self.schedule.micro_duration_sec.clamp(5, 120);
        self.schedule.long_every_n_micros = self.schedule.long_every_n_micros.clamp(1, 20);
        self.schedule.long_duration_sec = self.schedule.long_duration_sec.clamp(30, 900);
        self.schedule.natural_idle_reset_sec = self.schedule.natural_idle_reset_sec.clamp(10, 600);

        self.anti_habit.pre_cue_sec = self
            .anti_habit
            .pre_cue_sec
            .clamp(5, self.schedule.micro_interval_sec.saturating_sub(5).max(5));
        self.anti_habit.max_defer_count = self.anti_habit.max_defer_count.min(5);
        self.anti_habit.typing_burst_max_wait_sec =
            self.anti_habit.typing_burst_max_wait_sec.min(120);
        self.anti_habit.locked_calm_micro_sec = self
            .anti_habit
            .locked_calm_micro_sec
            .min(self.schedule.micro_duration_sec.saturating_sub(2));
        self.anti_habit.locked_calm_long_sec = self
            .anti_habit
            .locked_calm_long_sec
            .min(self.schedule.long_duration_sec.saturating_sub(5));

        self.suppression.mic_debounce_sec = self.suppression.mic_debounce_sec.clamp(1, 30);
        self.suppression.post_meeting_grace_sec =
            self.suppression.post_meeting_grace_sec.clamp(10, 600);

        self.suppression.trusted_displays.sort();
        self.suppression.trusted_displays.dedup();
        self
    }

    pub fn from_toml_str(src: &str) -> Result<Self> {
        let parsed: Self = toml::from_str(src).context("failed to parse config.toml")?;
        Ok(parsed.sanitized())
    }

    pub fn to_toml_string(&self) -> Result<String> {
        toml::to_string_pretty(self).context("failed to serialize config.toml")
    }

    pub fn load_or_create(path: &Path) -> Result<Self> {
        if path.exists() {
            let content = fs::read_to_string(path)
                .with_context(|| format!("failed to read {}", path.display()))?;
            Self::from_toml_str(&content)
        } else {
            let cfg = Self::default().sanitized();
            cfg.save_to(path)?;
            Ok(cfg)
        }
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        let body = self.to_toml_string()?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, body).with_context(|| format!("failed to write {}", tmp.display()))?;
        fs::rename(&tmp, path).with_context(|| format!("failed to replace {}", path.display()))?;
        Ok(())
    }

    /// Returns `~/.config/lull/config.toml` (XDG-style path per DESIGN.md Section 6.1).
    pub fn default_path() -> PathBuf {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".config")
            .join("lull")
            .join("config.toml")
    }

    pub fn is_display_trusted(&self, fingerprint: &str) -> bool {
        self.suppression
            .trusted_displays
            .iter()
            .any(|id| id == fingerprint)
    }

    pub fn trust_display(&mut self, fingerprint: String) -> bool {
        if self.is_display_trusted(&fingerprint) {
            return false;
        }
        self.suppression.trusted_displays.push(fingerprint);
        self.suppression.trusted_displays.sort();
        self.suppression.trusted_displays.dedup();
        true
    }
}

/// Lightweight persisted runtime counters (`~/.config/lull/runtime_state.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RuntimeState {
    pub consecutive_skips: u32,
    pub completed_micros_since_long: u32,
}

impl RuntimeState {
    pub fn default_path() -> PathBuf {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".config")
            .join("lull")
            .join("runtime_state.json")
    }

    pub fn load_or_default(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        let body = serde_json::to_string_pretty(self)?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, body)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }
}
