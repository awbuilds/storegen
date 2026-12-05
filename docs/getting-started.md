# Getting started

Storegen turns a folder of app screenshots, copy, and brand tokens into store-ready marketing assets. This guide gets you from zero to a validated deck.

## Prerequisites

- Rust **1.99.1** with `rustfmt` and `clippy`.
- macOS: Xcode command-line tools. Linux: a Vulkan-capable GPU or software rasterizer. Windows: MSVC build tools.
- No Node, Chromium, or webview.

Rune is pre-release and is pinned to a revision in the workspace `Cargo.toml`. The first build is large; subsequent builds are cached.

## Install

```sh
cargo install --git https://github.com/awbuilds/storegen.git storegen-cli
storegen --version   # storegen 0.11.0
storegen doctor      # GPU, presets, fonts, project health
```

From a checkout, use `cargo build --release -p storegen-cli` and run `./target/release/storegen`.

## Your first deck

```sh
storegen init "My App"
storegen render --project store-assets --verbose
storegen validate --project store-assets --strict
```

`init` writes:

```text
store-assets/
├── project.toml
├── copy/en-US.toml
├── screenshots/android/phone/en-US/home.png
├── screenshots/android/phone/en-US/insights.png
├── frames/
├── templates/
└── out/
```

The placeholder screenshots are synthetic and owned by this project. Replace them with real captures before shipping. The generated `project.toml` is a working three-slide deck. You can also create or import a deck from the Storegen Studio launcher.

## Add a locale

1. Create `copy/de-DE.toml` with the same keys as `en-US.toml`.
2. Add `"de-DE"` to `[platform.android].locales`.
3. Put localized screenshots under `screenshots/android/phone/de-DE/` if they differ, or rely on the default-locale fallback.
4. Render and validate again.

Missing copy falls back through exact tag → language → project default → English. Missing translations are reported by `validate`.

## Render only part of a deck

```sh
storegen render --project store-assets --platform android --device phone
storegen render --project store-assets --locale de-DE
storegen render --project store-assets --only home --only insights
```

## Editor

```sh
storegen edit                  # current deck, or the recent-project launcher
storegen edit --project store-assets
```

Storegen Studio is the native editor: a warm terracotta-and-cream workspace with a recent-project launcher that can also create or import a deck, `storegen projects` for managing that list, platform/device/locale selection, isolated/connected canvas, copy and style controls, drag reorder, duplicate/delete, replace/reveal/clear the resolved screenshot, drops scoped to one or all locales, device capture, a safe-area overlay, last-render compare, a persistent render queue, a clickable validation panel, autosave, undo/redo, and keyboard shortcuts. **All projects** returns to the launcher. Use `-- --snap out.png` to render the editor headlessly for QA.

## Capture from a device

With Android platform-tools installed and an emulator or device connected:

```sh
storegen capture --list
storegen capture --project store-assets --only home --locale en-US
storegen capture --project store-assets --only home --all-locales
```

The command verifies the PNG, writes it atomically, and records the screenshot path in `project.toml` when the slide had none. Use `--serial` to choose between multiple devices, and `--from shot.png` to import an existing image instead of calling adb. Storegen Studio exposes the same action as **Capture device** under the canvas.

## Recent projects

`storegen edit` remembers decks in the user config directory. Manage that list without opening the editor:

```sh
storegen projects
storegen projects --json
storegen projects --forget path/to/store-assets
storegen projects --clear
```

Missing folders are pruned on load. Set `STOREGEN_CONFIG_DIR` to keep the list somewhere else.

## Promo stills

```sh
storegen promo --project store-assets
storegen promo --project store-assets --check
```

Promo stills are 1920×1080 landscape frames built from the feature-graphic composition. They are written under `store-assets/out/promo/<platform>/<device>/<locale>/` with their own manifest. Use `--platform`, `--device`, `--locale`, and `--only` to narrow a run. They are not store screenshot slots and are not part of `storegen validate`.

## Preview

```sh
storegen preview --project store-assets
storegen preview --project store-assets --only home
```

`storegen preview` is a read-only native Rune window. `storegen edit` opens the full editor with a live canvas, copy fields, reordering, autosave, undo/redo, and background render/validate buttons.

## Verify committed output

```sh
storegen render --project store-assets --check
```

This renders into a temporary directory and compares output hashes with `out/manifest.json`. It never rewrites committed outputs when the check fails. Use it in CI on a clean checkout.

## Next

- [Configuration](configuration.md)
- [Templates](templates.md)
- [Presets and output layouts](presets.md)
- [Importing legacy decks](import.md)
- [CI](ci.md)