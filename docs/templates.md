# Templates

Storegen 0.10.0 ships nine templates. A template is a composition of slots: background, device frame, screenshot, caption, badge, and decoration. The renderer draws one static frame offscreen with Rune.

| Template | Best for | Inputs |
|---|---|---|
| `hero` | Default deck slide: copy above a large device | screenshot, headline, subheadline, label |
| `tilt` | A more dynamic device with an accent glow | screenshot, copy |
| `split` | Copy beside a device; mirrors for RTL | screenshot, copy |
| `full-bleed` | Screenshot fills the frame; overlay copy | screenshot, copy |
| `feature-grid` | Two screenshots or two devices | primary + secondary screenshot |
| `text-only` | Privacy promise, quote, or feature statement | copy, no screenshot |
| `connected-canvas` | Deck with a continuous background story | screenshot, copy |
| `feature-graphic` | Play feature graphic, 1024×500 | copy, optional icon |
| `icon` | Play icon 512×512 or App Store icon 1024×1024 | icon image, optional |

## Frames and backgrounds

`frame` accepts `android`, `iphone`, `tablet`, `ipad`, `none`, or an inferred value when omitted. Storegen draws the bezel, rim, notch/island, shadow, and reflection itself; no vendor frame artwork is bundled.

`background` accepts:

- `brand` — brand gradient from primary/background;
- `accent` — accent-tinted gradient;
- `light` / `dark`;
- a `#rrggbb` or `#rrggbbaa` colour;
- `image:<path>` — a project-relative image, cropped to the target aspect.

The theme can be `dark`, `light`, or omitted (project default). `inverted = true` flips the slide's theme.

## Text fitting

The renderer picks a display size from the caption width/height and the longest line, then caps it at the template's base size. `max_lines` prevents unbounded text. The scene builder measures the result and emits warnings that are stored in the manifest and surfaced by `storegen validate`.

Auto-shrink is a guardrail, not a design tool. Shorten copy or use a layout override when the warning appears; inspect the rendered PNG.

## Connected canvas

`connected-canvas` uses the slide's position within the deck to shift the background gradient. Set `[project].connected_canvas = true` and use the template on consecutive slides for a continuous story. Each slide is still a separate store asset.

## Adding a template

1. Add a `TemplateKind` variant and its string name.
2. Add the view in `storegen-templates/src/templates.rs`.
3. Update legacy import aliases if the template corresponds to an old layout.
4. Add it to the sample deck or a focused fixture.
5. Render and inspect on phone, tablet, light/dark, and an RTL locale.
6. Update this page, the README, and the website.
7. Bump `TEMPLATE_VERSION`.