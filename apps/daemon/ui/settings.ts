import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Config, DisplayInfo, SettingsPayload, UiSnapshot, UnlockMode } from "./types";

const statusLine = document.getElementById("status-line") as HTMLSpanElement;
const configPathEl = document.getElementById("config-path") as HTMLSpanElement;
const displaysListEl = document.getElementById("displays-list") as HTMLDivElement;
const saveMsgEl = document.getElementById("save-msg") as HTMLSpanElement;
const testBreakBtn = document.getElementById("test-break-btn") as HTMLButtonElement;
const tabButtons = Array.from(document.querySelectorAll<HTMLButtonElement>(".tab"));
const segButtons = Array.from(document.querySelectorAll<HTMLButtonElement>(".seg-btn"));

const num = (id: string) => document.getElementById(id) as HTMLInputElement;
const chk = (id: string) => document.getElementById(id) as HTMLInputElement;
const txt = (id: string) => document.getElementById(id) as HTMLTextAreaElement;

let currentConfig: Config | null = null;
let currentDisplays: DisplayInfo[] = [];
let selectedUnlockMode: UnlockMode = "random_keys";
let saveTimer: number | null = null;
let badgeTimer: number | null = null;

// Tab navigation
for (const btn of tabButtons) {
  btn.addEventListener("click", () => {
    const target = btn.dataset.tab;
    for (const other of tabButtons) {
      const isTarget = other === btn;
      other.classList.toggle("active", isTarget);
      other.setAttribute("aria-selected", String(isTarget));
    }
    document.getElementById("panel-rhythm")?.classList.toggle("active", target === "rhythm");
    document.getElementById("panel-shield")?.classList.toggle("active", target === "shield");
  });
}

// Unlock mode segmented control
function syncSegmented(mode: UnlockMode) {
  selectedUnlockMode = mode;
  for (const btn of segButtons) {
    btn.classList.toggle("active", btn.dataset.unlock === mode);
  }
}

for (const btn of segButtons) {
  btn.addEventListener("click", () => {
    const mode = btn.dataset.unlock as UnlockMode;
    syncSegmented(mode);
    scheduleAutoSave(0);
  });
}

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
  syncSegmented(cfg.anti_habit.unlock_mode);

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

  const items: Array<{ id: string; name: string }> = [];
  for (const d of externals) {
    items.push({ id: d.fingerprint.id, name: d.fingerprint.name });
  }
  for (const id of currentConfig.suppression.trusted_displays) {
    if (!items.some((i) => i.id === id)) {
      items.push({ id, name: "已保存的工位显示器（未连接）" });
    }
  }

  displaysListEl.innerHTML = "";
  if (items.length === 0) {
    displaysListEl.innerHTML = `<div class="empty-row">当前未连接外接显示器。接入常用工位显示器后可在此一键设为信任。</div>`;
    return;
  }

  for (const item of items) {
    const isTrusted = trustedSet.has(item.id);
    const row = document.createElement("div");
    row.className = "row";

    const copy = document.createElement("div");
    copy.className = "row-copy";
    copy.innerHTML = `<div class="row-title">${item.name}</div><div class="display-id">${item.id}</div>`;

    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = isTrusted ? "trust-btn trusted" : "trust-btn";
    btn.textContent = isTrusted ? "移除信任" : "设为工位屏";
    btn.addEventListener("click", async () => {
      const cmd = isTrusted ? "untrust_display" : "trust_display";
      const updated = await invoke<Config>(cmd, { fingerprint: item.id });
      populateForm(updated);
      flashBadge(isTrusted ? "已移除信任" : "已加入白名单");
    });

    row.append(copy, btn);
    displaysListEl.append(row);
  }
}

function flashBadge(msg: string) {
  saveMsgEl.textContent = msg;
  saveMsgEl.classList.add("show");
  if (badgeTimer !== null) {
    window.clearTimeout(badgeTimer);
  }
  badgeTimer = window.setTimeout(() => {
    saveMsgEl.classList.remove("show");
  }, 2000);
}

function readNum(id: string, fallback: number): number {
  const v = Number(num(id).value);
  return Number.isFinite(v) ? v : fallback;
}

async function persistNow() {
  if (!currentConfig) return;
  const apps = txt("presentation_apps")
    .value.split("\n")
    .map((s) => s.trim())
    .filter(Boolean);

  const next: Config = {
    schedule: {
      micro_interval_sec: Math.max(1, readNum("micro_interval_min", 20)) * 60,
      micro_duration_sec: readNum("micro_duration_sec", 20),
      long_every_n_micros: readNum("long_every_n_micros", 4),
      long_duration_sec: Math.max(1, readNum("long_duration_min", 3)) * 60,
      natural_idle_reset_sec: readNum("natural_idle_reset_sec", 30),
    },
    anti_habit: {
      pre_cue_sec: readNum("pre_cue_sec", 15),
      max_defer_count: readNum("max_defer_count", 1),
      typing_burst_max_wait_sec: readNum("typing_burst_max_wait_sec", 30),
      locked_calm_micro_sec: readNum("locked_calm_micro_sec", 5),
      locked_calm_long_sec: readNum("locked_calm_long_sec", 8),
      unlock_mode: selectedUnlockMode,
    },
    suppression: {
      suppress_on_mic_or_camera: chk("suppress_on_mic_or_camera").checked,
      mic_debounce_sec: readNum("mic_debounce_sec", 4),
      suppress_on_mirror_or_airplay: chk("suppress_on_mirror_or_airplay").checked,
      suppress_on_unfamiliar_display: chk("suppress_on_unfamiliar_display").checked,
      post_meeting_grace_sec: readNum("post_meeting_grace_sec", 150),
      trusted_displays: currentConfig.suppression.trusted_displays,
      presentation_apps: apps,
    },
  };

  try {
    const saved = await invoke<Config>("save_config", { config: next });
    currentConfig = saved;
    flashBadge("已同步至 config.toml");
  } catch (err) {
    flashBadge(`保存失败: ${String(err)}`);
  }
}

function scheduleAutoSave(delayMs = 360) {
  if (saveTimer !== null) {
    window.clearTimeout(saveTimer);
  }
  if (delayMs === 0) {
    void persistNow();
    return;
  }
  saveTimer = window.setTimeout(() => {
    void persistNow();
  }, delayMs);
}

// Wire clean auto-save across all inputs
for (const el of Array.from(document.querySelectorAll<HTMLInputElement>("input[type='number']"))) {
  el.addEventListener("change", () => scheduleAutoSave(0));
  el.addEventListener("input", () => scheduleAutoSave(480));
}

for (const el of Array.from(document.querySelectorAll<HTMLInputElement>("input[type='checkbox']"))) {
  el.addEventListener("change", () => scheduleAutoSave(0));
}

txt("presentation_apps").addEventListener("input", () => scheduleAutoSave(520));
txt("presentation_apps").addEventListener("blur", () => scheduleAutoSave(0));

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
