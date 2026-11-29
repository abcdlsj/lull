<p align="center">
  <img src="assets/icon/appicon.svg" width="112" alt="Lull icon">
</p>

<h1 align="center">Lull</h1>

<p align="center">
  <b>A quiet, distraction-free eye-care companion for macOS.</b><br>
  Built with Rust, native macOS frameworks, and on-demand Tauri v2 views.
</p>

<p align="center">
  <a href="https://github.com/abcdlsj/lull/releases/latest">Download for macOS</a>
  &nbsp;·&nbsp;
  <a href="#features">Features</a>
  &nbsp;·&nbsp;
  <a href="#screenshots">Screenshots</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/abcdlsj/lull/issues">Feedback</a>
</p>

<p align="center">
  <img src="assets/screenshots/break-overlay.png" width="840" alt="Lull Break Overlay">
</p>

---

## Why Lull

Most eye-break apps fail in one of two ways:

1. **Easy to dismiss on autopilot** — a fixed "Skip" button or single `Esc` press trains you to close breaks in half a second before your eyes ever leave the screen.
2. **Awkward interruptions during meetings** — plugging into a conference room projector or sharing your screen in a muted call shouldn't flash a full-screen lock in front of your team.

Lull fixes both while staying completely out of your way: **no sound effects, no nagging streaks, no telemetry, and zero background WebViews while you focus**.

---

## Screenshots

<table>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/settings-rhythm.png" alt="Lull Settings - Rhythm"><br>
      <sub><b>Rhythm &amp; Anti-Habit</b> — Clean cadence controls, light/dark themes, and bilingual UI</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/settings-shield.png" alt="Lull Settings - Shield"><br>
      <sub><b>Meeting &amp; Casting Shield</b> — Searchable built-in catalog &amp; drag-and-drop fullscreen app icons</sub>
    </td>
  </tr>
</table>

---

## Features

### Breaks You Actually Take
- **20-20-20 Rhythm**: Configurable micro-breaks (default 20 s every 20 min) and long breaks (3 min every 4 cycles) with 5 rotating calm visual themes.
- **Natural Idle Credit**: Stepping away from your desk or looking off-screen automatically resets the break timer — no pointless reminders right after you return.
- **Typing Pause Grace**: Never cuts you off mid-sentence. Lull senses typing cadence (pulse rate only, never keycodes) and waits briefly for a natural pause before starting a break.
- **Non-Intrusive Pre-Break Capsule**: Appears quietly 15 seconds ahead with a one-tap `+2m` (`⌘.`) defer option without stealing editor or IME focus.
- **Conscious Unlock**: Hides skip controls for the first few seconds so you actually look away, then lets you interrupt intentionally via a short random letter sequence (e.g. `K · P · M`) or holding `Esc`.

### Built-In Meeting, Casting & Fullscreen Shield
- **Hardware Mic & Camera Awareness**: Uses native CoreAudio & CoreMediaIO listeners (with a 4-second debounce so brief voice messages don't false-trigger).
- **48 Built-In Meeting, Casting & Sharing Apps**: Automatically pauses during calls, wireless casting, screen sharing, or screen recording — including **WeCom (企业微信会议 & TCDApp 投屏)**, **Tencent Meeting / VooV**, **Feishu / Lark**, **DingTalk**, **Zoom**, **Microsoft Teams**, **Slack**, **Discord**, **Huawei WeLink / IdeaShare**, **Barco ClickShare**, **MAXHUB**, **LeboCast**, **Chrome / Edge / Arc web sharing**, **OBS**, **Loom**, and more — without falsely pausing when chat windows sit idle in the background.
- **Unfamiliar Display & Mirroring Protection**: Instantly pauses on screen mirroring, AirPlay, or any untrusted projector/TV. Trust your desk or home monitor once from the menu bar or Settings.
- **Post-Meeting Soft Landing**: Gives you a 2.5-minute buffer after a meeting or screen share ends before resuming reminders.
- **Drag-and-Drop Fullscreen Apps**: Drag any `.app` (Keynote, PowerPoint, video players, games) directly onto Settings — or pick from `/Applications` — to silence breaks whenever those apps run fullscreen, while keeping breaks active during fullscreen coding or browsing.

### Featherweight, Focus-Safe & Private
- **Near-Zero Footprint (`< 15 MB` idle RAM)**: WebViews are created on demand right before a break and torn down automatically 3 seconds after it ends.
- **Multi-Display & Fullscreen-Space Safe**: Covers every display cleanly without swiping Spaces and restores focus to your previous app afterward.
- **Guaranteed Fail-Safe**: Backed by an independent Rust watchdog timer and a hardware escape shortcut (`⌃⌥⌘⇧ + Esc` × 3) so your screen can never get stuck.
- **Private & Offline-First**: Zero analytics, zero audio/video capture, zero keycode recording, and locally bundled fonts. Optional in-app updates are Ed25519-signed and verified locally.

---

## Install

1. Download the latest `Lull-vX.Y.Z-aarch64.dmg` from [GitHub Releases](https://github.com/abcdlsj/lull/releases/latest).
2. Drag **Lull.app** into **Applications** and open it.
3. Lull lives quietly in your macOS menu bar. Click the icon to open **Preferences**, trust your desk monitor, or preview a micro-break.

> **macOS Gatekeeper note**: Lull is currently ad-hoc signed. If macOS warns that the app is from an unidentified developer on first launch, run:
> ```sh
> xattr -dr com.apple.quarantine /Applications/Lull.app
> ```

---

## Configuration

All settings are stored in `~/.config/lull/config.toml` and hot-reload automatically on save (see [docs/config.example.toml](docs/config.example.toml)):

```toml
language = "zh"        # "zh" or "en"
appearance = "system"  # "system", "light", or "dark"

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
suppress_on_meeting_or_sharing = true
suppress_on_mirror_or_airplay = true
suppress_on_unfamiliar_display = true
post_meeting_grace_sec = 150
trusted_displays = []
presentation_apps = ["com.apple.iWork.Keynote", "com.microsoft.Powerpoint"]
```

---

## Development

Requires **macOS 13+**, **Rust (stable)**, **Node.js 22+**, and **pnpm 10+**.

```sh
pnpm install
pnpm build
cargo test --workspace
APPLE_SIGNING_IDENTITY="-" pnpm tauri build --config apps/daemon/src-tauri/tauri.conf.json --bundles app,dmg
```

## Architecture

```text
lull/
├── crates/
│   ├── core/               # Pure Rust FSM, idle credit, adaptive friction, TOML config
│   ├── platform-api/       # Cross-platform probe traits
│   ├── platform-macos/     # CoreAudio, CoreMediaIO, CoreGraphics, AppKit NSPanel & app icons
│   └── platform-windows/   # Windows adapter stub
├── apps/
│   └── daemon/             # Tauri v2 host, menu bar tray, on-demand WebViews & bundled fonts
├── assets/
│   ├── icon/               # App & menu bar template icon generator
│   └── screenshots/        # Documentation screenshots
└── docs/                   # DESIGN.md & config.example.toml
```

---

## Feedback & License

Found a bug, missing a meeting/casting app, or have a suggestion? Open an issue on [GitHub Issues](https://github.com/abcdlsj/lull/issues) — or click the GitHub icon in the bottom-right corner of Lull's Preferences window.

Licensed under the [MIT License](LICENSE).
