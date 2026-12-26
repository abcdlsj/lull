# Changelog

All notable changes to Lull are documented in this file.

Format: a `## [<version>] - <date>` heading per release. The release workflow reads the section
matching the tag and uses it both as the GitHub Release body and as the in-app update prompt
(`latest.json` → `notes`). Keep the first ~500 characters user-facing and self-contained — that is
what the update prompt shows.

## [Unreleased]

You can now follow break progress on every display. The same band of light moves across each screen in sync, while the countdown and unlock controls stay on one screen.

### Fixed
- Secondary displays now show the tide throughout both short and long breaks. Each display scales the animation to its own width.

## [0.4.12] - 2026-12-26

Lull 0.4.12 stops switches from reverting when you trust a display right after editing settings, keeps the unlock key progress steady in break overlays, and stops the update pill from jumping back to 0% after an update starts.

### Fixed
- **Trusting a display:** unsaved settings changes (including a just-toggled switch) are saved before trusting a display, so the switch no longer flips back; in-flight saves no longer overwrite the display list with an older one.
- **Break overlay unlock progress:** the unlock key progress is no longer pulled back by the 1 Hz heartbeat; snapshots carry a sequence number taken inside the FSM lock and older snapshots are discarded.
- **Update progress:** when the download command's reply arrives after progress events, it no longer resets the progress bar to 0% or leaves fast downloads stuck on "downloading".

## [0.4.11] - 2026-12-18

Lull 0.4.11 fixes macOS menu bar and overlay panels becoming invisible after long uptime, display sleep/wake, or Space switching.

### Fixed
- **macOS stale-Space & off-screen window recovery:** dropped `Stationary` collection behavior so SkyLight no longer pins hidden panels to stale Spaces, and added automatic off-screen / inactive-Space self-healing when presenting windows.

## [0.4.10] - 2026-12-14

Lull 0.4.10 fixes the `⌘.` shortcut badge alignment on the pre-break HUD capsule so the Command symbol and key label sit cleanly on the same baseline.

### Fixed
- **HUD shortcut badge alignment:** the pre-break defer button (`⌘.`) now uses the system sans-serif font stack instead of inheriting Space Grotesk, eliminating modifier symbol fallback misalignment.

## [0.4.9] - 2026-12-12

The "+2m" defer shortcut on the pre-break capsule actually works now. It used to be listened for through an event tap that macOS silently blocks until you grant Input Monitoring, so pressing it did nothing; it is now registered as a real macOS hotkey, which needs no permission and only exists during the 15-second capsule window.

### Fixed
- **`⌘.` defers the break again:** the pre-break defer hotkey is now registered with the system hotkey API instead of a background event tap, so it fires without Input Monitoring or Accessibility permission and is torn down the moment the capsule closes.
- **No global side effects:** `⌘.` stays untouched in every other app; it is only captured while the pre-break capsule is on screen and a defer is still available.
- **Fail-safe chord kept:** the hardware `⌃⌥⌘⇧ + Esc` emergency escape is unchanged.

## [0.4.8] - 2026-12-10

The break screen has been redesigned around a single soft "peripheral tide": a low-contrast band of light sweeps slowly from left to right, so the remaining time is readable from the corner of your eye while the upper half of the screen stays quiet and empty. No rings, no breathing aura, no pulsing icons.

### Changed
- **New break veil:** all expanding ripples, breathing rings and the blinking-eye icon are gone; the veil is a theme-tinted glass layer with a fine paper grain, and the countdown moved into a thin bottom bar.
- **Peripheral tide:** progress is shown as a soft, feathered light front instead of a hard edge, tuned to stay visible without pulling focus.
- **Buttery motion:** the tide is driven by a single continuous compositor animation, removing the 1 Hz stutter that the old per-second CSS transition produced.

### Fixed
- **Local install script:** `scripts/install-macos.sh` now looks for the built app in the workspace bundle directory, so local build + sign + install completes instead of aborting after a successful build.

## [0.4.7] - 2026-12-09

Lull 0.4.7 refreshes the UI with offline Space Grotesk typography, concentric radii, subtle top rim highlights, quintic press motion, and crisp SVG icons across the updater and settings.

### Changed
- **Visual polish:** adopted offline Space Grotesk typography, top rim highlights, concentric card/button radii, and quintic ease-out press feedback.
- **Crisp SVG icons:** replaced remaining Unicode symbols in the update pill, remove buttons, and catalog chevrons with vector SVG icons.
- **Local signing:** macOS local build scripts now resolve the codesigning identity dynamically instead of hardcoding or falling back straight to ad-hoc.

## [0.4.6] - 2026-12-03

### Added
- **Launch at Login:** Added a "Launch at Login" toggle at the bottom of Settings → Rhythm, backed by `tauri-plugin-autostart` (`MacosLauncher::LaunchAgent`) and synchronized with `config.toml` on startup and toggle.
