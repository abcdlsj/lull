import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Config, DisplayInfo, Language, SettingsPayload, UiSnapshot, UnlockMode } from "./types";

const I18N: Record<Language, Record<string, string>> = {
  zh: {
    tab_rhythm: "节律与摩擦",
    tab_shield: "防打扰与显示器",
    preview_break: "预览微休",
    group_general: "通用",
    lang_title: "界面语言",
    lang_desc: "同步应用于菜单栏、休息遮罩与偏好设置",
    group_schedule: "护眼节律",
    micro_interval_title: "微休间隔",
    micro_interval_desc: "连续有效用眼达到该时长后提示远眺",
    micro_duration_title: "微休时长",
    micro_duration_desc: "单次远眺放松的持续时间",
    long_every_title: "长休节律",
    long_every_desc: "每完成若干轮微休后升级为一次长休",
    long_duration_title: "长休时长",
    long_duration_desc: "起身离开屏幕的完整休息时间",
    idle_reset_title: "自然离屏抵扣",
    idle_reset_desc: "无键鼠操作满该时长自动归零本轮微休",
    group_friction: "反肌肉记忆摩擦",
    unlock_mode_title: "解锁确认方式",
    unlock_mode_desc: "冷静期结束后打破条件反射的有意识操作",
    mode_random: "随机字母",
    mode_hold: "长按 Esc",
    calm_lock_title: "绝对冷静锁定期",
    calm_lock_desc: "遮罩初期隐藏退出入口并屏蔽单键关闭",
    prefix_micro: "微",
    prefix_long: "长",
    pre_cue_title: "前置预告胶囊",
    pre_cue_desc: "休息前在顶部无焦点浮现预告提示",
    max_defer_title: "收尾顺延上限",
    max_defer_desc: "单轮允许 ⌘. 顺延 +2m 的最大次数",
    typing_wait_title: "打字脉冲等待上限",
    typing_wait_desc: "高频打字时自动等待输入停顿的最长时间",
    group_shield: "会议与投屏自动静默",
    mic_cam_title: "麦克风与摄像头监听",
    mic_cam_desc: "音视频通话占用硬件采集设备时自动静默",
    mic_debounce_title: "短语音防抖窗口",
    mic_debounce_desc: "过滤短于该时长的瞬态语音输入与听写",
    mirror_title: "镜像与无线投屏保护",
    mirror_desc: "开启屏幕镜像或 AirPlay 时即时熔断遮罩",
    unfamiliar_title: "陌生外接屏保护",
    unfamiliar_desc: "接入未信任的会议室大屏或投影仪时自动静默",
    grace_title: "会后软着陆缓冲",
    grace_desc: "结束会议或拔线后预留保存纪要的缓冲时间",
    group_displays: "受信任工位显示器",
    group_presentation: "全屏演示静默应用",
    presentation_desc: "每行一个 Bundle ID，仅在独占放映态静默（普通全屏 IDE 与浏览器不受影响）",
    unit_min: "分钟",
    unit_sec: "秒",
    unit_cycles: "轮",
    unit_times: "次",
    display_empty: "当前未连接外接显示器。接入常用工位显示器后可在此一键设为信任。",
    display_saved_offline: "已保存的工位显示器（未连接）",
    display_trust: "设为工位屏",
    display_untrust: "移除信任",
    badge_synced: "已同步至 config.toml",
    badge_trusted: "已加入白名单",
    badge_untrusted: "已移除信任",
    badge_failed: "保存失败",
  },
  en: {
    tab_rhythm: "Rhythm & Friction",
    tab_shield: "Shield & Displays",
    preview_break: "Preview Break",
    group_general: "General",
    lang_title: "Language",
    lang_desc: "Applied across the menu bar, break veil, and preferences",
    group_schedule: "Rest Rhythm",
    micro_interval_title: "Micro-Break Interval",
    micro_interval_desc: "Active viewing duration before prompting a distant gaze",
    micro_duration_title: "Micro-Break Duration",
    micro_duration_desc: "Length of each brief visual rest",
    long_every_title: "Long-Break Cadence",
    long_every_desc: "Promote every Nth micro-break to a full long break",
    long_duration_title: "Long-Break Duration",
    long_duration_desc: "Time to step away from the desk and rest your eyes",
    idle_reset_title: "Natural Idle Credit",
    idle_reset_desc: "Inactivity duration that automatically resets the micro-break timer",
    group_friction: "Anti-Habit Friction",
    unlock_mode_title: "Conscious Unlock",
    unlock_mode_desc: "Deliberate action required to skip after the calm lock expires",
    mode_random: "Random Keys",
    mode_hold: "Hold Esc",
    calm_lock_title: "Initial Calm Lock",
    calm_lock_desc: "Hides exit controls and ignores single-key presses at break start",
    prefix_micro: "M",
    prefix_long: "L",
    pre_cue_title: "Pre-Break Capsule",
    pre_cue_desc: "Non-activating top cue shown before the break begins",
    max_defer_title: "Wrap-Up Defers",
    max_defer_desc: "Max +2m defers via ⌘. allowed per focus cycle",
    typing_wait_title: "Typing Burst Grace",
    typing_wait_desc: "Max wait for a natural typing pause before entering a break",
    group_shield: "Meeting & Projection Shield",
    mic_cam_title: "Mic & Camera Monitor",
    mic_cam_desc: "Automatically silence breaks while a call or capture device is active",
    mic_debounce_title: "Short Voice Debounce",
    mic_debounce_desc: "Ignore transient dictation or voice clips shorter than this window",
    mirror_title: "Mirror & AirPlay Shield",
    mirror_desc: "Dismiss immediately when screen mirroring or AirPlay starts",
    unfamiliar_title: "Unfamiliar Display Shield",
    unfamiliar_desc: "Auto-silence when plugged into an untrusted projector or TV",
    grace_title: "Post-Meeting Soft Landing",
    grace_desc: "Grace buffer after a meeting or cast ends to wrap up notes",
    group_displays: "Trusted Desk Displays",
    group_presentation: "Fullscreen Presentation Apps",
    presentation_desc: "One Bundle ID per line; normal fullscreen IDEs and browsers remain protected",
    unit_min: "min",
    unit_sec: "sec",
    unit_cycles: "cycles",
    unit_times: "max",
    display_empty: "No external display connected. Plug in your desk monitor to trust it here.",
    display_saved_offline: "Saved Desk Display (Disconnected)",
    display_trust: "Trust Display",
    display_untrust: "Remove Trust",
    badge_synced: "Synced to config.toml",
    badge_trusted: "Added to trusted displays",
    badge_untrusted: "Removed from trusted displays",
    badge_failed: "Save failed",
  },
};

const statusLine = document.getElementById("status-line") as HTMLSpanElement;
const configPathEl = document.getElementById("config-path") as HTMLSpanElement;
const displaysListEl = document.getElementById("displays-list") as HTMLDivElement;
const saveMsgEl = document.getElementById("save-msg") as HTMLSpanElement;
const testBreakBtn = document.getElementById("test-break-btn") as HTMLButtonElement;
const tabButtons = Array.from(document.querySelectorAll<HTMLButtonElement>(".tab"));
const segButtons = Array.from(document.querySelectorAll<HTMLButtonElement>(".seg-btn"));
const langButtons = Array.from(document.querySelectorAll<HTMLButtonElement>(".lang-btn"));

const num = (id: string) => document.getElementById(id) as HTMLInputElement;
const chk = (id: string) => document.getElementById(id) as HTMLInputElement;
const txt = (id: string) => document.getElementById(id) as HTMLTextAreaElement;

let currentConfig: Config | null = null;
let currentDisplays: DisplayInfo[] = [];
let latestSnapshot: UiSnapshot | null = null;
let selectedLanguage: Language = "zh";
let selectedUnlockMode: UnlockMode = "random_keys";
let saveTimer: number | null = null;
let badgeTimer: number | null = null;

function t(key: string): string {
  return I18N[selectedLanguage][key] ?? key;
}

function applyLanguage(lang: Language) {
  selectedLanguage = lang;
  document.documentElement.lang = lang === "en" ? "en" : "zh-CN";
  for (const btn of langButtons) {
    btn.classList.toggle("active", btn.dataset.lang === lang);
  }
  for (const el of Array.from(document.querySelectorAll<HTMLElement>("[data-i18n]"))) {
    const key = el.dataset.i18n;
    if (key) {
      el.textContent = t(key);
    }
  }
  if (latestSnapshot) {
    statusLine.textContent = formatStatus({ ...latestSnapshot, language: lang });
  }
  renderDisplays();
}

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

// Language switcher
for (const btn of langButtons) {
  btn.addEventListener("click", () => {
    const lang = btn.dataset.lang as Language;
    if (lang === selectedLanguage) return;
    applyLanguage(lang);
    scheduleAutoSave(0);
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
  const en = snap.language === "en";
  switch (snap.phase) {
    case "focusing": {
      const mins = Math.max(1, Math.ceil(snap.next_break_in_sec / 60));
      if (en) {
        const label = snap.break_kind === "long" ? "long break" : "rest";
        return `Focusing · next ${label} in ~${mins} min`;
      }
      const label = snap.break_kind === "long" ? "长休" : "远眺";
      return `专注计时中 · 约 ${mins} 分钟后${label}`;
    }
    case "pre_break_cue":
      return en
        ? `Break starting in ${snap.pre_cue_remaining_sec}s`
        : `即将进入护眼休息（${snap.pre_cue_remaining_sec}s）`;
    case "break_locked":
    case "break_skippable":
      return en
        ? `Resting eyes · ${snap.break_remaining_sec}s left`
        : `护眼休息中 · 剩余 ${snap.break_remaining_sec}s`;
    case "suppressed":
      return en ? "Shield active · breaks silently paused" : "防打扰静默保护已生效";
    case "post_suppression_grace":
      return en
        ? `Soft landing · resuming in ${snap.grace_remaining_sec}s`
        : `会后软着陆缓冲 · 剩余 ${snap.grace_remaining_sec}s`;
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

  applyLanguage(cfg.language);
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
      items.push({ id, name: t("display_saved_offline") });
    }
  }

  displaysListEl.innerHTML = "";
  if (items.length === 0) {
    displaysListEl.innerHTML = `<div class="empty-row">${t("display_empty")}</div>`;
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
    btn.textContent = isTrusted ? t("display_untrust") : t("display_trust");
    btn.addEventListener("click", async () => {
      const cmd = isTrusted ? "untrust_display" : "trust_display";
      const updated = await invoke<Config>(cmd, { fingerprint: item.id });
      populateForm(updated);
      flashBadge(isTrusted ? t("badge_untrusted") : t("badge_trusted"));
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
    language: selectedLanguage,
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
    flashBadge(t("badge_synced"));
  } catch (err) {
    flashBadge(`${t("badge_failed")}: ${String(err)}`);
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
  latestSnapshot = ev.payload;
  statusLine.textContent = formatStatus(ev.payload);
});

void invoke<SettingsPayload>("get_settings_payload").then((payload) => {
  currentDisplays = payload.displays;
  latestSnapshot = payload.snapshot;
  configPathEl.textContent = payload.config_path;
  populateForm(payload.config);
});
