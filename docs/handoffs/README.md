# Handoff notes

Every session that makes progress ends with a dated note here. The note is public: write only about Storegen, not about private apps, unrelated repositories, credentials, or internal strategy.

## Template

```md
# YYYY-MM-DD — short topic

## What changed

- ...

## Verification

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo run -p storegen-cli -- render --project ... --check`
- `cargo run -p storegen-cli -- validate --project ... --strict`
- Visual checks: templates/locales/devices inspected

## Current state

- Branch / PR:
- CI:
- Known gaps:
- Next concrete step:
```

Keep it factual. Link files and PRs rather than pasting giant logs.