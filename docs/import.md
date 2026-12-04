# Importing legacy decks

Storegen can migrate an existing `app-store-screenshots.json` deck so you do not start from a blank project.

```sh
storegen import path/to/app-store-screenshots.json --out store-assets
storegen render --project store-assets --verbose
storegen validate --project store-assets
```

Add `--json` for a machine-readable report and `--force` to replace an existing project.

## What is imported

- Schema v1 and v2 top-level fields (`appName`, `locales`, `locale`, `device`, `connectedCanvas`, `appIcon`).
- `slidesByDevice` decks for Android phone, 7-inch, 10-inch, iPhone, iPad, and feature graphic.
- Layout aliases: `hero`, `device-top`, `device-bottom`, `two-devices`, `no-device`, `full-bleed`, `connected-canvas`, `feature-graphic`, `icon`.
- Localized `headline`, `subheadline`, `label`, and `badge` maps.
- Primary and secondary screenshots.
- `inverted` slides (mapped to the light theme).
- Transform rectangles for caption, device, and secondary device as layout overrides.
- The app icon, copied into the project.
- The connected-canvas flag.

## What is reported, not dropped

The importer prints an **Unmapped fields** section (and includes it in `--json`). It reports:

- unknown top-level or slide fields;
- legacy `themeId` and CSS-specific design hints;
- transform properties such as rotation and z-index that Storegen layout does not represent;
- `crossScreenMockupsByDevice` crops, which are not imported in this version;
- screenshots that could not be found;
- duplicate slide ids (renamed with a suffix and reported).

If a screenshot is missing, the slide is still created with a warning so you can fix the path instead of losing the copy.

## Visual equivalence

The old editor rendered HTML in Chromium. Storegen lays text out with Rune and draws device frames programmatically. Imported decks are designed to be **visually equivalent**, not pixel-identical to the HTML export:

- headlines can wrap differently;
- fonts and spacing differ;
- CSS effects without a template slot are not reproduced;
- transforms are mapped where the template supports rectangles.

Always inspect a migrated deck before uploading. Adjust copy, choose a different template, or add a layout override.

## Screenshot paths

Referenced screenshots are copied into:

```text
screenshots/<platform>/<device>/<locale>/<slide-id>.<ext>
```

If the legacy path contains `{locale}`, every project locale is copied. Otherwise the default locale is copied and the project path uses the `{locale}` placeholder so fallback can find it.

## Handling validation errors

- **Too many screenshots:** Play allows at most 8 phone screenshots. Remove or merge slides.
- **Missing screenshot:** fix the path or add an asset.
- **Missing copy key:** check the locale map; empty maps are not imported as keys.
- **Wrong dimensions:** re-render; validation checks the output, not the source.