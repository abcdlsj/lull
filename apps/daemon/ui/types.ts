export type Language = "zh" | "en";

export type Appearance = "system" | "light" | "dark";

export type BreakKind = "micro" | "long";

export type Phase =
  | "focusing"
  | "pre_break_cue"
  | "break_locked"
  | "break_skippable"
  | "suppressed"
  | "post_suppression_grace";

export type UnlockMode = "random_keys" | "hold_esc";

export type UnlockChallenge =
  | {
      mode: "random_keys";
      sequence: string[];
      matched: number;
    }
  | {
      mode: "hold_esc";
      required_ms: number;
    };

export interface SuppressionReason {
  kind: string;
  detail?: string;
}

export interface UiSnapshot {
  /** Daemon order of this snapshot; a lower value than the one shown is stale. */
  seq: number;
  language: Language;
  appearance: Appearance;
  phase: Phase;
  break_kind: BreakKind;
  break_seq: number;
  next_break_in_sec: number;
  pre_cue_remaining_sec: number;
  waiting_for_typing_pause: boolean;
  can_defer: boolean;
  defers_used: number;
  max_defers: number;
  break_total_sec: number;
  break_elapsed_sec: number;
  break_remaining_sec: number;
  locked_remaining_sec: number;
  unlock_challenge: UnlockChallenge | null;
  suppression_reasons: SuppressionReason[];
  grace_remaining_sec: number;
  grace_trigger_reason: SuppressionReason | null;
  consecutive_skips: number;
  completed_micros_since_long: number;
  long_every_n_micros: number;
  manual_pause_remaining_sec: number | null;
}

export interface DisplayFingerprint {
  id: string;
  name: string;
  is_builtin: boolean;
  is_virtual_or_airplay: boolean;
}

export interface DisplayInfo {
  display_id: number;
  fingerprint: DisplayFingerprint;
  x: number;
  y: number;
  width: number;
  height: number;
  is_primary: boolean;
}

export interface Config {
  language: Language;
  appearance: Appearance;
  launch_at_login: boolean;
  schedule: {
    micro_interval_sec: number;
    micro_duration_sec: number;
    long_every_n_micros: number;
    long_duration_sec: number;
    natural_idle_reset_sec: number;
  };
  anti_habit: {
    pre_cue_sec: number;
    max_defer_count: number;
    typing_burst_max_wait_sec: number;
    locked_calm_micro_sec: number;
    locked_calm_long_sec: number;
    unlock_mode: UnlockMode;
  };
  suppression: {
    suppress_on_mic_or_camera: boolean;
    mic_debounce_sec: number;
    suppress_on_meeting_or_sharing: boolean;
    suppress_on_mirror_or_airplay: boolean;
    suppress_on_unfamiliar_display: boolean;
    post_meeting_grace_sec: number;
    trusted_displays: string[];
    presentation_apps: string[];
  };
}

export interface ResolvedAppInfo {
  bundle_id: string;
  name: string;
  icon_data_url: string | null;
  installed: boolean;
}

export interface BuiltinShieldApp {
  name_zh: string;
  name_en: string;
  category: "meeting" | "casting" | "im_web" | "record_remote" | string;
  keywords: string;
}

export interface SettingsPayload {
  config: Config;
  config_path: string;
  displays: DisplayInfo[];
  presentation_app_infos: ResolvedAppInfo[];
  builtin_shield_apps: BuiltinShieldApp[];
  snapshot: UiSnapshot;
}

export type UpdatePhase =
  | "idle"
  | "checking"
  | "available"
  | "downloading"
  | "verifying"
  | "ready_to_restart"
  | "flushing"
  | "installing"
  | "error";

export interface UpdateStatus {
  current: string;
  latest?: string;
  available: boolean;
  state: UpdatePhase;
  progress: number;
  can_apply: boolean;
  release_url?: string;
  notes?: string;
  error?: string;
}

export interface UpdateHandoffPayload {
  schema_version: number;
  from_version: string;
  to_version: string;
  created_at_ms: number;
  ttl_ms: number;
  app_state: Record<string, unknown>;
}
