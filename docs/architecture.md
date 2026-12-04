# Architecture

```text
crates/
├── storegen-core/       config, model, copy, presets, capture, planning, validation, manifest, render orchestration
├── storegen-import/     legacy deck parser and migration report
├── storegen-templates/  Rune scene builder, nine views, offscreen renderer
├── storegen-app/        native Storegen Studio editor + read-only preview
└── storegen-cli/        clap commands, JSON output, panic boundary, doctor
presets/                 versioned preset TOML
examples/sample-app/     synthetic public deck + committed outputs
website/                 static GitHub Pages site
docs/                    guides, architecture, roadmap, handoffs
```

## Render path

1. **Plan** — `Project::plan` expands enabled platforms × devices × locales × slides into `RenderJob`s, resolves copy and screenshot paths, and chooses output paths.
2. **Scene** — `Scene::build` decodes and center-crops images, selects the palette, computes caption/device rectangles, and measures copy for overflow warnings.
3. **Rune runtime** — `Runtime::with_text` lays out the element tree at the exact preset size with `Env::new(dark, 1.0)`. The view draws one settled frame.
4. **Offscreen** — `Gpu::headless`, `Renderer::render_runtime_to_offscreen`, `Offscreen::read` return tightly packed RGBA.
5. **Encode** — the core encoder composites to opaque RGB for screenshots/feature graphics, preserves RGBA for icons, encodes PNG/JPEG, and writes atomically.
6. **Manifest/cache** — BLAKE3 hashes and fingerprints are written to `out/manifest.json` and `.storegen-cache/cache.json`.

## Crash boundary

- Library functions return `Result`; user input is not allowed to panic.
- `RuneRenderer::render` wraps the Rune call in `catch_unwind(AssertUnwindSafe(..))` and converts a panic to `Error::Render`.
- `storegen-app::run_preview` wraps the Rune window entry point.
- `main` installs a short panic hook, catches unwinds, prints a readable error or JSON, and exits nonzero.
- `fsutil::atomic_write` writes a sibling temp file, syncs, and renames.

## Paths and safety

- Project asset reads go through `Project::asset_path`, which rejects absolute paths, parent components, and symlinks that escape the project.
- Output writes go through `output::safe_join`, which rejects parent/root/prefix components and absolute paths.
- Image decoding is bounded by file size (64 MB), side length (12,000 px), and preset input minimums.
- Device capture verifies the PNG/JPEG header first, bounds the capture at 64 MB, writes through `fsutil::atomic_write`, and resolves every destination with `Project::asset_path`.

## Extending

- **New template:** `TemplateKind`, view, importer alias, docs, sample/fixture, visual QA, bump `TEMPLATE_VERSION`.
- **New preset:** TOML in `crates/storegen-core/src/presets/` or a project override, tests, docs, sample path.
- **New command:** clap variant, JSON shape, panic boundary, integration test, README/docs.
- **Capture source:** keep subprocess work in `storegen-core/src/capture.rs`, bound it with a timeout, and test the byte-writing path without adb.
- **Editor:** `storegen-app/src/editor.rs` owns the project state, autosave/undo, background render/validate, and the Rune view. It reuses `Scene`/`templates::build` for live preview and `storegen-core` for persistence. Keep render writes and editor state separate.