# 2026-12-05 — website and README terracotta theme

## What changed

- Restyled the public site around the app's terracotta-and-cream system: DM Sans body, Newsreader display, paper surfaces, clay hairlines, terracotta buttons, and warm shadows.
- Added the bundled site fonts (`DM-Sans.ttf`, `Newsreader.ttf`) and preloads.
- Rebuilt the logo and favicon in terracotta/cream.
- Regenerated `og.png` at 1200×630 in the new palette.
- Replaced the editor screenshot with the 1280×1057 redesign and added the project-library screenshot to the Studio section.
- Updated README version badge/colors, Studio copy, editor and library screenshots.
- Code panels stay deep espresso for contrast; docs navigation, callouts, tables, and inline code were re-themed.

## Verification

- Local HTTP server: index and docs return 200.
- HTML parser: no unclosed tags on either page.
- Browser screenshots inspected: home hero, Studio section, docs quick start.
- `render --check` / `validate --strict` unchanged at 64 assets and 0 warnings.
- No runtime code changes in this slice.

## Current state

- Branch: `feat/website-terracotta-theme`.
- Version: `0.11.0`; no tag or GitHub Release.
- PR: pending.

## Known gaps

- The site still uses the existing content architecture; this pass is visual, not a rewrite.
- OG image is generated with Pillow locally, not from the Rune renderer.
- Optional Play upload and signed binaries remain future work.
