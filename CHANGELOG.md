# Changelog

All notable changes to Lull are documented in this file.

Format: a `## [<version>] - <date>` heading per release. The release workflow reads the section
matching the tag and uses it both as the GitHub Release body and as the in-app update prompt
(`latest.json` → `notes`). Keep the first ~500 characters user-facing and self-contained — that is
what the update prompt shows.

## [0.4.6] - 2026-12-03

### Added
- **Launch at Login:** Added a "Launch at Login" toggle at the bottom of Settings → Rhythm, backed by `tauri-plugin-autostart` (`MacosLauncher::LaunchAgent`) and synchronized with `config.toml` on startup and toggle.
