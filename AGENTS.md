# AGENTS.md — Storegen

This file is the onboarding contract for any agent working in this repository. Read it fully, then read the most recent note in [`docs/handoffs/`](docs/handoffs/) before starting work.

## Project at a glance

- **What:** a native desktop/CLI tool that renders Google Play and App Store marketing assets (screenshots, feature graphics, icons) from one project config.
- **Stack:** Rust 2024, [Rune](https://github.com/anomalyco/rune) for GPU UI/offscreen rendering, `image` for codecs, `serde`/`toml` for config, `blake3` for hashes, `clap` for the CLI.
- **Version:** `0.11.0` across the workspace. Do **not** tag or create a GitHub Release unless the user explicitly asks.
- **Public repo:** <https://github.com/awbuilds/storegen> (MIT).
- **Website:** <https://awbuilds.github.io/storegen/> (GitHub Pages, static files in `website/`).
- **Rune pin:** `c56b9816d8d158be506981168018cf5421a5a4db` (Rust `1.99.1`). Keep every `[patch.crates-io]` entry at the same revision. The workspace enables Rune's `native-file-dialog` feature for the launcher's folder picker.
- **Editor fonts:** Storegen Studio bundles DM Sans and Newsreader (both OFL) for its UI. The template renderer still uses Rune's embedded Inter.
- **Status:** v0.11.0 ships the terracotta-and-cream Storegen Studio redesign across the editor, launcher, and Render All modal. `storegen edit` opens the current deck or the launcher; `storegen preview` is a read-only viewer.

## Non-negotiable hard requirements

### 1. The app must never crash

This is absolute. A bad project, a corrupt image, a missing font, an unwritable folder, a GPU failure, or an internal Rune panic must produce a readable error and a nonzero exit code — not a process crash or a partially written file.

- Library and application code returns `storegen_core::Result<T>` (or a crate-local `Result`) for every fallible operation. Do not call `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, or `unimplemented!` on user-controlled or I/O paths.
- Wrap entry points and untrusted boundaries with `std::panic::catch_unwind(AssertUnwindSafe(...))`: `main`, each renderer call, the preview window, and any future worker/thread. Rune is pre-release and may panic internally; a caught panic must become `Error::Render` with context.
- The CLI installs a panic hook that prints a short location and never dumps a backtrace unless `RUST_BACKTRACE` is set. `main` catches unwinds and exits `ExitCode::FAILURE`.
- Rayon/worker closures must catch panics themselves; an unwinding worker must not take down the batch silently.
- Never use `panic = "abort"`. Writes go through `fsutil::atomic_write`; autosave and config saves must be atomic.
- Validate and bound inputs before decoding: file size, pixel dimensions, image counts, path traversal (`Project::asset_path`, `output::safe_join`). Treat malformed PNG/JPEG/TOML as data errors, not impossible states.
- Clippy is run with `-D warnings`; the workspace denies `unsafe_code` in our crates. If you add a dependency, keep its panics behind a boundary.

### 2. `main` is protected; work through pull requests only

- Never commit directly to `main`, never force-push `main`, never delete it. The branch is protected with PR-only merges, linear history, and admin enforcement.
- Work on a feature branch. Open a PR. Wait for the `ci` workflow to pass. Merge with squash only.
- Required checks are configured after the first successful CI run. If you change the workflow or job name, update the branch protection check name.
- Never bypass protection with admin force-push. If a fix is needed, make another commit on the PR branch.
- The repository uses MIT inbound=outbound contributions. **Do not add DCO, CLA, Co-Authored-By, Authored-By, or AI-attribution trailers.** The default is no trailers. Commit as the repository owner (`Abhijith Warrier <warrierabhijith@gmail.com>`).
- Commit style: `feat:`, `fix:`, `perf:`, `docs:`, `build:`, `test:`, `chore:`. Keep commits logical and reviewable.

### 3. Do not publish private app material

This repo is public. Never commit app screenshots, private copy, brand assets, custom templates from a real app, keystores, service-account JSON, `.env` files, tokens, or store credentials. Use synthetic fixtures such as `examples/sample-app`. The app-specific deck lives in each app repository under `store-assets/`.

- Third-party device frames must be owned or licensed. Storegen’s built-in frames are drawn programmatically.
- Bundle only OFL fonts and owned assets. Keep `THIRD_PARTY_NOTICES.md` and `licenses/` current.
- No telemetry. No network calls at runtime. The website has no analytics or external CDNs.
- Do not add app names from other projects to docs, tests, screenshots, or handoffs.

### 4. Do not tag or release without an explicit request

Version is `0.11.0`. Do not create a git tag, GitHub Release, Homebrew formula, or release workflow run unless asked. The presence of a changelog entry is not permission to release.

### 5. Keep output deterministic

- Fixed fonts, fixed clock, no animation. The renderer draws one settled frame offscreen.
- The `TEMPLATE_VERSION` constant in `storegen-core/src/render.rs` is part of the cache key. **Bump it whenever template geometry, text layout, or paint output changes.** Also bump when changing the encoder in a way that changes bytes.
- The manifest records output hashes. `storegen render --check` renders into a temporary directory and compares hashes; it must not rewrite committed outputs on failure.
- `SOURCE_DATE_EPOCH` may pin the manifest timestamp. Image bytes, not the timestamp, are the reproducibility contract.
- Cross-platform GPU output may differ. Document differences; do not hide them.

## Build, test, and verify

```sh
rustup toolchain install 1.99.1 --component rustfmt,clippy

cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p storegen-cli -- render --project examples/sample-app/store-assets --check
cargo run -p storegen-cli -- validate --project examples/sample-app/store-assets --strict
cargo run -p storegen-cli -- doctor --json
```

Before opening a PR, also render the sample if template code changed:

```sh
cargo run -p storegen-cli -- render --project examples/sample-app/store-assets --force
cargo run -p storegen-cli -- validate --project examples/sample-app/store-assets --strict
```

Commit the regenerated `examples/sample-app/store-assets/out/` and manifest with the template change.

### Rendering QA

Rune is headless by design. Check your own work visually, not only with tests:

```sh
cargo run -p storegen-templates --example render_init
open target/init-render/out/android/phone/en-US/01-home.png
```

Inspect the sample output at multiple themes, locales, devices, and templates. Look for clipped text, overflowing headlines, low-contrast labels, missing glyphs, broken frames, and artifacts. Test at least one RTL locale when touching layout. The `storegen preview` window is useful for a native smoke test, but it is not a test suite.

## Architecture map

```text
crates/
  storegen-core/       config, copy catalog, model, presets, capture, validation, manifest, render orchestration
  storegen-import/     legacy app-store-screenshots.json parser and migration
  storegen-templates/  Rune scene builder, built-in templates, offscreen renderer
  storegen-app/        native Rune editor (Storegen Studio) and read-only preview
  storegen-cli/        clap CLI, JSON output, panic boundary, doctor
presets/               versioned store presets (also embedded in core)
examples/sample-app/   synthetic public deck + committed outputs
website/               static GitHub Pages site
docs/                  user guides, architecture, roadmap, handoffs
```

Key entry points:

- `crates/storegen-cli/src/main.rs` — command parsing, panic hook, exit codes, all CLI flows including `storegen edit`.
- `crates/storegen-app/src/editor.rs` — native Storegen Studio state, autosave/undo, background render/validate, and Rune editor view.
- `crates/storegen-app/src/lib.rs` — read-only preview window.
- `crates/storegen-core/src/project.rs` — project loading, scaffolding, slide resolution, render planning, output paths.
- `crates/storegen-core/src/recent.rs` — per-user recent-project list, dedupe, forget/clear, missing-project pruning, atomic save.
- `crates/storegen-core/src/capture.rs` — adb discovery/capture, image verification, per-locale screenshot writes, project path updates.
- `crates/storegen-core/src/render.rs` — cache keys, atomic output encoding, manifest assembly, `--check` comparison.
- `crates/storegen-core/src/validation.rs` — store constraints and report.
- `crates/storegen-templates/src/scene.rs` — image decoding, crop, palette, layout, text measurement.
- `crates/storegen-templates/src/templates.rs` — the nine Rune views.
- `crates/storegen-templates/src/renderer.rs` — `Gpu::headless`, `Offscreen`, `Runtime`, `Renderer`, panic boundary.
- `presets/android.toml`, `presets/apple.toml`, `presets/promo.toml` — store sizes, limits, and 16:9 promo stills. These are embedded in `storegen-core`; update the TOML and any preset tests.
- `.github/workflows/ci.yml` — macOS `test`, Linux `linux`, and Windows `windows` jobs (fmt, clippy, tests; Linux also renders/validates the sample on lavapipe).
- `.github/workflows/pages.yml` — static site deployment.

## Conventions

- Keep the public surface small. New features should fit the existing config/deck/render/validate pipeline rather than adding a parallel path.
- Do not add a template without updating: `TemplateKind`, the importer’s legacy mapping, the template view, docs, the sample app if appropriate, and a visual check.
- Do not add a preset without validating dimensions, alpha rules, output folder, and the sample/CI path.
- Never silently drop imported fields. Extend `ImportReport.unmapped` and test it.
- Every output write is atomic. Every path crossing user data goes through `safe_join` or `Project::asset_path`.
- Rune API names move between revisions. When upgrading, run the render spike and the full sample before touching templates:
  1. update the `rev` in every dependency and `[patch.crates-io]` entry;
  2. `cargo update -p rune`;
  3. run `cargo test --workspace` and the sample render;
  4. inspect at least Hero, Split, Tilt, Full-bleed, Feature graphic, and Icon output;
  5. update `RUNE_REV` in `storegen-templates/src/lib.rs` and `AGENTS.md`.
- Do not use `unsafe` in our crates. Rune internals are allowed behind its API.
- Website changes: relative URLs only (the site is served at `/storegen/`), no analytics, no external CDNs, keep `prefers-reduced-motion` and keyboard focus behavior. Run a local HTTP server and inspect the page before shipping.

## Documentation and handoff workflow

1. Read this file and the latest `docs/handoffs/` note.
2. Make the change on a feature branch.
3. Run the verify commands above and visually inspect affected renders.
4. Update `README.md`, `docs/`, `CHANGELOG.md`, and the website when user-facing behavior changes.
5. Open a PR with a summary, test evidence, and known gaps.
6. End every session that made progress with a handoff note at `docs/handoffs/YYYY-MM-DD-short-topic.md` using the template in [`docs/handoffs/README.md`](docs/handoffs/README.md).
7. Update this file when architecture, commands, Rune pin, or hard requirements change.

The handoff is public. Do not mention internal/private projects, private app names, credentials, or unrelated repositories. Describe only Storegen’s state and the next concrete steps.