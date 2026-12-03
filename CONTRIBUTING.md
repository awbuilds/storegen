# Contributing to Storegen

Thanks for taking a look. Storegen is a small MIT project with a deliberately narrow surface: one native renderer, one project config, one validation path.

## Before you start

- Read [`AGENTS.md`](AGENTS.md) for the hard engineering rules, especially crash safety and the PR-only workflow.
- For a large change, open an issue first. Small fixes, docs, templates, and preset updates can go straight to a PR.
- By submitting a pull request you agree that your contribution is licensed under the repository’s MIT license (inbound = outbound). There is no CLA and no DCO sign-off requirement.

## Development setup

Prerequisites:

- Rust **1.99.1** with `rustfmt` and `clippy`.
- macOS: Xcode command-line tools. Linux: the usual Rust build dependencies plus a Vulkan-capable GPU or software rasterizer for headless render tests. Windows: MSVC build tools.
- Git. No Node, Chromium, or package manager is required for the tool itself.

```sh
rustup toolchain install 1.99.1 --component rustfmt,clippy
cargo build -p storegen-cli
cargo run -p storegen-cli -- --version
```

Rune is pre-release and pinned to a `dev` revision. The first build is large. Do not upgrade Rune as part of an unrelated change.

## The loop

1. Create a branch from `main` (never commit to `main` directly).
2. Make a focused change.
3. Run the checks:
   ```sh
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   cargo run -p storegen-cli -- render --project examples/sample-app/store-assets --check
   cargo run -p storegen-cli -- validate --project examples/sample-app/store-assets --strict
   ```
4. If you changed templates, presets, copy, or layout, render the sample with `--force`, inspect the images, and commit the refreshed outputs and manifest.
5. Update the docs (`README.md`, `docs/`, website) and `CHANGELOG.md` when behavior changes.
6. Open a PR with a summary, test evidence, and known gaps.

## What belongs in this repository

**Yes:** renderer code, CLI, templates, presets, validation, docs, synthetic sample assets, website, CI.

**No:** real app screenshots, private headlines/copy, brand assets, app-specific templates, store credentials, keystores, service-account JSON, `.env` files, or links to private repositories. Use `examples/sample-app` or a minimal synthetic fixture.

## Asset rules

- Bundle only fonts and frames you own or that are licensed for redistribution. Storegen uses Rune’s embedded Inter (SIL OFL 1.1) and programmatic device frames.
- Update `THIRD_PARTY_NOTICES.md` and `licenses/` when adding a bundled asset or a direct dependency with a non-trivial license.
- Keep sample screenshots small and clearly synthetic. Do not paste a real store listing into a test.

## Code conventions

- Rust 2024; `#![forbid(unsafe_code)]` in our crates.
- Return `Result` for fallible work. No `unwrap`, `expect`, `panic!`, `todo!`, or `unimplemented!` on input/IO paths. See `AGENTS.md`.
- Wrap Rune/FFI/entry-point boundaries with `catch_unwind` and turn panics into readable errors.
- Use `fsutil::atomic_write` for output/config writes. Use `Project::asset_path` or `output::safe_join` for user paths.
- Bump `TEMPLATE_VERSION` when template geometry or rendered bytes change.
- Keep the CLI’s human and `--json` output in sync.
- Commit style: `feat:`, `fix:`, `perf:`, `docs:`, `build:`, `test:`, `chore:`. No attribution trailers.

## Website

The site is static files in `website/` and deploys to GitHub Pages from `main`. Preview locally:

```sh
python3 -m http.server 8080 --directory website
# open http://localhost:8080/
```

Relative URLs only (the site lives at `/storegen/`). No analytics, no external CDNs. Check keyboard focus, mobile menu, light/dark contrast, and `prefers-reduced-motion`.

## Security

Do not open a public issue for a vulnerability. Follow [`SECURITY.md`](SECURITY.md).

## Review

`main` is protected. A PR needs a green `ci` workflow and a squash merge. Reviewers care about correctness, crash safety, deterministic output, public-repo hygiene, and whether the docs match the code.