<!-- SPDX-License-Identifier: MIT -->

## Summary

<!-- What changed and why. Link the issue. -->

## Verification

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `storegen render --project examples/sample-app/store-assets --check`
- [ ] `storegen validate --project examples/sample-app/store-assets --strict`
- [ ] Visual QA on affected templates/locales/devices
- [ ] Docs/CHANGELOG/website updated

## Crash-safety and public-repo checklist

- [ ] New fallible paths return `Result`; no `unwrap`/`expect`/`panic!` on user or IO paths.
- [ ] Rune/entry-point/worker boundaries are caught and reported.
- [ ] Paths use `Project::asset_path` / `output::safe_join`.
- [ ] `TEMPLATE_VERSION` bumped if rendered bytes changed.
- [ ] No private app assets, screenshots, brand files, credentials, or unrelated project names.
- [ ] No tags/releases created.
- [ ] No attribution trailers in commits.

## Screenshots (optional)

<!-- Synthetic fixtures only. Drag images here. -->