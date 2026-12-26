import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Language, UiSnapshot } from "./types";

interface CueCopy {
  prompt: string;
  whisper: string;
}

interface ThemeDef {
  id: "ink" | "mist" | "dusk" | "indigo" | "stone";
  zh: string;
  en: string;
}

const THEMES: ThemeDef[] = [
  { id: "ink", zh: "墨影", en: "Obsidian" },
  { id: "mist", zh: "远山", en: "Pine Mist" },
  { id: "dusk", zh: "暮岚", en: "Amber Dusk" },
  { id: "indigo", zh: "静夜", en: "Indigo" },
  { id: "stone", zh: "素石", en: "Warm Ash" },
];

const MICRO_CUES: Record<Language, CueCopy[]> = {
  zh: [
    {
      prompt: "视线移向六米外的远处，缓慢眨眼两次",
      whisper: "暂离屏幕 · 远眺片刻",
    },
    {
      prompt: "望向窗外或房间尽头，让双眼自然失焦",
      whisper: "放松睫状肌 · 视线越远越好",
    },
    {
      prompt: "放松眉心与双肩，轻轻深呼吸一次",
      whisper: "片刻停顿 · 换来更长久的清晰",
    },
    {
      prompt: "轻轻合眼片刻，让视觉归于安静",
      whisper: "吸气四秒 · 呼气四秒",
    },
    {
      prompt: "看一看远处柔和的轮廓，让眼球微微转动",
      whisper: "暂时抽离屏幕 · 留一段呼吸的空白",
    },
  ],
  en: [
    {
      prompt: "Look 20 feet away and blink slowly twice",
      whisper: "Step away · rest your gaze afar",
    },
    {
      prompt: "Gaze past the window and let your focus soften",
      whisper: "Release ciliary tension · look to the horizon",
    },
    {
      prompt: "Unclench your jaw and drop your shoulders",
      whisper: "A quiet pause for clearer vision",
    },
    {
      prompt: "Close your eyes gently and let the glare fade",
      whisper: "Inhale for four · exhale for four",
    },
    {
      prompt: "Trace a soft distant outline across the room",
      whisper: "Step back from the glow · let stillness settle",
    },
  ],
};

const LONG_CUES: Record<Language, CueCopy[]> = {
  zh: [
    {
      prompt: "离开屏幕起身走动，眺望远处并舒展肩颈",
      whisper: "长休时间 · 暂时远离近距离光源",
    },
    {
      prompt: "倒一杯温水，让双眼与思绪彻底松弛片刻",
      whisper: "起身活动 · 下一轮专注会更轻盈",
    },
  ],
  en: [
    {
      prompt: "Step away from the screen and stretch your shoulders",
      whisper: "Long break · rest away from close light",
    },
    {
      prompt: "Pour a glass of water and let your eyes wander afar",
      whisper: "Reset your posture · return refreshed",
    },
  ],
};

const params = new URLSearchParams(window.location.search);
const isSecondary = params.get("role") === "secondary";

const veilEl = document.getElementById("veil") as HTMLElement;
const tideFillEl = document.getElementById("tide-fill") as HTMLDivElement;
const promptEl = document.getElementById("prompt") as HTMLParagraphElement;
const whisperEl = document.getElementById("whisper") as HTMLParagraphElement;
const countdownEl = document.getElementById("countdown") as HTMLDivElement;
const countdownLabelEl = document.getElementById("countdown-label") as HTMLDivElement;
const frictionEl = document.getElementById("friction-zone") as HTMLElement;
const clockEl = document.getElementById("meta-clock") as HTMLSpanElement;
const kindEl = document.getElementById("meta-kind") as HTMLSpanElement;
const dotsEl = document.getElementById("rhythm-dots") as HTMLSpanElement;

if (isSecondary) {
  veilEl.classList.add("secondary");
}

let latestSnap: UiSnapshot | null = null;
let tideAnim: Animation | null = null;
let tideAnimKey = "";
let lastDotsKey = "";
let lastRandomKeyRender = "";
let lastSeqKey = "";
let holdStartMs: number | null = null;
let holdRaf: number | null = null;
const failsafeTimestamps: number[] = [];

function updateClock() {
  const now = new Date();
  const hh = now.getHours().toString().padStart(2, "0");
  const mm = now.getMinutes().toString().padStart(2, "0");
  clockEl.textContent = `${hh}:${mm}`;
}

if (!isSecondary) {
  updateClock();
  window.setInterval(updateClock, 15_000);
}

function formatTime(sec: number): string {
  const s = Math.max(0, Math.ceil(sec));
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${m}:${rem.toString().padStart(2, "0")}`;
}

function stopTideAnimation() {
  if (tideAnim) {
    tideAnim.cancel();
    tideAnim = null;
  }
  tideAnimKey = "";
}

function syncTideAnimation(
  breakSeq: number,
  totalSec: number,
  elapsedSec: number,
  reset: boolean,
) {
  const durationMs = Math.max(1000, totalSec * 1000);
  const clampedElapsedMs = Math.min(durationMs, Math.max(0, elapsedSec * 1000));
  const key = `${breakSeq}:${durationMs}`;

  if (reset || !tideAnim || tideAnimKey !== key) {
    stopTideAnimation();
    tideAnim = tideFillEl.animate(
      [
        { transform: "translate3d(-100%, 0, 0)" },
        { transform: "translate3d(0%, 0, 0)" },
      ],
      {
        duration: durationMs,
        easing: "linear",
        fill: "forwards",
      },
    );
    tideAnim.currentTime = clampedElapsedMs;
    tideAnimKey = key;
    return;
  }

  // `break_elapsed_sec` is floored to whole seconds by the backend FSM, so
  // continuous compositor time normally sits in `[elapsedSec*1000, (elapsedSec+1)*1000)`.
  // Only resync on large jumps (e.g. system sleep/wake) to keep 60/120Hz glide uninterrupted.
  const currentMs = typeof tideAnim.currentTime === "number" ? tideAnim.currentTime : 0;
  if (currentMs < clampedElapsedMs - 350 || currentMs > clampedElapsedMs + 1600) {
    tideAnim.currentTime = clampedElapsedMs;
  }
}

function renderRhythmDots(completed: number, total: number) {
  const count = Math.max(1, Math.min(8, total));
  const activeCount = Math.min(count, completed + 1);
  const key = `${activeCount}/${count}`;
  if (key === lastDotsKey) return;
  lastDotsKey = key;
  let html = "";
  for (let i = 0; i < count; i++) {
    const cls = i < activeCount ? "rhythm-dot filled" : "rhythm-dot";
    html += `<span class="${cls}"></span>`;
  }
  dotsEl.innerHTML = html;
}

function renderRandomKeys(lang: Language, sequence: string[], matched: number) {
  const key = sequence.join("");
  const renderKey = `${lang}:${key}:${matched}`;
  if (renderKey === lastRandomKeyRender) return;
  lastRandomKeyRender = renderKey;

  const resetHappened = lastSeqKey !== "" && lastSeqKey !== key && matched === 0;
  lastSeqKey = key;

  frictionEl.classList.add("visible");
  frictionEl.classList.toggle("active", matched > 0);
  if (resetHappened) {
    frictionEl.classList.remove("shake");
    void frictionEl.offsetWidth;
    frictionEl.classList.add("shake");
  }

  const charsHtml = sequence
    .map((ch, idx) => {
      const cls = idx < matched ? "key-char matched" : "key-char";
      const sep = idx < sequence.length - 1 ? `<span class="key-sep">·</span>` : "";
      return `<span class="${cls}">${ch}</span>${sep}`;
    })
    .join("");

  const prefix = lang === "en" ? "Need to interrupt · type" : "确需中断 · 依次键入";
  frictionEl.innerHTML = `<span>${prefix}</span><span class="key-seq">${charsHtml}</span>`;
}

const HOLD_RING_CIRCUMFERENCE = 2 * Math.PI * 8.5;

function renderHoldEsc(lang: Language, requiredMs: number, progress: number) {
  frictionEl.classList.add("visible");
  frictionEl.classList.toggle("active", progress > 0);
  const clamped = Math.min(1, Math.max(0, progress));
  const dashOffset = HOLD_RING_CIRCUMFERENCE * (1 - clamped);
  const secLabel = (requiredMs / 1000).toFixed(1).replace(/\.0$/, "");
  const prefix = lang === "en" ? "Need to interrupt · hold" : "确需中断 · 长按";
  const keyClass = clamped > 0 ? "key-char matched" : "key-char";
  frictionEl.innerHTML = `
    <span class="hold-wrap">
      <svg class="ring-svg" viewBox="0 0 22 22" aria-hidden="true">
        <circle class="ring-bg" cx="11" cy="11" r="8.5"></circle>
        <circle class="ring-fg" cx="11" cy="11" r="8.5"
          stroke-dasharray="${HOLD_RING_CIRCUMFERENCE.toFixed(2)}"
          stroke-dashoffset="${dashOffset.toFixed(2)}"></circle>
      </svg>
      <span>${prefix}</span>
      <span class="${keyClass}">Esc</span>
      <span class="hold-sec">(${secLabel}s)</span>
    </span>
  `;
}

function ensurePrimaryFocus() {
  if (isSecondary) return;
  window.focus();
  if (!document.hasFocus()) {
    void invoke("claim_overlay_focus");
  }
}

function render(snap: UiSnapshot) {
  // The 1 Hz tick and a key reply can arrive out of order; an older snapshot
  // would roll the unlock progress back for a moment.
  if (latestSnap && snap.seq && latestSnap.seq && snap.seq < latestSnap.seq) return;
  const prevPhase = latestSnap?.phase;
  const prevSeq = latestSnap?.break_seq;
  latestSnap = snap;
  const lang = snap.language;

  // Deterministic rotation synced across primary & all secondary displays via `break_seq`.
  const seq = Math.max(0, snap.break_seq);
  const theme = THEMES[(seq > 0 ? seq - 1 : 0) % THEMES.length];
  if (veilEl.dataset.theme !== theme.id) {
    veilEl.dataset.theme = theme.id;
  }

  const inBreak = snap.phase === "break_locked" || snap.phase === "break_skippable";
  const wasInBreak = prevPhase === "break_locked" || prevPhase === "break_skippable";
  const enteredBreak = !wasInBreak && inBreak;
  if (inBreak) {
    syncTideAnimation(
      snap.break_seq,
      snap.break_total_sec,
      snap.break_elapsed_sec,
      enteredBreak || prevSeq !== snap.break_seq,
    );
  } else {
    stopTideAnimation();
  }

  if (isSecondary) {
    return;
  }

  if (enteredBreak) {
    lastSeqKey = "";
    lastRandomKeyRender = "";
    ensurePrimaryFocus();
  }

  const pool = snap.break_kind === "long" ? LONG_CUES[lang] : MICRO_CUES[lang];
  const cue = pool[(seq > 0 ? seq - 1 : 0) % pool.length];

  promptEl.textContent = cue.prompt;
  whisperEl.textContent = cue.whisper;
  const kindLabel =
    snap.break_kind === "long"
      ? lang === "en"
        ? "LONG"
        : "长休"
      : lang === "en"
        ? "MICRO"
        : "微休";
  kindEl.textContent = `${lang === "en" ? theme.en.toUpperCase() : theme.zh} · ${kindLabel}`;
  countdownLabelEl.textContent = lang === "en" ? "REMAINING" : "剩余时间";
  renderRhythmDots(snap.completed_micros_since_long, snap.long_every_n_micros);

  countdownEl.textContent = formatTime(snap.break_remaining_sec);

  if (snap.phase !== "break_skippable" || !snap.unlock_challenge) {
    cancelHoldEsc();
    if (lastRandomKeyRender !== "" || frictionEl.innerHTML !== "") {
      lastRandomKeyRender = "";
      frictionEl.classList.remove("visible", "active", "shake");
      frictionEl.innerHTML = "";
    }
    return;
  }

  if (prevPhase !== "break_skippable") {
    ensurePrimaryFocus();
  }

  if (snap.unlock_challenge.mode === "random_keys") {
    cancelHoldEsc();
    renderRandomKeys(lang, snap.unlock_challenge.sequence, snap.unlock_challenge.matched);
  } else {
    const req = snap.unlock_challenge.required_ms;
    const progress = holdStartMs ? (performance.now() - holdStartMs) / req : 0;
    renderHoldEsc(lang, req, progress);
  }
}

function cancelHoldEsc() {
  holdStartMs = null;
  if (holdRaf !== null) {
    cancelAnimationFrame(holdRaf);
    holdRaf = null;
  }
}

function tickHoldEsc(requiredMs: number) {
  if (holdStartMs === null) {
    return;
  }
  const elapsed = performance.now() - holdStartMs;
  const progress = Math.min(1, elapsed / requiredMs);
  renderHoldEsc(latestSnap?.language ?? "zh", requiredMs, progress);
  if (progress >= 1) {
    cancelHoldEsc();
    void invoke<UiSnapshot>("complete_hold_esc").then(render);
    return;
  }
  holdRaf = requestAnimationFrame(() => tickHoldEsc(requiredMs));
}

if (!isSecondary) {
  window.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && e.ctrlKey && e.altKey && e.metaKey && e.shiftKey) {
      e.preventDefault();
      const now = Date.now();
      failsafeTimestamps.push(now);
      while (failsafeTimestamps.length > 0 && now - failsafeTimestamps[0] > 2000) {
        failsafeTimestamps.shift();
      }
      if (failsafeTimestamps.length >= 3) {
        failsafeTimestamps.length = 0;
        void invoke("trigger_emergency_failsafe");
      }
      return;
    }

    if (
      e.key === "Escape" ||
      e.key === " " ||
      e.key === "Enter" ||
      (e.metaKey && e.key.toLowerCase() === "w")
    ) {
      e.preventDefault();
    }

    if (!latestSnap || latestSnap.phase !== "break_skippable" || !latestSnap.unlock_challenge) {
      return;
    }

    if (latestSnap.unlock_challenge.mode === "random_keys") {
      if (!e.metaKey && !e.ctrlKey && !e.altKey && /^[a-zA-Z]$/.test(e.key)) {
        e.preventDefault();
        void invoke<UiSnapshot>("submit_unlock_key", { ch: e.key }).then(render);
      }
    } else if (latestSnap.unlock_challenge.mode === "hold_esc") {
      if (e.key === "Escape" && !e.repeat && holdStartMs === null) {
        holdStartMs = performance.now();
        tickHoldEsc(latestSnap.unlock_challenge.required_ms);
      }
    }
  });

  window.addEventListener("keyup", (e) => {
    if (e.key === "Escape" && holdStartMs !== null) {
      cancelHoldEsc();
      if (
        latestSnap?.phase === "break_skippable" &&
        latestSnap.unlock_challenge?.mode === "hold_esc"
      ) {
        renderHoldEsc(latestSnap.language, latestSnap.unlock_challenge.required_ms, 0);
      }
    }
  });
}

void listen<UiSnapshot>("lull://snapshot", (ev) => {
  render(ev.payload);
});

void invoke<UiSnapshot>("get_snapshot").then((snap) => {
  render(snap);
  if (!isSecondary && (snap.phase === "break_locked" || snap.phase === "break_skippable")) {
    void invoke("claim_overlay_focus");
    window.focus();
  }
});
