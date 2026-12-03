# Security policy

## Supported versions

Storegen is pre-1.0. Security fixes target the latest published source state and the `0.0.x` line. Older commits may not receive backports.

## Reporting a vulnerability

Please report privately through GitHub’s **Security advisories** for <https://github.com/awbuilds/storegen> (Security → Report a vulnerability). If that is unavailable, email **awbuilds.support@gmail.com** with `Storegen security` in the subject.

Include:

- a description of the issue and its impact;
- the affected commit/version;
- a minimal reproduction, if possible;
- any proposed fix or mitigation.

Do not open a public issue with a working exploit. We will acknowledge a report as soon as practical, investigate, and coordinate disclosure. This is a best-effort maintainer project with no SLA.

## Design and threat model

Storegen is a local CLI/library. It:

- makes no network requests and has no telemetry at runtime;
- reads local TOML, PNG, and JPEG files;
- writes local output files and a manifest;
- does not store or transmit credentials;
- does not upload to Play Console or App Store Connect.

Relevant attacker-controlled inputs are project files, copy, image files, locale tags, slide IDs, preset overrides, and output paths. Storegen bounds image dimensions and file size, checks output paths against traversal, uses atomic writes, and turns decoder/config failures into errors. Internal panics at Rune boundaries are caught and reported.

Out of scope for this policy: vulnerabilities in the host GPU driver, malicious local users with write access to the user’s project, and issues caused by publishing private assets into this public repository.

## Dependency policy

- Prefer small, maintained crates.
- Keep `Cargo.lock` committed.
- Do not add a dependency that phones home or requires network access at runtime.
- Run `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` before merging.
- License metadata is recorded in `licenses/dependencies.md`; bundled assets are listed in `THIRD_PARTY_NOTICES.md`.