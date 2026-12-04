# Determinism and caching

Storegen’s contract is: **same inputs → byte-identical outputs on the same platform, GPU backend, driver, and Rune revision.** It is not a promise of cross-platform pixel identity.

## What is fixed

- Inter is embedded in Rune for native text; missing scripts use the OS fallback chain.
- One static frame is rendered at a fixed virtual time; no animation, hover, or press state.
- Output dimensions come from versioned presets.
- PNG/JPEG encoding is performed by the pinned `image` crate.
- No network, no telemetry, no locale-dependent formatting of machine output.
- `SOURCE_DATE_EPOCH` can pin the manifest timestamp.

## Manifest

`out/manifest.json` records, for each output:

- relative path;
- platform, device, locale, kind, slide id;
- width, height, format, byte size;
- BLAKE3 hash of the encoded file;
- preset id, template name, and template version;
- input fingerprint;
- renderer warnings.

`render --check` renders into a temporary directory and compares the new manifest’s paths and BLAKE3 hashes with the committed one. It returns a nonzero exit code on drift. It never rewrites committed outputs during a failed check.

## Cache

The incremental cache lives at `<project>/.storegen-cache/cache.json` (ignored by `storegen init`). A job is skipped only when:

1. the output file exists;
2. the cached fingerprint matches;
3. the job is not forced.

The fingerprint includes the preset, template, copy, layout, brand, theme, project metadata, source image paths and bytes, and `TEMPLATE_VERSION`. Bump `TEMPLATE_VERSION` whenever a template’s geometry or paint output changes, or the cache can serve stale output.

`--force` ignores the cache. `--check` forces a fresh render and disables cache writes.

## Platform notes

- macOS Apple silicon with Rune’s Metal backend is the reference.
- Windows/Linux use wgpu backends; anti-aliasing and text rasterization can differ.
- The manifest records what was produced; it does not claim cross-platform identity.
- If you commit outputs generated on one platform, run CI on that platform (or regenerate and document the platform-specific manifest). The repository CI renders a CI-local manifest twice and compares it; the committed sample manifest is the developer macOS reference.
- Scripts outside Inter fall back to OS fonts, so line metrics can differ between macOS and Linux. Template caption boxes leave headroom, and `validate --strict` turns an overflow into an error before an asset ships.
- CI runs the macOS `test` job and the Linux `linux` job (Vulkan/lavapipe); neither compares its image bytes with the other platform's manifest.

## Reproducing the sample

```sh
storegen render --project examples/sample-app/store-assets --check
storegen validate --project examples/sample-app/store-assets --strict
```

If the check fails after a template change, re-render with `--force`, inspect the outputs, and commit the new manifest with the code change.