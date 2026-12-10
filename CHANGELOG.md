# Changelog

All notable changes to Lull are documented in this file.

Format: a `## [<version>] - <date>` heading per release. The release workflow reads the section
matching the tag and uses it both as the GitHub Release body and as the in-app update prompt
(`latest.json` → `notes`). Keep the first ~500 characters user-facing and self-contained — that is
what the update prompt shows.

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
