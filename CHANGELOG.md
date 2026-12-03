# Changelog

All notable changes to Storegen are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses semantic versioning.

## [0.0.1] — 2026-12-04

The first public MVP: a native CLI, renderer, validator, and open-source project skeleton.

### Added

- Rust workspace with `storegen-core`, `storegen-import`, `storegen-templates`, `storegen-app`, and `storegen-cli`.
- Native Rune headless renderer with deterministic offscreen PNG/JPEG output.
- Nine built-in templates: Hero, Tilt, Split, Full-bleed, Feature grid, Text-only, Connected canvas, Feature graphic, and Icon.
- Programmatic device frames with bezel, rim, notch/island, shadow, and reflection.
- Versioned Google Play and Apple presets for phone, tablet, feature graphic, and icon sizes.
- `storegen init` scaffolding with owned synthetic placeholder screenshots.
- `storegen import` for legacy `app-store-screenshots.json` v1/v2 decks, including localized copy, secondary screenshots, app icons, connected-canvas flags, and transform rectangles.
- `storegen render`, `render --check`, `validate --strict`, `preview`, and `doctor`.
- Generic, Gradle Play Publisher, and Fastlane output layouts.
- Incremental cache keyed by inputs, config, source bytes, and template version.
- BLAKE3 manifest with output dimensions, format, size, preset, template, and warnings.
- Store validation for dimensions, alpha, format, file size, screenshot counts, missing copy, contrast, duplicate assets, unused screenshots, and manifest drift.
- Read-only native Rune preview window.
- Synthetic `examples/sample-app` with three locales, two Android devices, an iPhone preset, feature graphic, icon, and committed outputs.
- Static website and GitHub Pages deployment.
- CI for formatting, clippy, tests, sample render check, and strict validation.
- MIT license, security policy, code of conduct, contributing guide, issue/PR templates, and third-party notices.

### Known limitations

- The full editor (deck list, canvas, inspector, drag reorder, inline editing, autosave, undo/redo) is not in 0.0.1; it is the v0.1.0 target.
- Capture from emulators/devices and upload to Play/App Store Connect are not implemented.
- Imported decks are visually equivalent, not pixel-identical to the legacy HTML export.
- Cross-platform GPU output may differ; macOS Apple silicon is the reference.
- Rune is pre-release and pinned to a `dev` revision.

[0.0.1]: https://github.com/awbuilds/storegen