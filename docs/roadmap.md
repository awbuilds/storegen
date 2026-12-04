# Roadmap

Storegen is deliberately small at 0.2.0. The goal is one trustworthy renderer, one config, one validation path — not a design suite.

## v0.0.1 — shipped

- Native Rust/Rune CLI and headless renderer.
- Nine templates, programmatic device frames, nine store presets.
- Legacy deck import with an unmapped-field report.
- GPP, Fastlane, and generic output layouts.
- Incremental cache, BLAKE3 manifest, `render --check`.
- Validation for dimensions, alpha, format, size, counts, copy, contrast, duplicates, unused input, and manifest drift.
- Read-only native preview.
- Synthetic sample app, static website, CI, OSS files.

## v0.1.0 — native editor (shipped)

- Deck list by platform/device/locale, with a live template canvas.
- Inspector for headline, subheadline, label, badge, template, background, and light/dark theme.
- Reorder, duplicate, and delete slides; inline copy editing.
- Autosave to `project.toml` and copy files; undo/redo across copy and slide changes.
- Background render-all and validate actions with their CLI output in the status bar.
- Refresh preview and open-output actions.
- Headless editor snapshots through `storegen edit -- --snap out.png`.
- No change to the CLI config format.

## v0.2.0 — editor drop and safe area (shipped)

- Screenshot replacement by dropping a PNG/JPEG on the canvas; the asset is copied into the project and applied across the platform locales.
- Toggleable safe-area overlay on the live canvas.
- Editor screenshot updated.

Deferred to a later editor pass: connected/isolated canvas, before/after diff, and a persistent render queue.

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