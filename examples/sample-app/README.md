# Storegen sample app

A complete, synthetic Storegen deck used by the README, the website gallery, and CI. All screenshots are drawn from simple shapes by `tools/generate_sample_assets.py`. Nothing here comes from a private app.

```text
store-assets/
├── project.toml
├── copy/          en-US.toml · de-DE.toml · hi-IN.toml
├── screenshots/   android/phone, android/tablet-7, ios/iphone-6.9
└── out/           committed GPP Android output + generic iOS output
```

- Android: phone + 7-inch tablet, English, German, Hindi, GPP layout.
- iOS: iPhone 6.9-inch, English, generic layout.
- Eight content slides plus a feature graphic and icon.
- Hero, Split, Tilt, Full-bleed, Feature grid, Connected canvas, Text-only, Feature graphic, and Icon templates.

Render and validate:

```sh
cargo run -p storegen-cli -- render --project examples/sample-app/store-assets --out target/sample-check --force
cargo run -p storegen-cli -- validate --project examples/sample-app/store-assets --out target/sample-check --strict
```

Regenerate the input screenshots (optional; deterministic):

```sh
python3 tools/generate_sample_assets.py
cargo run -p storegen-cli -- render --project examples/sample-app/store-assets --force
```

The committed `out/manifest.json` is the golden check used by CI. If you intentionally change a template or the sample copy, re-render and commit the new outputs and manifest with the code change.