# Roadmap

Storegen is deliberately small at 0.11.0. The goal is one trustworthy renderer, one config, one validation path — not a design suite.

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

## v0.3.0 — editor loop complete (shipped)

- Isolated and connected canvas modes.
- Last-render comparison in split view.
- Persistent per-slide render queue with manifest merging, retry, and clear-finished.
- Clickable validation panel that selects the relevant slide.
- Screenshot drops scoped to this locale or all locales.
- Cmd/Ctrl+S, Cmd/Ctrl+Z, Shift+Cmd/Ctrl+Z, and Cmd/Ctrl+R.
- Version 0.3.0; no tag or release.

## v0.4.0 — device capture (shipped)

- `storegen capture` takes a screenshot from a connected Android emulator or device through `adb exec-out screencap -p`.
- `--list`, `--serial`, `--device`, `--locale`, `--only`, and `--all-locales` control the target.
- `--from shot.png` imports an existing image for CI, scripted decks, and non-Android platforms.
- Captures are verified, size-bounded, written atomically, and recorded in `project.toml` when a slide has no screenshot path.
- Storegen Studio has a **Capture device** action that queues the capture and refreshes the preview.
- `storegen doctor` reports adb availability without treating a missing adb as a failure.
- Version 0.4.0; no tag or release.

## v0.5.0 — editor polish (shipped)

- Drag a slide in the deck list to reorder it; one undo restores the whole gesture.
- The inspector shows the resolved screenshot path for the current platform/device/locale, with Reveal and Clear actions.
- Clear removes the configured screenshot without deleting the asset from disk.
- Screenshot drops resolve destinations through `Project::asset_path`.
- Render-check and doctor JSON failures emit exactly one object.
- Version 0.5.0; no tag or release.

## v0.6.0 — project launcher (shipped)

- `storegen edit` with no `--project` opens the current deck when the folder has one.
- Otherwise, or after **All projects**, Studio shows a recent-project launcher.
- Recent decks are remembered per user, de-duplicated, capped at 12, and pruned when the folder disappears.
- Project folders are discovered at the current directory or `./store-assets`.
- Version 0.6.0; no tag or release.

## v0.7.0 — create and pick (shipped)

- The launcher has a **New project…** form with a name field, parent-folder picker, and Create action.
- Creating a project scaffolds the demo deck and opens it immediately.
- The screenshot inspector has **Replace…**, backed by the native image picker, in addition to Reveal and Clear.
- Version 0.7.0; no tag or release.

## v0.8.0 — import in Studio (shipped)

- **Import deck…** in the launcher picks a legacy `app-store-screenshots.json`, then an output folder.
- The importer copies screenshots, preserves copy, reports unmapped fields, and opens the migrated deck.
- The launcher row now holds New project, Import deck, and Open folder.
- Version 0.8.0; no tag or release.

## v0.9.0 — project library (shipped)

- `storegen projects` lists recent decks with name, path, and last-opened time.
- `--forget <path>` removes one deck; `--clear` removes all; both support `--json`.
- The launcher and CLI share the same atomic `recent.json`.
- Version 0.9.0; no tag or release.

## CI hardening (shipped after v0.8.0)

- Added a Linux CI job on `ubuntu-latest` with Rune's documented Vulkan/windowing packages.
- Runs fmt, clippy, the full test suite, doctor, and a sample render/check/validate on lavapipe.
- Fixed the feature-graphic caption headroom for script fallback fonts; `TEMPLATE_VERSION` is 3.

## v0.10.0 — promo stills (shipped)

- `storegen promo` renders every screenshot slide as a 1920×1080 landscape still.
- Promo frames use the feature-graphic composition and a dedicated preset (`promo-android-1920x1080`, `promo-ios-1920x1080`).
- Output lives under `out/promo/` with its own `manifest.json`; `--check` verifies same-runner determinism.
- Version 0.10.0; no tag or release.

## v0.11.0 — terracotta studio (shipped)

- Storegen Studio, the project library, and Render All share one terracotta-and-cream design system.
- Bundled Newsreader and DM Sans, paper surfaces, clay hairlines, and the 250/320 desktop workspace.
- Render All confirmation with output path, render options, and working open/validate follow-ups.
- Version 0.11.0; no tag or release.

Next: optional Play upload and signed binaries.

## Later

- Optional Play Developer API upload (credentials stay in the app repo/CI secrets).
- Promo frame/video export.
- A full project library beyond the recent-project launcher.
- Signed release binaries and a Homebrew tap, only when the project is ready to support them.

## Explicit non-goals

- A full Figma replacement or freeform vector editor.
- Building app icons from scratch (Storegen composes provided art).
- Managing store listings, descriptions, pricing, or credentials.
- An AGPL or source-available-only core.
- A paid tier in the MVP.

Versioning is semantic. Presets, templates, and the config schema are versioned independently; migrations will ship with the code that needs them.