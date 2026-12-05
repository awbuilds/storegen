# Storegen

**Native, deterministic store assets for Google Play and the App Store — without the browser.**

[![CI](https://github.com/awbuilds/storegen/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/awbuilds/storegen/actions/workflows/ci.yml)
[![MIT](https://img.shields.io/badge/license-MIT-b04a2d.svg)](LICENSE)
[![version](https://img.shields.io/badge/version-0.11.0-b04a2d.svg)](CHANGELOG.md)
[![website](https://img.shields.io/badge/website-awbuilds.github.io%2Fstoregen-b04a2d.svg)](https://awbuilds.github.io/storegen/)

Storegen renders screenshots, feature graphics, and icons from one project file. It runs natively on Rust and [Rune](https://github.com/anomalyco/rune), works offline, and is designed to be scripted in CI. No Node, no Chromium, no webview, no telemetry.

<br />

<p align="center">
  <img src="website/assets/gallery/feature-graphic.png" alt="Storegen sample feature graphic" width="100%" />
</p>

<p align="center">
  <img src="website/assets/gallery/home.png" alt="Storegen sample screenshot: hero template" width="24%" />
  <img src="website/assets/gallery/insights.png" alt="Storegen sample screenshot: split template" width="24%" />
  <img src="website/assets/gallery/history.png" alt="Storegen sample screenshot: tilt template" width="24%" />
  <img src="website/assets/gallery/compare.png" alt="Storegen sample screenshot: feature grid" width="24%" />
</p>

## About

Storegen is a small, open-source tool for one repetitive job: turning app screenshots and copy into store-correct marketing assets.

Each app keeps its own `store-assets/` folder with a **project.toml**, localized copy, screenshots, and rendered outputs. The renderer, built-in templates, presets, CLI, and native preview live here. App screenshots, brand files, credentials, and private decks stay in the app repository.

- **One renderer, every app.** Stop copying a Next.js editor into every project.
- **Native.** Rust + Rune, headless GPU rendering, no browser engine.
- **Deterministic.** Fixed fonts, fixed clock, no animation, content hashes in the manifest.
- **Store-correct.** Versioned phone, tablet, feature-graphic, and icon presets with validation.
- **CI-ready.** Human and JSON output, meaningful exit codes, incremental cache, `render --check`.
- **Open source.** MIT. No telemetry. No network calls at runtime.

## Status

**v0.11.0 redesigns Storegen Studio in terracotta and cream.** The editor, project library, and Render All flow now share one warm editorial system: Newsreader and DM Sans, paper surfaces, clay hairlines, and a 1280×1057 desktop workspace. It builds on v0.10.0 promo stills, v0.9.0 project-library management, v0.8.0 import-in-Studio, v0.7.0 create-and-pick, v0.6.0 recent projects, v0.5.0 drag reorder and screenshot tools, v0.4.0 device capture, and the v0.3.0 editor loop, nine built-in templates, validation, GPP/Fastlane/generic output layouts, a native preview, autosave and undo, a synthetic sample app, and CI. See the [roadmap](docs/roadmap.md).

The project is macOS-first. Linux and Windows are supported through Rune’s wgpu backends; the macOS Apple-silicon path is the reference for deterministic output.

## Quick start

Requires Rust **1.99.1** (the pinned Rune toolchain) and Xcode command-line tools on macOS.

```sh
cargo install --git https://github.com/awbuilds/storegen.git storegen-cli

storegen init "My App"
storegen render --project store-assets --verbose
storegen validate --project store-assets --strict
```

`init` writes a working sample deck with owned placeholder art. Replace the screenshots and copy, keep the same layout, and render again.

To verify the public sample from a clean clone:

```sh
git clone https://github.com/awbuilds/storegen.git
cd storegen
cargo run -p storegen-cli -- render --project examples/sample-app/store-assets --out target/sample-check --force
cargo run -p storegen-cli -- validate --project examples/sample-app/store-assets --out target/sample-check --strict
```

The committed sample manifest is the macOS developer reference. On a different OS/GPU stack, render to a local output directory (as above) and validate; `render --check` is intended for the same platform that produced the manifest.

## Storegen Studio

`storegen edit` opens the native editor on the current deck, or a recent-project launcher when the current folder is not a deck. Pass `--project store-assets` to open one directly. Studio uses a terracotta-and-cream editorial workspace with Newsreader and DM Sans: a deck rail with drag reorder, isolated/connected canvas, copy and style inspector, screenshot reveal/replace/clear, scoped drops, device capture, safe-area overlay, last-render compare, persistent render queue, clickable validation panel, autosave/undo, and keyboard shortcuts.

<p align="center">
  <img src="website/assets/gallery/editor.png" alt="Storegen Studio editor in terracotta and cream" width="100%" />
</p>

<p align="center">
  <img src="website/assets/gallery/library.png" alt="Storegen Studio project library" width="100%" />
</p>

The canvas is the same Rune template view used by the CLI. Edits are written atomically to `project.toml` and `copy/<locale>.toml`; render and validate use the same CLI path as the terminal. `storegen edit -- --snap editor.png` renders the editor headlessly for review.

## Capture from a device

With Android platform-tools installed, capture the current emulator or device screen straight into a slide:

```sh
storegen capture --project store-assets --only home --locale en-US
storegen capture --project store-assets --only home --all-locales
storegen capture --list
```

`storegen capture` verifies the PNG, writes it atomically to the slide's `{locale}` path (or creates `screenshots/<platform>/<device>/{locale}/<slide>.png`), and updates `project.toml` when the slide had no screenshot. Use `--from shot.png` to import an existing capture for CI or scripted decks, and `--serial` when more than one device is connected. In Storegen Studio, use **Capture device** under the canvas.

Android capture uses `adb exec-out screencap -p`. For an iOS simulator, capture with `xcrun simctl io booted screenshot shot.png` and pass the file with `--from`.

## Promo stills

Render a 16:9 set for trailers, social posts, and press kits:

```sh
storegen promo --project store-assets
storegen promo --project store-assets --only home --locale en-US
storegen promo --project store-assets --check
```

`storegen promo` uses the feature-graphic composition at 1920×1080 and writes to `out/promo/<platform>/<device>/<locale>/`. It has its own `manifest.json`; `--check` re-renders into a temporary directory and compares hashes. Promo stills are separate from store screenshot slots, so `storegen validate` does not check them.

## Gallery

All images below are generated by Storegen from [`examples/sample-app`](examples/sample-app). The content is synthetic and MIT-licensed; no private app assets are included.

<table>
<tr>
<td><img src="website/assets/gallery/home.png" alt="Hero template" /></td>
<td><img src="website/assets/gallery/insights.png" alt="Split template" /></td>
<td><img src="website/assets/gallery/history.png" alt="Tilt template" /></td>
<td><img src="website/assets/gallery/settings.png" alt="Light theme" /></td>
</tr>
<tr>
<td><img src="website/assets/gallery/compare.png" alt="Feature grid" /></td>
<td><img src="website/assets/gallery/sync.png" alt="Connected canvas" /></td>
<td><img src="website/assets/gallery/iphone-home.png" alt="iPhone preset" /></td>
<td><img src="website/assets/gallery/icon.png" alt="Store icon" /></td>
</tr>
</table>

## What it does

```text
storegen init <app>          scaffold store-assets/
storegen import <json>       migrate a legacy app-store-screenshots.json
storegen capture              capture a screenshot from adb into a slide
storegen capture --list       list connected Android devices
storegen render              render every planned asset
storegen promo               render 1920×1080 landscape promo stills
storegen render --check      verify committed outputs against a fresh render
storegen validate --strict   check dimensions, alpha, counts, copy, hashes
storegen edit                open Storegen Studio (native editor)
storegen projects            list or manage recent projects
storegen preview             open a read-only native Rune window
storegen doctor              GPU, preset, and project health
```

Every command supports `--json`. Exit codes are 0 for success and nonzero for config, render, or validation failure. `render --check` renders into a temporary directory and never rewrites committed outputs when the check fails.

## Project layout

```text
store-assets/
├── project.toml
├── copy/
│   ├── en-US.toml
│   └── de-DE.toml
├── screenshots/
│   ├── android/phone/en-US/...
│   └── ios/iphone-6.9/en-US/...
├── frames/                 # optional overrides
├── templates/              # optional style overrides
└── out/
    ├── en-US/graphics/...  # GPP layout
    └── manifest.json
```

One project per app. A platform declares devices, locales, and an output layout. A slide declares a template, screenshot, copy keys, background, frame, and optional layout rectangles. Screenshot paths support `{platform}`, `{device}`, `{locale}`, `{slide}`, and `{id}`.

## Templates and presets

Nine templates ship in v0.11.0: **Hero**, **Tilt**, **Split**, **Full-bleed**, **Feature grid**, **Text-only**, **Connected canvas**, **Feature graphic**, and **Icon**. Device frames are drawn programmatically; no third-party frame assets are bundled.

Presets are embedded, versioned, and validate exact pixel dimensions, format, alpha rules, file size, and screenshot counts. Bundled sizes include Android phone/tall/7-inch/10-inch, Play feature graphic and icon, iPhone 6.9/6.5, and iPad 13-inch. See [docs/presets.md](docs/presets.md).

Three output layouts are supported:

| Layout | Destination |
|---|---|
| `generic` | `out/<platform>/<device>/<locale>/01-home.png` |
| `gpp` | `out/<locale>/graphics/phoneScreenshots/01.png`, `featureGraphic.png`, `icon.png` |
| `fastlane` | `out/<locale>/images/phoneScreenshots/01.png`, `featureGraphic.png`, `icon.png` |

## Import

```sh
storegen import path/to/app-store-screenshots.json --out store-assets
```

The importer handles legacy schema v1/v2, per-device decks, localized copy, primary/secondary screenshots, connected-canvas flags, app icons, and transform rectangles. Screenshots are copied into the new project. Every field that cannot be represented is reported; nothing is silently dropped.

Imported decks are **visually equivalent**, not pixel-identical to the old HTML export: text is re-laid out by Rune. See [docs/import.md](docs/import.md).

## Determinism and crash safety

- Fixed fonts, fixed clock, no animation, no network, no telemetry.
- Output bytes are hashed with BLAKE3 and recorded in `out/manifest.json`.
- The incremental cache keys on config, copy, brand, preset, layout, template version, and source bytes.
- Same inputs produce byte-identical outputs on the same OS, GPU backend, driver, and Rune revision. Cross-platform differences are documented, not hidden.
- Library code returns `Result` rather than panicking on bad input. The CLI catches unwinds at command and renderer boundaries and exits nonzero with a readable message.

See [docs/determinism.md](docs/determinism.md) and [AGENTS.md](AGENTS.md).

## Build and test

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p storegen-cli -- render --project examples/sample-app/store-assets --check
cargo run -p storegen-cli -- validate --project examples/sample-app/store-assets --strict
```

Rune is pre-release and pinned to a `dev` revision in the workspace `Cargo.toml`. Build-from-source is a first-class install path. `storegen doctor` reports the revision and checks the headless GPU path.

## Documentation

- [Getting started](docs/getting-started.md)
- [Configuration](docs/configuration.md)
- [Templates](docs/templates.md)
- [Presets and output layouts](docs/presets.md)
- [Importing legacy decks](docs/import.md)
- [CI](docs/ci.md)
- [Determinism](docs/determinism.md)
- [Architecture](docs/architecture.md)
- [Roadmap](docs/roadmap.md)
- [Website](https://awbuilds.github.io/storegen/)

## Contributing

Issues and focused pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md). The repository is MIT licensed; contributions are accepted under the same license (inbound = outbound). No CLA or DCO sign-off is required.

`main` is protected: changes land through pull requests and a green CI run. Do not include app screenshots, brand assets, store credentials, or private decks in this repository. Use synthetic fixtures like [`examples/sample-app`](examples/sample-app).

## Security

Storegen performs no network requests and has no telemetry. Report vulnerabilities privately as described in [SECURITY.md](SECURITY.md).

## License

MIT © 2026 awbuilds. Bundled and referenced assets are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).