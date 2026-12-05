# Changelog

All notable changes to Storegen are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses semantic versioning.

## [0.11.0] — 2026-12-05

Terracotta studio redesign.

### Added

- Bundled Newsreader and DM Sans, registered through Rune's app font slots.
- Terracotta-and-cream palette, paper cards, clay hairlines, and a 64px header + 56px toolbar.
- 250px deck rail, 320px inspector cards, and 1280×1057 default window.
- Render All confirmation modal with deck/scene/locale counts, output path, open-folder and validate follow-ups.
- Restyled project library with recent cards, start-a-deck rail, activity, and local-only assurance.
- Website and README now use the same terracotta-and-cream system, bundled Newsreader/DM Sans, new logo/favicon, and refreshed editor/library screenshots.

### Changed

- Workspace version is `0.11.0`.
- The editor preview is 308×552 inside the new workspace shell.
- The app writes "Open" rather than a non-functional folder change in the render modal.

### Known limitations

- The migrated Stitch design was 1280×1057; smaller windows rely on inspector scrolling.
- No Windows sample-render smoke yet.
- Optional Play upload and signed binaries remain future work.

## [0.10.0] — 2026-12-04

Promo stills.

### Added

- `storegen promo` renders every screenshot slide as a 1920×1080 landscape still.
- Promo frames use the feature-graphic composition and dedicated presets: `promo-android-1920x1080` and `promo-ios-1920x1080`.
- Output lives under `out/promo/<platform>/<device>/<locale>/` with its own `manifest.json`.
- `storegen promo --check` re-renders into a temporary directory and compares hashes; `--json` reports the same render summary.
- Filters: `--platform`, `--device`, `--locale`, `--only`, `--out`, `--force`.
- Promo renders use a separate cache namespace, so normal and promo runs do not evict each other.
- Core `Project::plan_promo` and `AssetKind::Promo` with planning tests.

### Changed

- Workspace version is `0.10.0`.

### Known limitations

- Promo stills are for trailers, social posts, and press kits; they are not uploaded as a store screenshot slot.
- Promo frames are not part of `storegen validate`; use `promo --check` and the preset dimensions.
- Optional Play upload and signed binaries remain future work.

## [0.9.0] — 2026-12-04

Project library.

### Added

- `storegen projects` lists recent decks with name, path, and last-opened time.
- `storegen projects --forget <path>` removes one deck.
- `storegen projects --clear` removes every recent deck.
- All three forms support `--json`.
- `RecentProjects::forget` and `clear` with unit tests.

### Changed

- CI now runs a Linux job on `ubuntu-latest` with Rune's documented Vulkan/windowing packages, including fmt, clippy, workspace tests, doctor, and a sample render/check/validate on lavapipe.
- CI now runs a Windows job on `windows-latest` (WARP) with fmt, `cargo check`, clippy, and the workspace test suite.
- The macOS CI job is pinned to `macos-15`.
- Workspace version is `0.9.0`.

### Fixed

- The feature-graphic caption box has headroom for script fallback fonts with taller line metrics, so the Hindi sample no longer warns or fails strict validation on Linux. `TEMPLATE_VERSION` is now 3.
- TOML/JSON error sources are boxed, keeping `storegen_core::Error` compact (56 bytes on macOS) so clippy's `result_large_err` also passes on Windows.

### Known limitations

- The library is a recent-project list, not a folder scanner.
- Promo frames, optional store upload, and signed binaries remain future work.

## [0.8.0] — 2026-12-04

Import in Studio.

### Added

- **Import deck…** in the launcher: pick a legacy `app-store-screenshots.json`, choose an output folder, and the migrated deck opens automatically.
- The import status reports slide count, unmapped fields, and warnings.
- The app now depends on `storegen-import`.

### Changed

- Workspace version is `0.8.0`.

### Known limitations

- Import writes into the chosen folder; it refuses to overwrite an existing `project.toml`.
- Promo frames, optional store upload, and cross-platform CI hardening remain future work.

## [0.7.0] — 2026-12-04

Create and pick.

### Added

- **New project…** in the launcher: name field, native parent-folder picker, and Create action. The new deck is scaffolded and opened immediately.
- **Replace…** in the screenshot inspector opens the native image picker and applies the chosen PNG/JPEG to the selected slide.
- The launcher action row now holds New project and Open folder.

### Changed

- Workspace version is `0.7.0`.

### Known limitations

- New projects use the generated package id `dev.storegen.<slug>`; edit `project.toml` to change it.
- Promo frames, optional store upload, and cross-platform CI hardening remain future work.

## [0.6.0] — 2026-12-04

Recent-project launcher.

### Added

- `storegen edit` no longer requires `--project`; it opens the current deck or a recent-project launcher.
- Project discovery checks the current directory and `./store-assets`.
- The launcher lists recent decks with name and path, plus the current folder when it holds a project.
- **Open folder…** uses the native folder picker to open and remember any deck.
- **All projects** in the deck sidebar returns to the launcher.
- Recent projects persist per user in the platform config directory (`STOREGEN_CONFIG_DIR` overrides it), de-duplicate by canonical path, cap at 12, and prune missing folders.
- `storegen-core` gains `recent` with load/save, remember, and prune tests.

### Changed

- Workspace version is `0.6.0`.

### Known limitations

- Promo frames, optional store upload, and cross-platform CI hardening remain future work.

## [0.5.0] — 2026-12-04

Editor polish.

### Added

- Drag a slide in the deck list to reorder it; the whole gesture is one undo step.
- The inspector shows the resolved screenshot path for the current platform, device, and locale.
- Reveal opens the resolved screenshot in the system file manager; Clear removes the configured path without deleting the asset.
- `Project::resolved_screenshot_path` follows locale fallbacks and validates paths.

### Changed

- Screenshot drops resolve their destination through `Project::asset_path`, so a malformed project path cannot escape the project.
- Workspace version is `0.5.0`.

### Known limitations

- Dragging snaps by row height; long filtered decks may need a second nudge.
- Clearing a screenshot leaves the file on disk by design.
- Promo frames, optional store upload, multi-app library, and cross-platform CI hardening remain future work.

## [0.4.0] — 2026-12-04

Device capture.

### Added

- `storegen capture` captures from a connected Android device through adb, or reads a file with `--from`.
- `--list`, `--serial`, `--platform`, `--device`, `--locale`, `--only`, and `--all-locales` scope the capture.
- Captures create `screenshots/<platform>/<device>/{locale}/<slide>.png` when a slide has no screenshot and update `project.toml` atomically.
- Storegen Studio queues captures from a **Capture device** action under the canvas; the preview refreshes when the queue finishes.
- `storegen doctor` reports adb availability.
- Capture is bounded to 64 MB, verifies the image header, and times out a stuck adb process.

### Changed

- Workspace version is `0.4.0`.
- The editor status bar stays visible at the default window size; the canvas no longer pushes it below the viewport.
- `Project::asset_path` accepts new files under a symlinked project root while still rejecting escapes.
- Render check and doctor JSON failures now emit exactly one JSON object.

### Known limitations

- Capture is Android only; use `--from` with `xcrun simctl io booted screenshot` for an iOS simulator.
- adb must be installed separately (Android platform-tools); Storegen does not bundle it.
- Promo frames, optional store upload, multi-app library, and cross-platform CI hardening remain future work.

## [0.3.0] — 2026-12-04

Editor loop completion.

### Added

- Isolated and connected canvas modes, with a horizontally scrollable neighbor strip.
- Last-render comparison in split view, loaded from the committed output for the selected slide.
- Persistent per-slide render queue in `.storegen-cache/editor-queue.json`, with manifest merging, retry, clear-finished, and running status.
- Clickable validation panel populated from `validate --json`; issues carry their slide id.
- Screenshot drops scoped to the current locale or all locales.
- Cmd/Ctrl+S, Cmd/Ctrl+Z, Shift+Cmd/Ctrl+Z, and Cmd/Ctrl+R.
- `render --merge-manifest` for queue-safe partial renders.
- `Issue.slide` in validation JSON and more resilient one-object JSON errors.

### Changed

- Workspace version is `0.3.0`.
- Editor preview is sized to fit side-by-side comparison at the default window size.
- Validation, doctor, and render-check errors no longer print a second JSON object after a JSON result.

### Known limitations

- Connected mode is a neighbor strip, not a true shared infinite canvas.
- Per-locale drop requires a `{locale}` screenshot path; fixed-path slides use all-locales mode.
- adb capture, store upload, promo frames, multi-app library, and cross-platform CI hardening remain future work.

## [0.2.0] — 2026-12-04

Editor drop and safe-area release.

### Added

- Drop a PNG or JPEG screenshot on the Storegen Studio canvas to replace the selected slide's asset. The file is copied into `screenshots/<platform>/<device>/<locale>/` for every locale on the platform and recorded in `project.toml`.
- Toggleable safe-area overlay on the live editor canvas.
- Editor drop tests and non-image rejection coverage.
- Updated editor screenshot, README, docs, website, and handoff.

### Changed

- Workspace version is `0.2.0`.

### Known limitations

- Dropping a screenshot applies it to all locales for the selected platform/device; per-locale screenshot replacement is still a manual project-file operation.
- Connected/isolated canvas, before/after diff, and a persistent render queue remain deferred.
- Capture from adb and store upload remain deferred.

## [0.1.0] — 2026-12-04

The native editor release.

### Added

- **Storegen Studio**, a native Rune editor available through `storegen edit`.
- Deck sidebar with platform, device, locale selection and a live slide list.
- Live template canvas using the exact CLI template views.
- Inspector for headline, subheadline, label, badge, template, background, and light/dark theme.
- Slide reorder, duplicate, and delete.
- Autosave to `project.toml` and `copy/<locale>.toml` with atomic writes.
- Undo and redo across copy and slide changes.
- Background render-all and validate actions, with the CLI output shown in the editor status bar.
- Refresh preview and open-output actions.
- `--` Rune argument passthrough on `storegen edit` for headless snapshots and tooling.

### Changed

- Workspace version is `0.1.0`.
- `storegen preview` remains the read-only single-slide viewer; the editor is the new default desktop workflow.

### Known limitations

- Drag-and-drop screenshot replacement is not in this release; the project file remains the source of truth for screenshot paths.
- Capture from adb and store upload are still deferred.
- Cross-platform GPU output may differ; macOS Apple silicon is the reference.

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

[0.11.0]: https://github.com/awbuilds/storegen
[0.10.0]: https://github.com/awbuilds/storegen
[0.9.0]: https://github.com/awbuilds/storegen
[0.8.0]: https://github.com/awbuilds/storegen
[0.7.0]: https://github.com/awbuilds/storegen
[0.6.0]: https://github.com/awbuilds/storegen
[0.5.0]: https://github.com/awbuilds/storegen
[0.4.0]: https://github.com/awbuilds/storegen
[0.3.0]: https://github.com/awbuilds/storegen
[0.2.0]: https://github.com/awbuilds/storegen
[0.1.0]: https://github.com/awbuilds/storegen
[0.0.1]: https://github.com/awbuilds/storegen