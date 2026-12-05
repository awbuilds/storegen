# CI

Storegen is designed to run in CI without a browser or a display server. The repository’s own workflow renders and validates `examples/sample-app` on every pull request.

The committed sample `out/manifest.json` is generated on the developer’s macOS reference. GitHub’s macOS runners can use a different OS/GPU stack, so CI does not compare against that manifest directly: it renders a CI-local manifest, then checks that a second render on the same runner is byte-identical. This is the same-platform determinism contract, and it keeps the repository honest without pretending every macOS version rasterizes identically.

## Linux and Windows jobs

The `linux` job runs on `ubuntu-latest` and installs Rune’s documented Linux packages:

```sh
sudo apt-get install -y --no-install-recommends \
  mesa-vulkan-drivers libvulkan1 libxkbcommon-dev libwayland-dev
```

It then runs `cargo fmt`, clippy with `-D warnings`, the full workspace test suite, `storegen doctor`, and a sample render → determinism check → strict validation against a Linux-local output directory. Lavapipe supplies the Vulkan device.

The `windows` job runs on `windows-latest`, which provides WARP for wgpu. It runs fmt, `cargo check --workspace --all-targets`, clippy with `-D warnings`, and the full workspace test suite, including the headless Rune render test.

Image bytes may differ from the macOS reference on either platform. The platform jobs check compilation, tests, and same-runner behavior; they do not compare pixels with the macOS manifest.

## Minimal workflow

```yaml
name: store-assets
on: [pull_request]

permissions:
  contents: read

jobs:
  render:
    runs-on: macos-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with:
          toolchain: 1.99.1
          components: rustfmt, clippy
      - uses: Swatinem/rust-cache@v2
      # Render once, then prove this runner produces the same bytes again.
      - run: cargo run -p storegen-cli -- render --project store-assets --out target/ci-assets --force
      - run: cargo run -p storegen-cli -- render --project store-assets --out target/ci-assets --check
      - run: cargo run -p storegen-cli -- validate --project store-assets --out target/ci-assets --strict
```

The first Rune build is large; caching `target/` matters. On Linux you may need a Vulkan runtime/software adapter for headless rendering. `storegen doctor --json` tells you whether a GPU device is available.

## App repository workflow

Keep the deck in the app repo:

```text
my-app/
├── app/...
└── store-assets/
    ├── project.toml
    ├── copy/
    ├── screenshots/
    └── out/
        └── manifest.json
```

Commit the inputs, outputs, and manifest. In CI:

```sh
storegen render --project store-assets --check
storegen validate --project store-assets --strict
```

`render --check` renders into a temporary directory and compares hashes with the committed `out/manifest.json`. It fails on missing, extra, or changed assets. `validate --strict` fails on warnings too.

## Secrets

Do not put Play service-account JSON, App Store Connect keys, keystores, or signing passwords in the public Storegen repo. Storegen 0.11.0 does not upload to stores. Use `storegen capture --from shot.png` to feed pre-captured screenshots in CI; adb is only needed for interactive capture. Keep upload credentials in the app repository or your CI secret store.

## JSON output

Every command supports `--json`. Errors still exit nonzero:

```sh
storegen validate --project store-assets --strict --json
# {"ok":false,"report":{...}}   exit 1
```

Use the JSON report to annotate a PR or upload an artifact. Logs go to stderr; stdout stays one JSON object.

## Determinism

CI is expected to produce the same bytes as a local run on the same OS/GPU backend. Different runner operating systems or GPU drivers may produce different anti-aliasing. If you need cross-platform checks, keep per-platform manifests and document the difference; do not weaken the in-environment check.