import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Config, DisplayInfo, SettingsPayload, UiSnapshot, UnlockMode } from "./types";

const form = document.getElementById("settings-form") as HTMLFormElement;
const statusLine = document.getElementById("status-line") as HTMLParagraphElement;
const configPathEl = document.getElementById("config-path") as HTMLSpanElement;
const displaysListEl = document.getElementById("displays-list") as HTMLDivElement;
const saveMsgEl = document.getElementById("save-msg") as HTMLSpanElement;
const testBreakBtn = document.getElementById("test-break-btn") as HTMLButtonElement;

const num = (id: string) => document.getElementById(id) as HTMLInputElement;
const chk = (id: string) => document.getElementById(id) as HTMLInputElement;
const sel = (id: string) => document.getElementById(id) as HTMLSelectElement;
const txt = (id: string) => document.getElementById(id) as HTMLTextAreaElement;

let currentConfig: Config | null = null;
let currentDisplays: DisplayInfo[] = [];

function formatStatus(snap: UiSnapshot): string {
  switch (snap.phase) {
    case "focusing": {
      const mins = Math.max(1, Math.ceil(snap.next_break_in_sec / 60));
      const label = snap.break_kind === "long" ? "长休" : "远眺";
      return `专注计时中 · 约 ${mins} 分钟后${label}`;
    }
    case "pre_break_cue":
      return `即将进入护眼休息（${snap.pre_cue_remaining_sec}s）`;
    case "break_locked":
    case "break_skippable":
      return `护眼休息中 · 剩余 ${snap.break_remaining_sec}s`;
    case "suppressed":
      return "防打扰静默保护已生效";
    case "post_suppression_grace":
      return `会后软着陆缓冲 · 剩余 ${snap.grace_remaining_sec}s`;
  }
}

function populateForm(cfg: Config) {
  currentConfig = cfg;
  num("micro_interval_min").value = String(Math.round(cfg.schedule.micro_interval_sec / 60));
  num("micro_duration_sec").value = String(cfg.schedule.micro_duration_sec);
  num("long_every_n_micros").value = String(cfg.schedule.long_every_n_micros);
  num("long_duration_min").value = String(Math.round(cfg.schedule.long_duration_sec / 60));
  num("natural_idle_reset_sec").value = String(cfg.schedule.natural_idle_reset_sec);

  num("pre_cue_sec").value = String(cfg.anti_habit.pre_cue_sec);
  num("max_defer_count").value = String(cfg.anti_habit.max_defer_count);
  num("locked_calm_micro_sec").value = String(cfg.anti_habit.locked_calm_micro_sec);
  num("locked_calm_long_sec").value = String(cfg.anti_habit.locked_calm_long_sec);
  num("typing_burst_max_wait_sec").value = String(cfg.anti_habit.typing_burst_max_wait_sec);
  sel("unlock_mode").value = cfg.anti_habit.unlock_mode;

  chk("suppress_on_mic_or_camera").checked = cfg.suppression.suppress_on_mic_or_camera;
  chk("suppress_on_mirror_or_airplay").checked = cfg.suppression.suppress_on_mirror_or_airplay;
  chk("suppress_on_unfamiliar_display").checked = cfg.suppression.suppress_on_unfamiliar_display;
  num("mic_debounce_sec").value = String(cfg.suppression.mic_debounce_sec);
  num("post_meeting_grace_sec").value = String(cfg.suppression.post_meeting_grace_sec);
  txt("presentation_apps").value = cfg.suppression.presentation_apps.join("\n");

  renderDisplays();
}

function renderDisplays() {
  if (!currentConfig) return;
  const trustedSet = new Set(currentConfig.suppression.trusted_displays);
  const externals = currentDisplays.filter((d) => !d.fingerprint.is_builtin);

  const items: Array<{ id: string; name: string; connected: boolean }> = [];
  for (const d of externals) {
    items.push({ id: d.fingerprint.id, name: d.fingerprint.name, connected: true });
  }
  for (const id of currentConfig.suppression.trusted_displays) {
    if (!items.some((i) => i.id === id)) {
      items.push({ id, name: "已保存的工位显示器（未连接）", connected: false });
    }
  }

  displaysListEl.innerHTML = "";
  if (items.length === 0) {
    displaysListEl.innerHTML = `<p class="empty-hint">未检测到外接显示器。接入常用工位显示器后可一键设为信任。</p>`;
    return;
  }

  for (const item of items) {
    const isTrusted = trustedSet.has(item.id);
    const row = document.createElement("div");
    row.className = "display-row";

    const meta = document.createElement("div");
    meta.className = "display-meta";
    meta.innerHTML = `<span class="display-name">${item.name}</span><span class="display-id">${item.id}</span>`;

    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = isTrusted ? "pill-btn trusted" : "pill-btn";
    btn.textContent = isTrusted ? "取消信任" : "信任为工位屏";
    btn.addEventListener("click", async () => {
      const cmd = isTrusted ? "untrust_display" : "trust_display";
      const updated = await invoke<Config>(cmd, { fingerprint: item.id });
      populateForm(updated);
      flashSaved(isTrusted ? "已移除信任" : "已加入工位屏白名单");
    });

    row.append(meta, btn);
    displaysListEl.append(row);
  }
}

function flashSaved(msg: string) {
  saveMsgEl.textContent = msg;
  window.setTimeout(() => {
    if (saveMsgEl.textContent === msg) {
      saveMsgEl.textContent = "";
    }
  }, 2400);
}

form.addEventListener("submit", async (e) => {
  e.preventDefault();
  if (!currentConfig) return;

  const apps = txt("presentation_apps")
    .value.split("\n")
    .map((s) => s.trim())
    .filter(Boolean);

  const next: Config = {
    schedule: {
      micro_interval_sec: Math.max(1, Number(num("micro_interval_min").value)) * 60,
      micro_duration_sec: Number(num("micro_duration_sec").value),
      long_every_n_micros: Number(num("long_every_n_micros").value),
      long_duration_sec: Math.max(1, Number(num("long_duration_min").value)) * 60,
      natural_idle_reset_sec: Number(num("natural_idle_reset_sec").value),
    },
    anti_habit: {
      pre_cue_sec: Number(num("pre_cue_sec").value),
      max_defer_count: Number(num("max_defer_count").value),
      typing_burst_max_wait_sec: Number(num("typing_burst_max_wait_sec").value),
      locked_calm_micro_sec: Number(num("locked_calm_micro_sec").value),
      locked_calm_long_sec: Number(num("locked_calm_long_sec").value),
      unlock_mode: sel("unlock_mode").value as UnlockMode,
    },
    suppression: {
      suppress_on_mic_or_camera: chk("suppress_on_mic_or_camera").checked,
      mic_debounce_sec: Number(num("mic_debounce_sec").value),
      suppress_on_mirror_or_airplay: chk("suppress_on_mirror_or_airplay").checked,
      suppress_on_unfamiliar_display: chk("suppress_on_unfamiliar_display").checked,
      post_meeting_grace_sec: Number(num("post_meeting_grace_sec").value),
      trusted_displays: currentConfig.suppression.trusted_displays,
      presentation_apps: apps,
    },
  };

  try {
    const saved = await invoke<Config>("save_config", { config: next });
    populateForm(saved);
    flashSaved("已保存并热生效");
  } catch (err) {
    flashSaved(`保存失败: ${String(err)}`);
  }
});

testBreakBtn.addEventListener("click", () => {
  void invoke("trigger_break_now", { kind: "micro" });
});

void listen<UiSnapshot>("lull://snapshot", (ev) => {
  statusLine.textContent = formatStatus(ev.payload);
});

void invoke<SettingsPayload>("get_settings_payload").then((payload) => {
  currentDisplays = payload.displays;
  configPathEl.textContent = payload.config_path;
  statusLine.textContent = formatStatus(payload.snapshot);
  populateForm(payload.config);
});
