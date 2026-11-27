import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { UiSnapshot } from "./types";

const labelEl = document.getElementById("hud-label") as HTMLSpanElement;
const deferBtn = document.getElementById("defer-btn") as HTMLButtonElement;

function render(snap: UiSnapshot) {
  const kindText = snap.break_kind === "long" ? "即将长休" : "即将远眺";
  if (snap.waiting_for_typing_pause) {
    labelEl.textContent = `${kindText} · 等待输入停顿`;
  } else {
    labelEl.textContent = `${kindText} · ${snap.pre_cue_remaining_sec}s`;
  }

  if (snap.can_defer) {
    deferBtn.classList.remove("hidden");
  } else {
    deferBtn.classList.add("hidden");
  }
}

deferBtn.addEventListener("click", () => {
  void invoke("defer_pre_break");
});

void listen<UiSnapshot>("lull://snapshot", (ev) => {
  render(ev.payload);
});

void invoke<UiSnapshot>("get_snapshot").then(render);
