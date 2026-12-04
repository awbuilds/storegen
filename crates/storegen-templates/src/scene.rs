// SPDX-License-Identifier: MIT
//! Resolve a render job into the small amount of state a Rune view needs.

use std::path::{Path, PathBuf};

use image::RgbaImage;
use rune::{Color, Pixels};
use storegen_core::config::Brand;
use storegen_core::error::{Error, Result};
use storegen_core::model::{RenderJob, SlideCopy, SlideLayout, TemplateKind};
use storegen_core::project::Project;

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg: Color,
    pub bg2: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub primary: Color,
    pub frame: Color,
    pub rim: Color,
    pub card: Color,
    pub is_dark: bool,
}

pub struct Scene {
    pub width: f32,
    pub height: f32,
    pub k: f32,
    pub template: TemplateKind,
    pub copy: SlideCopy,
    pub palette: Palette,
    pub background_top: Color,
    pub background_bottom: Color,
    pub label_color: Color,
    pub display_scale: f32,
    pub body_scale: f32,
    pub rtl: bool,
    pub caption_rect: [f32; 4],
    pub device_rect: [f32; 4],
    pub secondary_rect: Option<[f32; 4]>,
    pub screenshot: Option<Pixels>,
    pub secondary: Option<Pixels>,
    pub background_image: Option<Pixels>,
    pub logo: Option<Pixels>,
    pub background_image_style: bool,
    pub app_name: String,
    pub position: usize,
    pub deck_len: usize,
    pub warnings: Vec<String>,
    pub layout: SlideLayout,
    pub frame: String,
}

impl Scene {
    pub fn build(project: &Project, job: &RenderJob) -> Result<Self> {
        let width = job.preset.width as f32;
        let height = job.preset.height as f32;
        let k = (width / 1080.0).clamp(0.65, 2.4);
        let background_style = job.slide.background.trim().to_ascii_lowercase();
        let dark = match background_style.as_str() {
            "light" => false,
            "dark" => true,
            _ => job.slide.dark,
        };
        let palette = palette(&project.config.brand, dark, job.slide.accent);
        let (background_top, background_bottom) = match background_style.as_str() {
            "accent" => (palette.accent.mix(palette.bg, 0.72), palette.bg),
            "light" => (palette.bg2, palette.bg),
            "dark" => (palette.bg2, palette.bg),
            "brand" | "brand-gradient" | "mesh" | "glow" | "" => (palette.bg2, palette.bg),
            other => match rune::color::hex(other) {
                Some(colour) => (colour, colour.mix(Color::BLACK, 0.28)),
                None => (palette.bg2, palette.bg),
            },
        };
        let label_color = if background_style == "accent" {
            palette.text
        } else {
            palette.accent
        };
        let mut warnings = Vec::new();
        let template = job.slide.template;

        let mut caption_rect = job.slide.layout.caption_rect([width, height]);
        let mut device_rect = job
            .slide
            .layout
            .device_rect([width, height], job.preset.is_portrait());
        let mut secondary_rect = job
            .slide
            .layout
            .device_secondary
            .map(|rect| rect.scaled(job.slide.layout.canvas, [width, height]));

        match template {
            TemplateKind::Split | TemplateKind::Tilt => {
                if job.slide.layout.caption.is_none() {
                    caption_rect = [width * 0.075, height * 0.17, width * 0.43, height * 0.58];
                }
                if job.slide.layout.device.is_none() {
                    device_rect = [width * 0.51, height * 0.16, width * 0.43, height * 0.70];
                }
            }
            TemplateKind::TextOnly => {
                if job.slide.layout.caption.is_none() {
                    caption_rect = [width * 0.10, height * 0.18, width * 0.80, height * 0.64];
                }
            }
            TemplateKind::FullBleed => {
                if job.slide.layout.caption.is_none() {
                    caption_rect = [width * 0.08, height * 0.58, width * 0.84, height * 0.34];
                }
            }
            TemplateKind::FeatureGrid => {
                if job.slide.layout.caption.is_none() {
                    caption_rect = [width * 0.08, height * 0.055, width * 0.84, height * 0.20];
                }
                if job.slide.layout.device.is_none() {
                    device_rect = [width * 0.08, height * 0.29, width * 0.42, height * 0.62];
                }
                if secondary_rect.is_none() {
                    secondary_rect =
                        Some([width * 0.50, height * 0.36, width * 0.42, height * 0.62]);
                }
            }
            TemplateKind::FeatureGraphic => {
                if job.slide.layout.caption.is_none() {
                    // Keep the same vertical centre while leaving headroom for
                    // script fallback fonts with slightly taller line metrics.
                    caption_rect = [width * 0.065, height * 0.15, width * 0.57, height * 0.70];
                }
                if job.slide.layout.device.is_none() {
                    device_rect = [width * 0.72, height * 0.16, width * 0.22, height * 0.68];
                }
            }
            TemplateKind::Icon => {
                caption_rect = [0.0, 0.0, width, height];
                device_rect = [width * 0.18, height * 0.18, width * 0.64, height * 0.64];
            }
            TemplateKind::Hero | TemplateKind::ConnectedCanvas => {
                if job.slide.layout.caption.is_none() {
                    caption_rect = [width * 0.08, height * 0.055, width * 0.84, height * 0.25];
                }
                if job.slide.layout.device.is_none() {
                    device_rect = [width * 0.14, height * 0.34, width * 0.72, height * 0.64];
                }
            }
        }

        if job.slide.rtl {
            caption_rect[0] = width - caption_rect[0] - caption_rect[2];
            device_rect[0] = width - device_rect[0] - device_rect[2];
            if let Some(rect) = &mut secondary_rect {
                rect[0] = width - rect[0] - rect[2];
            }
        }

        let mut screenshot = None;
        let mut secondary = None;
        let mut background_image = None;
        let mut logo = None;

        if let Some(path) = job.slide.screenshots.first() {
            let aspect = match template {
                TemplateKind::FullBleed => width / height,
                TemplateKind::FeatureGraphic | TemplateKind::Icon => 1.0,
                _ => {
                    let [_, _, dw, dh] = device_rect;
                    (dw * 0.93) / (dh * 0.955)
                }
            };
            screenshot = Some(load_cropped(path, aspect, job, &mut warnings)?);
        }
        if let Some(path) = job.slide.screenshots.get(1) {
            let [_, _, dw, dh] = secondary_rect.unwrap_or(device_rect);
            secondary = Some(load_cropped(
                path,
                (dw * 0.93) / (dh * 0.955),
                job,
                &mut warnings,
            )?);
        }

        if let Some(path) = background_style.strip_prefix("image:") {
            let full = resolve_project_path(project, path)?;
            background_image = Some(load_cropped(&full, width / height, job, &mut warnings)?);
        } else if let Some(path) = &project.config.brand.background_image
            && (background_style.is_empty()
                || background_style == "brand"
                || background_style == "brand-image")
        {
            let full = resolve_project_path(project, path)?;
            background_image = Some(load_cropped(&full, width / height, job, &mut warnings)?);
        }

        if let Some(path) = &project.config.brand.logo {
            let full = resolve_project_path(project, path)?;
            if full.is_file() {
                let image = load_image(&full, job, &mut warnings)?;
                logo = Some(crop_square(&image));
            }
        }

        let needs_screenshot = matches!(
            template,
            TemplateKind::Hero
                | TemplateKind::Tilt
                | TemplateKind::Split
                | TemplateKind::FullBleed
                | TemplateKind::FeatureGrid
                | TemplateKind::ConnectedCanvas
        );
        if needs_screenshot && screenshot.is_none() {
            return Err(Error::MissingAsset {
                path: job
                    .slide
                    .screenshots
                    .first()
                    .cloned()
                    .unwrap_or_else(|| PathBuf::from("<none>")),
            });
        }

        let (caption_w, caption_h) = (caption_rect[2], caption_rect[3]);
        measure_warnings(
            &job.slide.copy,
            caption_w,
            caption_h,
            k * project.config.theme.display_scale.max(0.1),
            project.config.theme.body_scale.max(0.1),
            &mut warnings,
        );

        let background_image_style = background_image.is_some();
        Ok(Self {
            width,
            height,
            k,
            template,
            copy: job.slide.copy.clone(),
            palette,
            background_top,
            background_bottom,
            label_color,
            display_scale: project.config.theme.display_scale.max(0.1),
            body_scale: project.config.theme.body_scale.max(0.1),
            rtl: job.slide.rtl,
            caption_rect,
            device_rect,
            secondary_rect,
            screenshot,
            secondary,
            background_image,
            logo,
            background_image_style,
            app_name: project.config.project.name.clone(),
            position: job.slide.position,
            deck_len: job.slide.deck_len,
            warnings,
            layout: job.slide.layout.clone(),
            frame: job.slide.frame.clone(),
        })
    }
}

fn palette(brand: &Brand, dark: bool, accent: Option<storegen_core::color::Rgba>) -> Palette {
    let accent = accent.unwrap_or(brand.accent);
    if dark {
        Palette {
            bg: color(brand.background),
            bg2: color(brand.primary).mix(color(brand.background), 0.45),
            text: color(brand.text),
            muted: color(brand.muted),
            accent: color(accent),
            primary: color(brand.primary),
            frame: color(storegen_core::color::Rgba::parse("#080a0e").unwrap_or(brand.background)),
            rim: Color::WHITE.alpha(0.16),
            card: color(brand.text).alpha(0.055),
            is_dark: true,
        }
    } else {
        let light_bg = color(storegen_core::color::Rgba::parse("#f4f7fb").unwrap_or(brand.text));
        Palette {
            bg: light_bg,
            bg2: color(brand.text),
            text: color(brand.primary),
            muted: color(brand.primary).mix(light_bg, 0.45),
            accent: color(accent).mix(color(brand.primary), 0.38),
            primary: color(brand.primary),
            frame: color(storegen_core::color::Rgba::parse("#0b0d12").unwrap_or(brand.primary)),
            rim: color(brand.primary).alpha(0.22),
            card: color(brand.primary).alpha(0.06),
            is_dark: false,
        }
    }
}

pub fn color(value: storegen_core::color::Rgba) -> Color {
    rune::color::hex(&value.to_hex()).unwrap_or(Color::WHITE)
}

fn resolve_project_path(project: &Project, value: &str) -> Result<PathBuf> {
    project.asset_path(value)
}

fn load_image(path: &Path, job: &RenderJob, warnings: &mut Vec<String>) -> Result<RgbaImage> {
    let metadata = std::fs::metadata(path).map_err(|source| Error::Read {
        path: path.to_path_buf(),
        source,
    })?;
    if metadata.len() > 64 * 1024 * 1024 {
        return Err(Error::Image {
            path: path.to_path_buf(),
            message: "input image is larger than 64 MB".to_string(),
        });
    }
    let header = storegen_core::imageinfo::inspect(path)?;
    let pixels = header.width as u64 * header.height as u64;
    if header.width > 12_000 || header.height > 12_000 || pixels > 64_000_000 {
        return Err(Error::Image {
            path: path.to_path_buf(),
            message: format!(
                "image is {}x{}; the maximum is 12000px per side and 64 megapixels",
                header.width, header.height
            ),
        });
    }
    let image = image::open(path).map_err(|source| Error::Image {
        path: path.to_path_buf(),
        message: source.to_string(),
    })?;
    let width = image.width();
    let height = image.height();
    if width == 0 || height == 0 {
        return Err(Error::Image {
            path: path.to_path_buf(),
            message: "image has zero dimensions".to_string(),
        });
    }
    if width > 12_000 || height > 12_000 {
        return Err(Error::Image {
            path: path.to_path_buf(),
            message: format!("image is {width}x{height}; the maximum side is 12000px"),
        });
    }
    if width < job.preset.min_source_width || height < job.preset.min_source_height {
        warnings.push(format!(
            "{} is {}x{}; {} recommends at least {}x{}",
            path.display(),
            width,
            height,
            job.preset.id,
            job.preset.min_source_width,
            job.preset.min_source_height
        ));
    }
    Ok(image.to_rgba8())
}

fn load_cropped(
    path: &Path,
    aspect: f32,
    job: &RenderJob,
    warnings: &mut Vec<String>,
) -> Result<Pixels> {
    let image = load_image(path, job, warnings)?;
    let image = crop_to_aspect(&image, aspect);
    Ok(Pixels::from_rgba(
        image.width(),
        image.height(),
        image.into_raw(),
    ))
}

fn crop_to_aspect(image: &RgbaImage, aspect: f32) -> RgbaImage {
    let width = image.width() as f32;
    let height = image.height() as f32;
    if width <= 0.0 || height <= 0.0 || !aspect.is_finite() || aspect <= 0.0 {
        return image.clone();
    }
    let source_aspect = width / height;
    if (source_aspect - aspect).abs() < 0.001 {
        return image.clone();
    }
    let (crop_w, crop_h) = if source_aspect > aspect {
        ((height * aspect).round().max(1.0) as u32, image.height())
    } else {
        (image.width(), (width / aspect).round().max(1.0) as u32)
    };
    let x = (image.width().saturating_sub(crop_w)) / 2;
    let y = (image.height().saturating_sub(crop_h)) / 2;
    image::imageops::crop_imm(image, x, y, crop_w, crop_h).to_image()
}

fn crop_square(image: &RgbaImage) -> Pixels {
    let image = crop_to_aspect(image, 1.0);
    Pixels::from_rgba(image.width(), image.height(), image.into_raw())
}

fn measure_warnings(
    copy: &SlideCopy,
    width: f32,
    height: f32,
    k: f32,
    body_scale: f32,
    warnings: &mut Vec<String>,
) {
    let headline_size = headline_size(&copy.headline, width, height, k);
    if !copy.headline.trim().is_empty() {
        let style = rune::TextStyle::new(headline_size, 800.0).lh(headline_size * 1.05);
        let (_, measured) = rune::text::measure(&copy.headline, &[], style, Some(width));
        if measured > height * 0.98 {
            warnings.push(format!(
                "headline needs {:.0}px but its box is {:.0}px; reduce copy or allow another line",
                measured, height
            ));
        }
    }
    if !copy.subheadline.trim().is_empty() {
        let size = (30.0 * k * body_scale).max(16.0);
        let style = rune::TextStyle::new(size, 420.0).lh(size * 1.25);
        let (_, measured) = rune::text::measure(&copy.subheadline, &[], style, Some(width));
        if measured > height * 0.45 {
            warnings.push("subheadline takes more than 45% of its caption box".to_string());
        }
    }
}

pub fn headline_size(text: &str, width: f32, height: f32, k: f32) -> f32 {
    let base = (82.0 * k).clamp(28.0, 190.0);
    let lines = text.lines().count().max(1) as f32;
    let longest = text
        .lines()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(1) as f32;
    let by_width = if longest > 0.0 {
        width / (longest * 0.53)
    } else {
        base
    };
    let by_height = height / (lines * 1.10);
    base.min(by_width)
        .min(by_height)
        .max((base * 0.38).max(18.0))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn headline_shrinks_for_long_copy() {
        let short = headline_size("Hi", 900.0, 400.0, 1.0);
        let long = headline_size("A headline that is much much longer", 900.0, 400.0, 1.0);
        assert!(long < short);
        assert!(long >= 18.0);
    }

    #[test]
    fn crop_keeps_the_center() {
        let image = RgbaImage::from_pixel(100, 50, image::Rgba([1, 2, 3, 255]));
        let cropped = crop_to_aspect(&image, 1.0);
        assert_eq!((cropped.width(), cropped.height()), (50, 50));
    }
}
