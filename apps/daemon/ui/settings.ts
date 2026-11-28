import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  Appearance,
  Config,
  DisplayInfo,
  Language,
  SettingsPayload,
  UiSnapshot,
  UnlockMode,
  UpdateHandoffPayload,
  UpdateStatus,
} from "./types";

const I18N: Record<Language, Record<string, string>> = {
  zh: {
    tab_rhythm: "节律",
    tab_shield: "防打扰",
    preview_break: "预览微休",
    group_schedule: "护眼节律",
    micro_interval_title: "微休间隔",
    micro_duration_title: "远眺时长",
    long_every_title: "长休节律",
    long_duration_title: "长休时长",
    group_friction: "反习惯与留白",
    unlock_mode_title: "解锁方式",
    mode_random: "随机字母",
    mode_hold: "长按 Esc",
    calm_lock_title: "冷静锁定期",
    calm_lock_hint: "初期隐去退出入口",
    prefix_micro: "微",
    prefix_long: "长",
    idle_reset_title: "自然离屏抵扣",
    idle_reset_hint: "无操作达标自动归零",
    pre_cue_title: "前置预告",
    defer_and_typing_title: "顺延与打字缓冲",
    defer_and_typing_hint: "⌘. +2m 次数 / 高频输入上限",
    appearance_title: "外观主题",
    theme_system: "跟随系统",
    theme_light: "浅色",
    theme_dark: "深色",
    lang_title: "界面语言",
    group_shield: "自动静默",
    mic_cam_title: "麦克风与摄像头",
    mic_cam_hint: "音视频通话中自动静默",
    mirror_title: "镜像与无线投屏",
    unfamiliar_title: "陌生外接屏",
    unfamiliar_hint: "未信任大屏或投影即时静默",
    debounce_grace_title: "防抖与会后缓冲",
    debounce_grace_hint: "短语音过滤 / 会后软着陆",
    group_displays: "受信任工位屏",
    group_presentation: "全屏演示静默应用",
    presentation_hint: "每行一个 Bundle ID · 不含 IDE 与浏览器",
    unit_min_short: "min",
    unit_sec_short: "sec",
    unit_sec: "秒",
    unit_cycles: "轮",
    unit_times: "次",
    display_empty: "未连接外接显示器 · 接入常用工位屏后可在此信任",
    display_saved_offline: "已保存的工位显示器（未连接）",
    display_trust: "设为工位屏",
    display_untrust: "移除信任",
    badge_synced: "已同步",
    badge_trusted: "已信任",
    badge_untrusted: "已移除",
    badge_failed: "保存失败",
    check_updates: "检查更新",
    checking_updates: "检查中…",
    badge_up_to_date: "已是最新版本",
    badge_update_failed: "检查更新失败",
    badge_updated_to: "已更新至",
    badge_break_wait: "休息结束后可重启更新",
  },
  en: {
    tab_rhythm: "Rhythm",
    tab_shield: "Shield",
    preview_break: "Preview",
    group_schedule: "Rest Cadence",
    micro_interval_title: "Interval",
    micro_duration_title: "Gaze",
    long_every_title: "Every",
    long_duration_title: "Long Break",
    group_friction: "Friction & Pace",
    unlock_mode_title: "Unlock Mode",
    mode_random: "Random Keys",
    mode_hold: "Hold Esc",
    calm_lock_title: "Calm Lock",
    calm_lock_hint: "No exit controls at start",
    prefix_micro: "M",
    prefix_long: "L",
    idle_reset_title: "Natural Idle Credit",
    idle_reset_hint: "Resets timer when away",
    pre_cue_title: "Pre-Break Cue",
    defer_and_typing_title: "Defer & Typing Grace",
    defer_and_typing_hint: "⌘. +2m limit / burst wait",
    appearance_title: "Appearance",
    theme_system: "System",
    theme_light: "Light",
    theme_dark: "Dark",
    lang_title: "Language",
    group_shield: "Automatic Silence",
    mic_cam_title: "Mic & Camera",
    mic_cam_hint: "Silence during calls",
    mirror_title: "Mirror & AirPlay",
    unfamiliar_title: "Unfamiliar Displays",
    unfamiliar_hint: "Protect projectors & TVs",
    debounce_grace_title: "Debounce & Soft Landing",
    debounce_grace_hint: "Short voice / post-meeting",
    group_displays: "Trusted Desk Displays",
    group_presentation: "Presentation Apps",
    presentation_hint: "One Bundle ID per line · IDEs & browsers unaffected",
    unit_min_short: "min",
    unit_sec_short: "sec",
    unit_sec: "s",
    unit_cycles: "×",
    unit_times: "×",
    display_empty: "No external display connected · plug in a desk monitor to trust it",
    display_saved_offline: "Saved Desk Display (Offline)",
    display_trust: "Trust",
    display_untrust: "Remove",
    badge_synced: "Synced",
    badge_trusted: "Trusted",
    badge_untrusted: "Removed",
    badge_failed: "Save failed",
    check_updates: "Check for updates",
    checking_updates: "Checking…",
    badge_up_to_date: "Up to date",
    badge_update_failed: "Update check failed",
    badge_updated_to: "Updated to",
    badge_break_wait: "Finish break before restarting",
  },
};

const statusLine = document.getElementById("status-line") as HTMLSpanElement;
const configPathEl = document.getElementById("config-path") as HTMLSpanElement;
const displaysListEl = document.getElementById("displays-list") as HTMLDivElement;
const saveMsgEl = document.getElementById("save-msg") as HTMLSpanElement;
const testBreakBtn = document.getElementById("test-break-btn") as HTMLButtonElement;
const updatePillEl = document.getElementById("update-pill") as HTMLButtonElement;
const checkUpdateBtn = document.getElementById("check-update-btn") as HTMLButtonElement;
const versionTagEl = document.getElementById("version-tag") as HTMLSpanElement;
const tabButtons = Array.from(document.querySelectorAll<HTMLButtonElement>(".tab"));
const segButtons = Array.from(document.querySelectorAll<HTMLButtonElement>(".seg-btn"));
const langButtons = Array.from(document.querySelectorAll<HTMLButtonElement>(".lang-btn"));
const themeButtons = Array.from(document.querySelectorAll<HTMLButtonElement>(".theme-btn"));
const darkQuery = window.matchMedia("(prefers-color-scheme: dark)");

const num = (id: string) => document.getElementById(id) as HTMLInputElement;
const chk = (id: string) => document.getElementById(id) as HTMLInputElement;
const txt = (id: string) => document.getElementById(id) as HTMLTextAreaElement;

let currentConfig: Config | null = null;
let currentDisplays: DisplayInfo[] = [];
let latestSnapshot: UiSnapshot | null = null;
let selectedLanguage: Language = "zh";
let selectedAppearance: Appearance = "system";
let selectedUnlockMode: UnlockMode = "random_keys";
let saveTimer: number | null = null;
let badgeTimer: number | null = null;

function applyAppearance(appearance: Appearance) {
  selectedAppearance = appearance;
  const resolved =
    appearance === "system" ? (darkQuery.matches ? "dark" : "light") : appearance;
  document.documentElement.dataset.resolvedTheme = resolved;
  for (const btn of themeButtons) {
    btn.classList.toggle("active", btn.dataset.appearance === appearance);
  }
}

darkQuery.addEventListener("change", () => {
  if (selectedAppearance === "system") {
    applyAppearance("system");
  }
});

for (const btn of themeButtons) {
  btn.addEventListener("click", () => {
    const mode = btn.dataset.appearance as Appearance;
    if (mode === selectedAppearance) return;
    applyAppearance(mode);
    scheduleAutoSave(0);
  });
}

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
  renderUpdateControls();
}

let activeTab: "rhythm" | "shield" = "rhythm";

function selectTab(target: "rhythm" | "shield") {
  activeTab = target;
  for (const other of tabButtons) {
    const isTarget = other.dataset.tab === target;
    other.classList.toggle("active", isTarget);
    other.setAttribute("aria-selected", String(isTarget));
  }
  document.getElementById("panel-rhythm")?.classList.toggle("active", target === "rhythm");
  document.getElementById("panel-shield")?.classList.toggle("active", target === "shield");
}

for (const btn of tabButtons) {
  btn.addEventListener("click", () => {
    const target = btn.dataset.tab === "shield" ? "shield" : "rhythm";
    selectTab(target);
  });
}

for (const btn of langButtons) {
  btn.addEventListener("click", () => {
    const lang = btn.dataset.lang as Language;
    if (lang === selectedLanguage) return;
    applyLanguage(lang);
    scheduleAutoSave(0);
  });
}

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
      return `专注中 · 约 ${mins} 分钟后${label}`;
    }
    case "pre_break_cue":
      return en
        ? `Break starting in ${snap.pre_cue_remaining_sec}s`
        : `即将休息（${snap.pre_cue_remaining_sec}s）`;
    case "break_locked":
    case "break_skippable":
      return en
        ? `Resting eyes · ${snap.break_remaining_sec}s left`
        : `休息中 · 剩余 ${snap.break_remaining_sec}s`;
    case "suppressed":
      return en ? "Shield active · silently paused" : "静默保护已生效";
    case "post_suppression_grace":
      return en
        ? `Soft landing · ${snap.grace_remaining_sec}s`
        : `会后缓冲 · ${snap.grace_remaining_sec}s`;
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

  applyAppearance(cfg.appearance);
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
    copy.innerHTML = `<span class="row-title">${item.name}</span><span class="display-id">${item.id}</span>`;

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
  }, 1800);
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
    appearance: selectedAppearance,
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
    saveTimer = null;
  }
  if (delayMs === 0) {
    void persistNow();
    return;
  }
  saveTimer = window.setTimeout(() => {
    saveTimer = null;
    void persistNow();
  }, delayMs);
}

async function flushPendingSave() {
  if (saveTimer !== null) {
    window.clearTimeout(saveTimer);
    saveTimer = null;
    await persistNow();
  }
}

const SMART_AUTO_RESTART_WINDOW_MS = 8_000;
const RECENT_INPUT_GUARD_MS = 2_000;

let updateStatus: UpdateStatus = {
  current: "0.3.0",
  available: false,
  state: "idle",
  progress: 0,
  can_apply: false,
};
let updateClickedAt: number | null = null;
let lastInputAt = 0;
let updateCommitting = false;
let manualCheckPending = false;

window.addEventListener(
  "keydown",
  () => {
    lastInputAt = Date.now();
  },
  true,
);

function isRestartBlockedPhase(snap: UiSnapshot | null): boolean {
  if (!snap) return false;
  return (
    snap.phase === "pre_break_cue" ||
    snap.phase === "break_locked" ||
    snap.phase === "break_skippable"
  );
}

function renderUpdateControls() {
  versionTagEl.textContent = `Lull ${updateStatus.current}`;

  const effectiveState = updateCommitting ? "flushing" : updateStatus.state;
  const pillVisible =
    updateStatus.available ||
    effectiveState === "downloading" ||
    effectiveState === "verifying" ||
    effectiveState === "ready_to_restart" ||
    effectiveState === "flushing" ||
    effectiveState === "installing";

  checkUpdateBtn.hidden = pillVisible;
  checkUpdateBtn.disabled = effectiveState === "checking";
  checkUpdateBtn.textContent =
    effectiveState === "checking" ? t("checking_updates") : t("check_updates");

  updatePillEl.hidden = !pillVisible;
  if (!pillVisible) return;

  const busy =
    effectiveState === "downloading" ||
    effectiveState === "verifying" ||
    effectiveState === "flushing" ||
    effectiveState === "installing";
  const en = selectedLanguage === "en";
  const ver = updateStatus.latest ?? "";

  let label: string;
  let title: string;
  switch (effectiveState) {
    case "downloading": {
      const pct = Math.max(0, Math.min(99, updateStatus.progress || 0));
      label = `↓ ${pct}%`;
      title = en ? `Downloading v${ver} (${pct}%)` : `正在下载 v${ver} (${pct}%)`;
      break;
    }
    case "verifying":
      label = "↓ 99%";
      title = en ? `Verifying v${ver}…` : `正在校验 v${ver}…`;
      break;
    case "ready_to_restart":
      label = `↻ ${ver}`;
      title = en
        ? `v${ver} ready — click to restart cleanly`
        : `v${ver} 已就绪 · 点击平滑重启`;
      break;
    case "flushing":
    case "installing":
      label = "↻ …";
      title = en ? `Restarting into v${ver}…` : `正在重启至 v${ver}…`;
      break;
    case "error":
      label = `↑ ${ver} !`;
      title = updateStatus.error
        ? `${en ? "Update failed" : "更新失败"}: ${updateStatus.error}`
        : en
          ? "Update failed — click to retry"
          : "更新失败 · 点击重试";
      break;
    default:
      label = `↑ ${ver}`;
      title = updateStatus.can_apply
        ? en
          ? `Update to v${ver} — click to download & restart`
          : `发现新版本 v${ver} · 点击下载并重启`
        : en
          ? `v${ver} available — click to open GitHub release`
          : `发现新版本 v${ver} · 点击打开 GitHub 发布页`;
      break;
  }

  updatePillEl.textContent = label;
  updatePillEl.title = title;
  updatePillEl.setAttribute("aria-label", title);
  updatePillEl.disabled = busy;
  updatePillEl.className = [
    "update-pill",
    busy ? "update-pill--busy" : "",
    effectiveState === "ready_to_restart" ? "update-pill--ready" : "",
    effectiveState === "error" ? "update-pill--error" : "",
  ]
    .filter(Boolean)
    .join(" ");
}

async function commitUpdateRestart() {
  if (updateCommitting) return;
  if (isRestartBlockedPhase(latestSnapshot)) {
    flashBadge(t("badge_break_wait"));
    return;
  }
  updateCommitting = true;
  renderUpdateControls();
  try {
    await flushPendingSave();
    await invoke("updater_commit_restart", {
      appState: { activeTab },
    });
  } catch (err) {
    updateCommitting = false;
    renderUpdateControls();
    flashBadge(String(err));
  }
}

function handleUpdateStatus(next: UpdateStatus) {
  updateStatus = next;
  renderUpdateControls();

  if (manualCheckPending && next.state !== "checking") {
    manualCheckPending = false;
    if (next.error) {
      flashBadge(t("badge_update_failed"));
    } else if (!next.available && next.state === "idle") {
      flashBadge(t("badge_up_to_date"));
    }
  }

  if (next.state === "ready_to_restart" && !updateCommitting) {
    const withinWindow =
      updateClickedAt !== null && Date.now() - updateClickedAt <= SMART_AUTO_RESTART_WINDOW_MS;
    const recentlyTyped = Date.now() - lastInputAt < RECENT_INPUT_GUARD_MS;
    if (withinWindow && !recentlyTyped && !isRestartBlockedPhase(latestSnapshot)) {
      updateClickedAt = null;
      void commitUpdateRestart();
    }
  }
}

updatePillEl.addEventListener("click", () => {
  if (
    updateCommitting ||
    updateStatus.state === "downloading" ||
    updateStatus.state === "verifying" ||
    updateStatus.state === "installing"
  ) {
    return;
  }
  if (updateStatus.state === "ready_to_restart") {
    void commitUpdateRestart();
    return;
  }
  if (!updateStatus.available) return;
  if (!updateStatus.can_apply) {
    void invoke("updater_open_release_url").catch((err) => flashBadge(String(err)));
    return;
  }
  updateClickedAt = Date.now();
  void invoke<UpdateStatus>("updater_download_update")
    .then(handleUpdateStatus)
    .catch((err) => {
      updateClickedAt = null;
      flashBadge(String(err));
    });
});

checkUpdateBtn.addEventListener("click", () => {
  if (updateStatus.state === "checking") return;
  manualCheckPending = true;
  updateStatus = { ...updateStatus, state: "checking" };
  renderUpdateControls();
  void invoke<UpdateStatus>("updater_check_now")
    .then(handleUpdateStatus)
    .catch(() => {
      manualCheckPending = false;
      flashBadge(t("badge_update_failed"));
      renderUpdateControls();
    });
});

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

void listen<UpdateStatus>("updater-status", (ev) => {
  handleUpdateStatus(ev.payload);
});

void invoke<SettingsPayload>("get_settings_payload").then((payload) => {
  currentDisplays = payload.displays;
  latestSnapshot = payload.snapshot;
  configPathEl.textContent = payload.config_path;
  populateForm(payload.config);

  void invoke<UpdateStatus>("updater_get_status")
    .then(handleUpdateStatus)
    .catch(() => {});

  void invoke<UpdateHandoffPayload | null>("updater_take_handoff")
    .then((handoff) => {
      if (!handoff) return;
      const tab = handoff.app_state?.activeTab;
      if (tab === "shield" || tab === "rhythm") {
        selectTab(tab);
      }
      flashBadge(`${t("badge_updated_to")} v${handoff.to_version}`);
    })
    .catch(() => {});
});
