# Configuration

A Storegen project is a directory containing `project.toml`. All relative paths resolve from that directory. One project represents one app.

## Schema

```toml
schema = 1

[project]
name = "My App"
package = "dev.example.myapp"
output = "out"
output_layout = "gpp"       # generic | gpp | fastlane
default_locale = "en-US"
connected_canvas = false

[brand]
primary = "#0b0f14"
accent = "#39d0ff"
background = "#070b14"
text = "#f7faff"
muted = "#9aa8bc"
font_display = "Inter"
font_body = "Inter"
logo = "brand/logo.png"            # optional
background_image = "brand/bg.png"  # optional

[theme]
dark = true
corner_radius = 36.0
body_scale = 1.0
display_scale = 1.0

[platform.android]
enabled = true
devices = ["phone", "tablet-7"]
locales = ["en-US", "de-DE", "hi-IN"]
output_layout = "gpp"
presets = { phone = "android-phone-1080x1920" }  # optional override

[platform.ios]
enabled = true
devices = ["iphone-6.9"]
locales = ["en-US"]
output_layout = "generic"
```

## Platforms and devices

| Platform | Device aliases |
|---|---|
| `android` | `phone`, `phone-tall`, `tablet-7`, `tablet-10`, `feature-graphic`, `icon` |
| `ios` | `iphone-6.9`, `iphone-6.5`, `ipad-13`, `feature-graphic`, `icon` |

A platform can override the project output layout. `feature-graphic` and `icon` are not screenshot decks; use slides with the matching templates.

Device aliases map to presets. Override one with `[platform.<name>.presets]` if a project needs a different size.

## Slides

```toml
[[slides]]
id = "home"
template = "hero"
screenshot = "screenshots/{platform}/{device}/{locale}/home.png"
headline = "home.headline"
subheadline = "home.subheadline"
label = "home.label"
badge = ""
background = "brand"       # brand | accent | light | dark | #rrggbb | image:path
frame = "android"          # android | iphone | tablet | none
theme = "dark"             # dark | light | auto (project default)
accent = "#39d0ff"
platforms = ["android"]    # optional filters
devices = ["phone"]
locales = ["en-US"]
```

Path placeholders: `{platform}`, `{device}`, `{locale}`, `{slide}`, `{id}`. If a localized file is missing, the default locale is tried. Screenshot slides need an input; text-only slides do not.

Feature grid slides can use `screenshots = ["..."]` for additional images.

## Layout overrides

Legacy decks and precise designs can position the caption and device explicitly. Rectangles are expressed in the source canvas's pixel space and scaled to the target preset.

```toml
[slides.layout]
canvas = [1080, 1920]
caption = { x = 86, y = 110, width = 908, height = 380 }
device = { x = 210, y = 490, width = 660, height = 1345 }
```

`device_secondary` is available for feature-grid slides.

## Copy

Copy lives in `copy/<locale>.toml`. Tables are flattened to dotted keys:

```toml
[home]
headline = "Know what your\nnetwork is doing."
subheadline = "Live latency, jitter, loss, and DNS."
```

A slide value can be a dotted key (`home.headline`) or a literal string (contains whitespace/punctuation). Keys resolve through the locale fallback chain.

## Fonts

Storegen 0.10.0 renders with the Inter faces embedded in Rune, with the operating system's script fallback for languages Inter does not cover. Keep `font_display` and `font_body` set to `Inter`; custom brand font files are not supported yet and validation rejects them rather than silently ignoring the fields.

## Validation rules of thumb

- Use exact preset dimensions; validation fails otherwise.
- Screenshots and feature graphics must be opaque. Icons may keep alpha.
- Play allows at most 8 phone screenshots; presets encode this and related limits.
- Keep headlines short enough to fit the caption box. The renderer reports likely overflow; visual inspection is still required.
- Do not commit brand assets to the public Storegen repository. This config belongs in the app repo under `store-assets/`.