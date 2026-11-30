import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Appearance, UiSnapshot } from "./types";

const labelEl = document.getElementById("hud-label") as HTMLSpanElement;
const deferBtn = document.getElementById("defer-btn") as HTMLButtonElement;
const darkQuery = window.matchMedia("(prefers-color-scheme: dark)");
let currentAppearance: Appearance = "system";
let hudRevealed = false;

function scheduleHudReveal() {
  if (hudRevealed) return;
  hudRevealed = true;
  requestAnimationFrame(() => {
    requestAnimationFrame(() => {
      void invoke("reveal_hud");
    });
  });
}

function applyAppearance(appearance: Appearance) {
  currentAppearance = appearance;
  const resolved =
    appearance === "system" ? (darkQuery.matches ? "dark" : "light") : appearance;
  if (document.documentElement.dataset.resolvedTheme !== resolved) {
    document.documentElement.dataset.resolvedTheme = resolved;
  }
}

darkQuery.addEventListener("change", () => {
  if (currentAppearance === "system") {
    applyAppearance("system");
  }
});

function render(snap: UiSnapshot) {
  applyAppearance(snap.appearance);
  const en = snap.language === "en";
  const kindText =
    snap.break_kind === "long"
      ? en
        ? "Long break"
        : "即将长休"
      : en
        ? "Rest eyes"
        : "即将远眺";

  if (snap.waiting_for_typing_pause) {
    labelEl.textContent = en ? `${kindText} · Waiting` : `${kindText} · 等待输入停顿`;
  } else {
    labelEl.textContent = `${kindText} · ${snap.pre_cue_remaining_sec}s`;
  }

  deferBtn.title = en ? "Defer by 2 minutes (⌘.)" : "顺延 2 分钟 (⌘.)";

  if (snap.can_defer) {
    deferBtn.classList.remove("hidden");
  } else {
    deferBtn.classList.add("hidden");
  }

  scheduleHudReveal();
}

deferBtn.addEventListener("click", () => {
  void invoke("defer_pre_break");
});

void listen<UiSnapshot>("lull://snapshot", (ev) => {
  render(ev.payload);
});

void invoke<UiSnapshot>("get_snapshot").then(render);
