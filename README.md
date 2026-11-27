<p align="center">
  <img src="assets/icon/appicon.svg" width="128" alt="Lull icon">
</p>

<h1 align="center">Lull</h1>

<p align="center">
  An ultra-minimal, zero-noise, anti-distraction eye-care daemon for macOS — built on <b>Rust</b>, native macOS frameworks, and <b>Tauri v2</b> JIT views.
</p>

---

## Why Lull

Most break reminders fail for two reasons:

1. **Muscle-memory dismissal**: Fixed skip buttons and single-key shortcuts (`Esc` / `Cmd+X`) train a sub-second reflex that closes the break before your eyes ever leave the screen.
2. **Meeting & projection ambushes**: Walking into a conference room and plugging in HDMI, or joining a muted call / screen share, causes a full-screen lock overlay to flash in front of everyone.

Lull solves both while staying silent, minimal, and nearly invisible (`0` WebViews resident during focus time, zero sounds, zero telemetry, zero camera inference, zero gamification).

## Highlights

- **JIT Warmup & Teardown (`< 15 MB` idle RSS)**: Zero `WKWebView` instances exist while you focus. Overlays pre-warm invisibly at `T-15s` across all displays for a 0 ms flash-free fade-in, and tear down automatically 3 seconds after each break.
- **Anti-Habit Friction**:
  - **Natural idle credit**: Stepping away or looking off-screen automatically deducts and resets micro/long break timers.
  - **Typing cadence deferral**: Measures keystroke pulse rate (never keycodes) during the final 15s window and waits for a natural 1.5s pause (capped at 30s).
  - **Front-loaded `+2m` wrap-up**: A non-activating top HUD capsule (`⌘. +2m`, never stealing editor or Chinese IME focus) handles legitimate wrap-ups once per cycle.
  - **Initial vacuum lock**: First 5s (micro) / 8s (long) hide all exit controls and swallow `Esc` / `Space` / `Enter` / `Cmd+W` to break spinal-reflex dismissal.
  - **Adaptive conscious unlock**: Dynamic random letter sequence (e.g. `K · P · M`, resetting on wrong input) or damped `Esc` hold ring — escalating on consecutive skips with retained fatigue debt (8m → 5m).
- **Zero-Config Meeting & Projection Shield**:
  - **Unfamiliar displays & mirroring**: Instant suppression on screen mirroring, AirPlay, or any untrusted external display/projector via `CGDisplayRegisterReconfigurationCallback`. Trust your desk/home monitors once from the menu bar or Settings.
  - **Hardware mic & camera listeners**: Native CoreAudio & CoreMediaIO property listeners with a 4-second debounce window (ignores brief voice messages / dictation).
  - **Meeting & screen-share overlays**: Lightweight `CGWindowListCopyWindowInfo` checks for active meeting hosts (`CptHost`, Tencent Meeting, Feishu/Lark, WeCom, Slack, Teams) and elevated sharing bars — never falsely triggered by idle background IM windows or fullscreen IDEs.
  - **Post-meeting soft landing**: 150s grace period after a meeting or projection ends so you can save notes before any deferred break cues.
- **Focus-Safe Multi-Display Overlays & Fail-Safe**:
  - Warm low-contrast charcoal frost (`rgba(26, 27, 30, 0.82)` + `blur(36px)`) on `kCGScreenSaverWindowLevel` with `FullScreenAuxiliary | CanJoinAllSpaces` — covers fullscreen Spaces in place with zero Space swipe and restores previous app focus cleanly.
  - Independent Rust-native **Watchdog Timer** (`duration + 5s`) and hardware escape chord (`⌃⌥⌘⇧ + Esc` × 3 within 2s) guarantee the screen can never be stuck.

## Configuration

Declarative, hot-reloaded TOML at `~/.config/lull/config.toml` (see [docs/config.example.toml](docs/config.example.toml) and [docs/DESIGN.md](docs/DESIGN.md)):

```toml
[schedule]
micro_interval_sec = 1200
micro_duration_sec = 20
long_every_n_micros = 4
long_duration_sec = 180
natural_idle_reset_sec = 30

[anti_habit]
pre_cue_sec = 15
max_defer_count = 1
typing_burst_max_wait_sec = 30
locked_calm_micro_sec = 5
locked_calm_long_sec = 8
unlock_mode = "random_keys" # or "hold_esc"

[suppression]
suppress_on_mic_or_camera = true
mic_debounce_sec = 4
suppress_on_mirror_or_airplay = true
suppress_on_unfamiliar_display = true
post_meeting_grace_sec = 150
trusted_displays = []
presentation_apps = ["com.apple.iWork.Keynote", "com.microsoft.Powerpoint"]
```

## Development

```sh
pnpm install
pnpm build
cargo test --workspace
pnpm tauri build --config apps/daemon/src-tauri/tauri.conf.json --bundles app,dmg
```

## Architecture

```text
lull/
├── crates/
│   ├── core/               # Pure Rust monotonic FSM, idle credit, adaptive friction, TOML config
│   ├── platform-api/       # Cross-platform system probe traits
│   ├── platform-macos/     # CoreAudio, CoreMediaIO, CoreGraphics, AppKit NSPanel & fail-safe tap
│   └── platform-windows/   # Reserved Windows adapter stub
├── apps/
│   └── daemon/             # Tauri v2 host, monochrome menu bar tray, JIT views (< 20 KB UI)
├── assets/icon/            # Parametric SVG & ICNS / menu bar template generator
└── docs/                   # DESIGN.md & config.example.toml
```

## License

[MIT](LICENSE)
