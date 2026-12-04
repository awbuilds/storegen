# 2026-12-04 — Windows CI hardening

## What changed

- Added a `windows` job to `.github/workflows/ci.yml` on `windows-latest` (WARP).
- Runs fmt, `cargo check --workspace --all-targets`, clippy with `-D warnings`, and the full workspace test suite.
- Windows clippy found a platform-only `result_large_err` failure: `storegen_core::Error` was larger than 128 bytes on Windows.
- Fixed by boxing the TOML/JSON parse/serialize error sources. `storegen_core::Error` is 56 bytes on macOS, and a unit test enforces the 128-byte ceiling.
- Pinned the macOS `test` job to `macos-15`; `macos-latest` had been queued on runner capacity for over half an hour, while `macos-15` started immediately.
- Documented the Windows job in `docs/ci.md` and `AGENTS.md`; changelog updated.

## Verification

- PR #22: Windows passed in 6m47s, Linux in 5m19s, macOS in 3m38s.
- Windows steps: Install-toolchain, Format, Check, Clippy, and Tests all succeeded.
- Local: fmt, clippy, workspace tests, sample `render --check`, and `validate --strict` pass.
- `storegen_core::Error` size test prints 56 bytes on macOS.

## Current state

- Main after v0.9.0: `a6adb98` (PRs #22 and #23 merged).
- Version: `0.9.0`; no tag or GitHub Release.
- Windows, Linux, and macOS CI are green on main.

## Known gaps

- Windows CI does not run a sample render/validation pass yet; only the headless render test inside the suite.
- Linux remains the only job that renders and validates the sample on lavapipe.
- Promo frames, optional store upload, and signed binaries remain future work.

## Next concrete step

Add a Windows sample render smoke once the text-metric behavior is confirmed stable, or continue with promo-frame/upload work.
