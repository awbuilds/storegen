// SPDX-License-Identifier: MIT
//! Built-in slide templates, drawn with Rune's GPU element tree.

use rune::{Align, Color, Cx, El, Pixels, SurfaceFit, TextStyle, col, el, row, text};
use storegen_core::model::TemplateKind;

use crate::scene::Scene;

pub fn view(s: &Scene, _: &mut Cx<Scene>) -> El {
    build(s)
}

/// Build the element tree without a runtime, for the editor canvas.
pub fn build(s: &Scene) -> El {
    let mut root = el().w_full().h_full().fill(s.palette.bg);
    root = match s.template {
        TemplateKind::ConnectedCanvas => {
            let progress = if s.deck_len > 1 {
                (s.position.saturating_sub(1)) as f32 / (s.deck_len - 1) as f32
            } else {
                0.0
            };
            let top = s.background_top.mix(s.palette.accent, progress * 0.18);
            root.linear_gradient(
                std::f32::consts::PI,
                [
                    (0.0, top),
                    (0.55, s.background_bottom),
                    (1.0, s.background_bottom),
                ],
            )
        }
        _ => root.linear_gradient(
            std::f32::consts::PI,
            [
                (0.0, s.background_top),
                (0.62, s.background_bottom),
                (1.0, s.background_bottom),
            ],
        ),
    };
    if !matches!(s.template, TemplateKind::Icon) {
        root = decorations(root, s);
    }
    if let Some(background) = &s.background_image {
        root = root.child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .pixels_fit(background, SurfaceFit::Fill),
        );
        root = root.child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(s.palette.bg.alpha(0.18)),
        );
    }

    match s.template {
        TemplateKind::Hero | TemplateKind::ConnectedCanvas => {
            let mut root = root.child(device(s, s.screenshot.as_ref(), s.device_rect, 0.0));
            root = root.child(caption(s, s.caption_rect, 3));
            root
        }
        TemplateKind::Tilt => {
            root = root.child(glow(
                s,
                s.device_rect[0] - s.width * 0.06,
                s.device_rect[1] + s.height * 0.05,
                s.device_rect[2] * 1.4,
                s.palette.accent,
                0.28,
            ));
            let mut root = root.child(device(s, s.screenshot.as_ref(), s.device_rect, -0.10));
            root = root.child(caption(s, s.caption_rect, 3));
            root
        }
        TemplateKind::Split => {
            let mut root = root.child(device(s, s.screenshot.as_ref(), s.device_rect, 0.0));
            root = root.child(caption(s, s.caption_rect, 3));
            root
        }
        TemplateKind::FullBleed => full_bleed(root, s),
        TemplateKind::FeatureGrid => {
            let mut root = root.child(caption(s, s.caption_rect, 2));
            root = root.child(device(s, s.screenshot.as_ref(), s.device_rect, -0.035));
            if let (Some(rect), Some(second)) = (s.secondary_rect, s.secondary.as_ref()) {
                root = root.child(device(s, Some(second), rect, 0.045));
            }
            root
        }
        TemplateKind::TextOnly => text_only(root, s),
        TemplateKind::FeatureGraphic => feature_graphic(root, s),
        TemplateKind::Icon => icon(root, s),
    }
}

fn decorations(mut root: El, s: &Scene) -> El {
    let accent = s.palette.accent;
    let white = if s.palette.is_dark {
        Color::WHITE
    } else {
        s.palette.primary
    };
    root = root.child(glow(
        s,
        s.width * 0.58,
        -s.height * 0.18,
        s.width * 0.95,
        accent,
        0.20,
    ));
    root = root.child(glow(
        s,
        -s.width * 0.28,
        s.height * 0.54,
        s.width * 0.85,
        accent,
        0.12,
    ));
    for index in 0..5 {
        let x = s.width * (0.10 + index as f32 * 0.20);
        root = root.child(
            el().absolute(x, 0.0)
                .w(1.0)
                .h_full()
                .fill(white.alpha(0.018)),
        );
    }
    root = root.child(
        el().absolute(0.0, s.height * 0.12)
            .w_full()
            .h(1.0)
            .fill(white.alpha(0.025)),
    );
    root
}

fn glow(s: &Scene, x: f32, y: f32, size: f32, colour: Color, alpha: f32) -> El {
    let _ = s;
    el().absolute(x, y)
        .size(size, size)
        .radius(size * 0.5)
        .radial_gradient(
            [0.5, 0.5],
            [0.5, 0.5],
            [
                (0.0, colour.alpha(alpha)),
                (0.55, colour.alpha(alpha * 0.35)),
                (1.0, colour.alpha(0.0)),
            ],
        )
}

fn caption(s: &Scene, rect: [f32; 4], max_lines: usize) -> El {
    let [x, y, width, height] = rect;
    let align = if s.rtl { Align::End } else { Align::Start };
    let mut column = col()
        .absolute(x, y)
        .w(width)
        .h(height)
        .gap(9.0 * s.k)
        .justify_center();
    column = if s.rtl {
        column.items_end()
    } else {
        column.items_start()
    };

    if !s.copy.label.trim().is_empty() {
        column = column.child(
            text(s.copy.label.to_uppercase())
                .font(TextStyle::new((20.0 * s.k).max(11.0), 700.0))
                .color(s.label_color)
                .w(width)
                .align(align),
        );
    }
    if !s.copy.headline.trim().is_empty() {
        let size =
            crate::scene::headline_size(&s.copy.headline, width, height, s.k * s.display_scale);
        column = column.child(
            text(&s.copy.headline)
                .font(TextStyle::new(size, 800.0).lh(size * 1.04))
                .color(s.palette.text)
                .w(width)
                .max_lines(max_lines)
                .align(align),
        );
    }
    if !s.copy.subheadline.trim().is_empty() {
        let size = (30.0 * s.k * s.body_scale).max(14.0);
        column = column.child(
            text(&s.copy.subheadline)
                .font(TextStyle::new(size, 420.0).lh(size * 1.28))
                .color(s.palette.muted)
                .w(width)
                .max_lines(3)
                .align(align),
        );
    }
    if !s.copy.badge.trim().is_empty() {
        column = column.child(
            row()
                .padding(10.0 * s.k)
                .radius(999.0)
                .fill(s.palette.accent.alpha(0.14))
                .border(1.0, s.palette.accent.alpha(0.45))
                .child(
                    text(&s.copy.badge)
                        .font(TextStyle::new((19.0 * s.k).max(12.0), 650.0))
                        .color(s.palette.accent),
                ),
        );
    }
    column
}

fn device(s: &Scene, pixels: Option<&Pixels>, rect: [f32; 4], tilt: f32) -> El {
    let [x, y, width, height] = rect;
    if s.frame.eq_ignore_ascii_case("none") {
        let mut bare = el()
            .absolute(x, y)
            .w(width)
            .h(height)
            .radius(22.0 * s.k)
            .clip_rounded(22.0 * s.k)
            .fill(Color::BLACK)
            .shadow(24.0 * s.k, 48.0 * s.k, Color::BLACK.alpha(0.35));
        bare = if let Some(pixels) = pixels {
            bare.child(el().w_full().h_full().pixels_fit(pixels, SurfaceFit::Fill))
        } else {
            bare.child(placeholder(s))
        };
        if tilt != 0.0 {
            bare = bare.rotate(tilt);
        }
        return bare;
    }

    let tablet = matches!(s.frame.as_str(), "tablet" | "ipad");
    let iphone = matches!(s.frame.as_str(), "iphone" | "ios");
    let radius = width * if tablet { 0.075 } else { 0.125 };
    let bezel = width * if tablet { 0.045 } else { 0.035 };
    let inner_radius = (radius - bezel).max(2.0);
    let rim = s.palette.rim;
    let mut outer = el()
        .absolute(x, y)
        .w(width)
        .h(height)
        .radius(radius)
        .fill(s.palette.frame)
        .border(1.5, rim)
        .shadow(
            26.0 * s.k,
            58.0 * s.k,
            Color::BLACK.alpha(if s.palette.is_dark { 0.55 } else { 0.28 }),
        );

    let mut screen = el()
        .absolute(bezel, bezel)
        .w(width - bezel * 2.0)
        .h(height - bezel * 2.0)
        .radius(inner_radius)
        .clip_rounded(inner_radius)
        .fill(Color::BLACK);
    screen = if let Some(pixels) = pixels {
        screen.child(el().w_full().h_full().pixels_fit(pixels, SurfaceFit::Fill))
    } else {
        screen.child(placeholder(s))
    };
    screen = screen.child(el().w_full().h_full().linear_gradient(
        0.0,
        [
            (0.0, Color::WHITE.alpha(0.09)),
            (0.32, Color::WHITE.alpha(0.0)),
            (1.0, Color::WHITE.alpha(0.0)),
        ],
    ));
    outer = outer.child(screen);

    if iphone {
        let island_w = (width - bezel * 2.0) * 0.30;
        let island_h = (height - bezel * 2.0) * 0.032;
        outer = outer.child(
            el().absolute(
                bezel + (width - bezel * 2.0 - island_w) * 0.5,
                bezel + (height - bezel * 2.0) * 0.012,
            )
            .w(island_w)
            .h(island_h)
            .radius(island_h * 0.5)
            .fill(Color::BLACK),
        );
    } else if !tablet {
        let hole = (width - bezel * 2.0) * 0.022;
        outer = outer.child(
            el().absolute(
                bezel + (width - bezel * 2.0 - hole) * 0.5,
                bezel + (height - bezel * 2.0) * 0.014,
            )
            .w(hole)
            .h(hole)
            .radius(hole * 0.5)
            .fill(Color::BLACK),
        );
    }

    if !tablet {
        outer = outer.child(
            el().absolute(width - 1.0, height * 0.22)
                .w(2.0)
                .h(height * 0.075)
                .radius(2.0)
                .fill(s.palette.rim),
        );
        outer = outer.child(
            el().absolute(width - 1.0, height * 0.33)
                .w(2.0)
                .h(height * 0.10)
                .radius(2.0)
                .fill(s.palette.rim),
        );
    }

    if tilt != 0.0 {
        outer = outer.rotate(tilt);
    }
    outer
}

fn placeholder(s: &Scene) -> El {
    let initial = s
        .app_name
        .chars()
        .find(|ch| ch.is_alphanumeric())
        .unwrap_or('S')
        .to_uppercase()
        .to_string();
    el().w_full()
        .h_full()
        .linear_gradient(
            std::f32::consts::PI,
            [(0.0, s.palette.primary), (1.0, s.palette.bg)],
        )
        .center()
        .child(
            text(initial)
                .font(TextStyle::new(150.0 * s.k, 800.0))
                .color(s.palette.accent.alpha(0.8)),
        )
}

fn full_bleed(mut root: El, s: &Scene) -> El {
    if let Some(shot) = &s.screenshot {
        root = root.child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .pixels_fit(shot, SurfaceFit::Fill),
        );
    }
    root = root.child(el().absolute(0.0, 0.0).w_full().h_full().linear_gradient(
        std::f32::consts::PI,
        [
            (0.0, s.palette.bg.alpha(0.02)),
            (0.38, s.palette.bg.alpha(0.10)),
            (0.55, s.palette.bg.alpha(0.72)),
            (0.68, s.palette.bg.alpha(0.94)),
            (1.0, s.palette.bg.alpha(1.0)),
        ],
    ));
    root = root.child(caption(s, s.caption_rect, 3));
    root
}

fn text_only(mut root: El, s: &Scene) -> El {
    let [x, y, width, height] = s.caption_rect;
    root = root.child(
        el().absolute(x + width * 0.02, y - s.height * 0.06)
            .w(width * 0.35)
            .h(height * 0.32)
            .child(
                text("“")
                    .font(TextStyle::new(190.0 * s.k, 800.0))
                    .color(s.palette.accent.alpha(0.35)),
            ),
    );
    let mut column = col()
        .absolute(x, y)
        .w(width)
        .h(height)
        .gap(18.0 * s.k)
        .justify_center();
    column = if s.rtl {
        column.items_end()
    } else {
        column.items_start()
    };
    if !s.copy.label.trim().is_empty() {
        column = column.child(
            text(s.copy.label.to_uppercase())
                .font(TextStyle::new((21.0 * s.k).max(11.0), 700.0))
                .color(s.label_color)
                .w(width),
        );
    }
    if !s.copy.headline.trim().is_empty() {
        let size =
            crate::scene::headline_size(&s.copy.headline, width, height, s.k * s.display_scale)
                * 1.06;
        column = column.child(
            text(&s.copy.headline)
                .font(TextStyle::new(size, 800.0).lh(size * 1.04))
                .color(s.palette.text)
                .w(width)
                .max_lines(4),
        );
    }
    if !s.copy.subheadline.trim().is_empty() {
        let size = (32.0 * s.k * s.body_scale).max(15.0);
        column = column.child(
            text(&s.copy.subheadline)
                .font(TextStyle::new(size, 400.0).lh(size * 1.28))
                .color(s.palette.muted)
                .w(width)
                .max_lines(3),
        );
    }
    root = root.child(column);
    root = root.child(
        row()
            .absolute(x, s.height - s.height * 0.18)
            .gap(12.0 * s.k)
            .center_y()
            .child(el().w(34.0 * s.k).h(3.0).radius(2.0).fill(s.palette.accent))
            .child(
                text(&s.app_name)
                    .font(TextStyle::new((21.0 * s.k).max(12.0), 600.0))
                    .color(s.palette.muted),
            ),
    );
    root
}

fn feature_graphic(mut root: El, s: &Scene) -> El {
    let icon_side = (s.height * 0.50).min(s.width * 0.28);
    let icon_x = s.width - icon_side - s.width * 0.075;
    let icon_y = (s.height - icon_side) * 0.5;
    root = root.child(glow(
        s,
        icon_x - icon_side * 0.4,
        icon_y - icon_side * 0.3,
        icon_side * 1.9,
        s.palette.accent,
        0.30,
    ));
    root = root.child(icon_card(
        s,
        s.screenshot.as_ref(),
        [icon_x, icon_y, icon_side, icon_side],
        0.20,
    ));
    root = root.child(caption(s, s.caption_rect, 3));
    root
}

fn icon(mut root: El, s: &Scene) -> El {
    // An app icon is the artwork, not a slide: fill the square. Storefronts
    // apply their own mask, so Storegen does not bake in a rounded card.
    if let Some(pixels) = s.screenshot.as_ref().or(s.logo.as_ref()) {
        return root.child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .pixels_fit(pixels, SurfaceFit::Fill),
        );
    }
    let initial = s
        .app_name
        .chars()
        .find(|ch| ch.is_alphanumeric())
        .unwrap_or('S')
        .to_uppercase()
        .to_string();
    root = root.child(glow(
        s,
        s.width * 0.1,
        s.height * 0.05,
        s.width * 0.9,
        s.palette.accent,
        0.24,
    ));
    root = root.child(
        el().w_full().h_full().center().child(
            text(initial)
                .font(TextStyle::new(s.width * 0.42, 800.0))
                .color(s.palette.accent),
        ),
    );
    root
}

fn icon_card(s: &Scene, pixels: Option<&Pixels>, rect: [f32; 4], radius_factor: f32) -> El {
    let [x, y, width, height] = rect;
    let radius = width.min(height) * radius_factor;
    let mut card = el()
        .absolute(x, y)
        .w(width)
        .h(height)
        .radius(radius)
        .clip_rounded(radius)
        .fill(s.palette.card)
        .border(1.0, s.palette.rim)
        .shadow(24.0 * s.k, 52.0 * s.k, Color::BLACK.alpha(0.28));
    card = if let Some(pixels) = pixels {
        card.child(el().w_full().h_full().pixels_fit(pixels, SurfaceFit::Fit))
    } else {
        let initial = s
            .app_name
            .chars()
            .find(|ch| ch.is_alphanumeric())
            .unwrap_or('S')
            .to_uppercase()
            .to_string();
        card.center().child(
            text(initial)
                .font(TextStyle::new(width * 0.42, 800.0))
                .color(s.palette.accent),
        )
    };
    card
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    // The view functions are exercised through headless golden renders in the
    // renderer tests; this module exists so the crate has a local compile target.
}
