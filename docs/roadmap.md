# Roadmap

Storegen is deliberately small at 0.0.1. The goal is one trustworthy renderer, one config, one validation path — not a design suite.

## v0.0.1 — shipped

- Native Rust/Rune CLI and headless renderer.
- Nine templates, programmatic device frames, nine store presets.
- Legacy deck import with an unmapped-field report.
- GPP, Fastlane, and generic output layouts.
- Incremental cache, BLAKE3 manifest, `render --check`.
- Validation for dimensions, alpha, format, size, counts, copy, contrast, duplicates, unused input, and manifest drift.
- Read-only native preview.
- Synthetic sample app, static website, CI, OSS files.

## v0.1.0 — native editor

- Deck list by platform/device/locale.
- Live canvas with safe-area overlay and connected/isolated mode.
- Inspector for template, copy, screenshot, background, frame, and theme.
- Drag reorder, inline copy editing, screenshot drop.
- Autosave to `project.toml` and copy files, undo/redo.
- Render queue, validation panel, open output, before/after diff.
- No change to the CLI config format.

## Later

- `adb` capture from a connected emulator/device.
- Optional Play Developer API upload (credentials stay in the app repo/CI secrets).
- Promo frame/video export.
- Multi-app recent-project library.
- Signed release binaries and a Homebrew tap, only when the project is ready to support them.

## Explicit non-goals

- A full Figma replacement or freeform vector editor.
- Building app icons from scratch (Storegen composes provided art).
- Managing store listings, descriptions, pricing, or credentials.
- An AGPL or source-available-only core.
- A paid tier in the MVP.

Versioning is semantic. Presets, templates, and the config schema are versioned independently; migrations will ship with the code that needs them.