# Presets and output layouts

Presets encode store pixel sizes and basic rules. They are embedded TOML files in `crates/storegen-core/src/presets/`, versioned and dated. `storegen doctor` reports the preset version and age.

## Bundled presets

| ID | Platform | Size | Format | Alpha |
|---|---|---|---|---|
| `android-phone-1080x1920` | Android | 1080×1920 | PNG/JPEG | no |
| `android-phone-1440x2560` | Android | 1440×2560 | PNG/JPEG | no |
| `android-tablet-7-1200x1920` | Android | 1200×1920 | PNG/JPEG | no |
| `android-tablet-10-1600x2560` | Android | 1600×2560 | PNG/JPEG | no |
| `android-feature-graphic-1024x500` | Android | 1024×500 | PNG/JPEG | no |
| `android-icon-512x512` | Android | 512×512 | PNG | yes |
| `ios-iphone-6.9-1320x2868` | iOS | 1320×2868 | PNG/JPEG | no |
| `ios-iphone-6.5-1242x2688` | iOS | 1242×2688 | PNG/JPEG | no |
| `ios-ipad-13-2064x2752` | iOS | 2064×2752 | PNG/JPEG | no |
| `ios-icon-1024x1024` | iOS | 1024×1024 | PNG | yes |
| `promo-android-1920x1080` | Android | 1920×1080 | PNG | no |
| `promo-ios-1920x1080` | iOS | 1920×1080 | PNG | no |

Each preset also records minimum source dimensions, screenshot count limits, a store folder/file name, and a byte limit. Presets are a convenience; the stores' current published rules remain the source of truth.

## Overrides

Create `presets/<name>.toml` in the project with the same schema. Entries are merged by `id`; a local preset replaces the embedded one. This is useful for new device classes without waiting for a Storegen release.

```toml
schema = 1
version = "2026.12.1-custom"
updated = "2026-12-04"

[[presets]]
id = "android-phone-1080x1920"
platform = "android"
device = "phone"
kind = "screenshot"
label = "Android phone"
width = 1080
height = 1920
format = "png"
alpha = false
max_bytes = 8388608
min_screenshots = 2
max_screenshots = 8
store_folder = "phoneScreenshots"
min_source_width = 320
min_source_height = 568
```

## Output layouts

**generic**

```text
out/android/phone/en-US/01-home.png
out/android/en-US/feature-graphic.png
out/android/icon.png
```

**promo** (separate root and manifest)

```text
out/promo/android/phone/en-US/01-home.png
out/promo/manifest.json
```

**gpp** (set `[project].output` to `src/main/play/listings`)

```text
out/en-US/graphics/phoneScreenshots/01.png
out/en-US/graphics/sevenInchScreenshots/01.png
out/en-US/graphics/tenInchScreenshots/01.png
out/en-US/graphics/featureGraphic.png
out/en-US/graphics/icon.png
out/manifest.json
```

**fastlane** (set `[project].output` to `fastlane/metadata/android`)

```text
out/en-US/images/phoneScreenshots/01.png
out/en-US/images/featureGraphic.png
out/en-US/images/icon.png
```

A per-platform `output_layout` overrides the project layout. Use it to keep Android in GPP and iOS in generic output in the same project.

## Manifest

`out/manifest.json` records each output's path, dimensions, format, byte size, BLAKE3 hash, preset, template, input fingerprint, and renderer warnings. Commit it with the assets for `render --check` and hash-drift validation.