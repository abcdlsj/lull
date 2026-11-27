import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { UiSnapshot } from "./types";

const MICRO_PROMPTS = [
  "看向 6 米以外的物体，缓慢眨眼两次",
  "视线移向远处柔和的轮廓，放松眼周肌肉",
  "望向窗外或房间尽头，轻轻深呼吸一次",
];
const LONG_PROMPT = "起身离开屏幕，活动肩颈并远眺片刻";

const params = new URLSearchParams(window.location.search);
const isSecondary = params.get("role") === "secondary";

const veilEl = document.getElementById("veil") as HTMLElement;
const promptEl = document.getElementById("prompt") as HTMLParagraphElement;
const fillEl = document.getElementById("progress-fill") as HTMLDivElement;
const countdownEl = document.getElementById("countdown") as HTMLDivElement;
const frictionEl = document.getElementById("friction-zone") as HTMLElement;

if (isSecondary) {
  veilEl.classList.add("secondary");
}

let latestSnap: UiSnapshot | null = null;
let lastSeqKey = "";
let promptIndex = Math.floor(Math.random() * MICRO_PROMPTS.length);
let holdStartMs: number | null = null;
let holdRaf: number | null = null;
const failsafeTimestamps: number[] = [];

function formatTime(sec: number): string {
  const s = Math.max(0, Math.ceil(sec));
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${m}:${rem.toString().padStart(2, "0")}`;
}

function renderRandomKeys(sequence: string[], matched: number) {
  const key = sequence.join("");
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

  frictionEl.innerHTML = `<span>确需中断：依次键入</span><span class="key-seq">${charsHtml}</span>`;
}

const RING_CIRCUMFERENCE = 2 * Math.PI * 9;

function renderHoldEsc(requiredMs: number, progress: number) {
  frictionEl.classList.add("visible");
  frictionEl.classList.toggle("active", progress > 0);
  const dashOffset = RING_CIRCUMFERENCE * (1 - Math.min(1, Math.max(0, progress)));
  const secLabel = (requiredMs / 1000).toFixed(1).replace(/\.0$/, "");
  frictionEl.innerHTML = `
    <span class="hold-wrap">
      <svg class="ring-svg" viewBox="0 0 22 22" aria-hidden="true">
        <circle class="ring-bg" cx="11" cy="11" r="9"></circle>
        <circle class="ring-fg" cx="11" cy="11" r="9"
          stroke-dasharray="${RING_CIRCUMFERENCE.toFixed(2)}"
          stroke-dashoffset="${dashOffset.toFixed(2)}"></circle>
      </svg>
      <span>确需中断：持续按住 Esc（${secLabel}s）</span>
    </span>
  `;
}

function render(snap: UiSnapshot) {
  const prevPhase = latestSnap?.phase;
  latestSnap = snap;

  if (prevPhase !== "break_locked" && snap.phase === "break_locked") {
    promptIndex = (promptIndex + 1) % MICRO_PROMPTS.length;
    lastSeqKey = "";
  }

  promptEl.textContent =
    snap.break_kind === "long" ? LONG_PROMPT : MICRO_PROMPTS[promptIndex];

  const total = Math.max(1, snap.break_total_sec);
  const pct = Math.min(100, Math.max(0, (snap.break_elapsed_sec / total) * 100));
  fillEl.style.width = `${pct.toFixed(1)}%`;
  countdownEl.textContent = formatTime(snap.break_remaining_sec);

  if (isSecondary) {
    return;
  }

  // BreakLocked: absolute vacuum — completely blank bottom area.
  if (snap.phase !== "break_skippable" || !snap.unlock_challenge) {
    cancelHoldEsc();
    frictionEl.classList.remove("visible", "active", "shake");
    frictionEl.innerHTML = "";
    return;
  }

  if (snap.unlock_challenge.mode === "random_keys") {
    cancelHoldEsc();
    renderRandomKeys(snap.unlock_challenge.sequence, snap.unlock_challenge.matched);
  } else {
    const req = snap.unlock_challenge.required_ms;
    const progress = holdStartMs ? (performance.now() - holdStartMs) / req : 0;
    renderHoldEsc(req, progress);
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
  renderHoldEsc(requiredMs, progress);
  if (progress >= 1) {
    cancelHoldEsc();
    void invoke<UiSnapshot>("complete_hold_esc").then(render);
    return;
  }
  holdRaf = requestAnimationFrame(() => tickHoldEsc(requiredMs));
}

if (!isSecondary) {
  window.addEventListener("keydown", (e) => {
    // Redundant fail-safe chord: Ctrl+Opt+Cmd+Shift+Escape 3x within 2s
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

    // Swallow standard single-key escape attempts (Esc, Space, Enter, Cmd+W).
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
        renderHoldEsc(latestSnap.unlock_challenge.required_ms, 0);
      }
    }
  });
}

void listen<UiSnapshot>("lull://snapshot", (ev) => {
  render(ev.payload);
});

void invoke<UiSnapshot>("get_snapshot").then(render);
