// SPDX-License-Identifier: MIT
//! Platform, template, and resolved asset types shared by the renderer and CLI.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::color::Rgba;
use crate::error::{Error, Result};
use crate::locale::Locale;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Android,
    Ios,
}

impl Platform {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Android => "android",
            Self::Ios => "ios",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Android => "Google Play",
            Self::Ios => "App Store",
        }
    }

    pub fn parse(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "android" | "google-play" | "play" => Ok(Self::Android),
            "ios" | "apple" | "app-store" => Ok(Self::Ios),
            other => Err(Error::Invalid(format!(
                "unknown platform {other:?}; expected android or ios"
            ))),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AssetKind {
    Screenshot,
    FeatureGraphic,
    Icon,
    Promo,
}

impl AssetKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Screenshot => "screenshot",
            Self::FeatureGraphic => "feature-graphic",
            Self::Icon => "icon",
            Self::Promo => "promo",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormat {
    Png,
    Jpeg,
}

impl ImageFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TemplateKind {
    Hero,
    Tilt,
    Split,
    FullBleed,
    FeatureGrid,
    TextOnly,
    ConnectedCanvas,
    FeatureGraphic,
    Icon,
}

impl TemplateKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hero => "hero",
            Self::Tilt => "tilt",
            Self::Split => "split",
            Self::FullBleed => "full-bleed",
            Self::FeatureGrid => "feature-grid",
            Self::TextOnly => "text-only",
            Self::ConnectedCanvas => "connected-canvas",
            Self::FeatureGraphic => "feature-graphic",
            Self::Icon => "icon",
        }
    }

    pub fn parse(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "hero" | "device-top" | "device-bottom" => Ok(Self::Hero),
            "tilt" | "tilted" => Ok(Self::Tilt),
            "split" => Ok(Self::Split),
            "full-bleed" | "fullbleed" => Ok(Self::FullBleed),
            "feature-grid" | "grid" | "two-devices" => Ok(Self::FeatureGrid),
            "text-only" | "no-device" => Ok(Self::TextOnly),
            "connected-canvas" | "connected" => Ok(Self::ConnectedCanvas),
            "feature-graphic" => Ok(Self::FeatureGraphic),
            "icon" | "icon-frame" => Ok(Self::Icon),
            other => Err(Error::Invalid(format!(
                "unknown template {other:?}; try hero, tilt, split, full-bleed, feature-grid, text-only, connected-canvas, feature-graphic, or icon"
            ))),
        }
    }

    pub fn asset_kind(self) -> AssetKind {
        match self {
            Self::FeatureGraphic => AssetKind::FeatureGraphic,
            Self::Icon => AssetKind::Icon,
            _ => AssetKind::Screenshot,
        }
    }
}

/// A rectangle in the source deck's pixel coordinate space.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub fn scaled(self, canvas: [f32; 2], target: [f32; 2]) -> [f32; 4] {
        let sx = if canvas[0] > 0.0 {
            target[0] / canvas[0]
        } else {
            1.0
        };
        let sy = if canvas[1] > 0.0 {
            target[1] / canvas[1]
        } else {
            1.0
        };
        [self.x * sx, self.y * sy, self.width * sx, self.height * sy]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlideLayout {
    #[serde(default = "default_canvas")]
    pub canvas: [f32; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<Rect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<Rect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_secondary: Option<Rect>,
}

fn default_canvas() -> [f32; 2] {
    [1080.0, 1920.0]
}

impl Default for SlideLayout {
    fn default() -> Self {
        Self {
            canvas: default_canvas(),
            caption: None,
            device: None,
            device_secondary: None,
        }
    }
}

impl SlideLayout {
    pub fn caption_rect(&self, target: [f32; 2]) -> [f32; 4] {
        self.caption.map_or(
            [
                target[0] * 0.08,
                target[1] * 0.06,
                target[0] * 0.84,
                target[1] * 0.22,
            ],
            |r| r.scaled(self.canvas, target),
        )
    }

    pub fn device_rect(&self, target: [f32; 2], portrait: bool) -> [f32; 4] {
        self.device.map_or_else(
            || {
                if portrait {
                    let w = target[0] * 0.72;
                    let h = w * 2.05;
                    [
                        (target[0] - w) * 0.5,
                        target[1] * 0.32,
                        w,
                        h.min(target[1] * 0.64),
                    ]
                } else {
                    let w = target[0] * 0.58;
                    let h = w * 0.72;
                    [target[0] * 0.06, (target[1] - h) * 0.5, w, h]
                }
            },
            |r| r.scaled(self.canvas, target),
        )
    }
}

#[derive(Clone, Debug, Default)]
pub struct SlideCopy {
    pub headline: String,
    pub subheadline: String,
    pub label: String,
    pub badge: String,
}

#[derive(Clone, Debug)]
pub struct ResolvedSlide {
    pub id: String,
    pub template: TemplateKind,
    pub copy: SlideCopy,
    pub background: String,
    pub frame: String,
    pub accent: Option<Rgba>,
    pub dark: bool,
    pub rtl: bool,
    pub layout: SlideLayout,
    pub screenshots: Vec<PathBuf>,
    /// 1-based position in the deck, used for store output ordering.
    pub position: usize,
    /// Total slides in this deck; used by connected-canvas backgrounds.
    pub deck_len: usize,
}

#[derive(Clone, Debug)]
pub struct RenderJob {
    pub platform: Platform,
    pub device: String,
    pub locale: Locale,
    pub preset: crate::preset::Preset,
    pub kind: AssetKind,
    pub slide: ResolvedSlide,
    /// Output path relative to the selected output root.
    pub output: PathBuf,
    /// Stable identity for cache lookup, before the target path is known.
    pub fingerprint: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct DeckReport {
    pub platform: Platform,
    pub device: String,
    pub locale: String,
    pub screenshot_count: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub jobs: Vec<RenderJob>,
    pub decks: Vec<DeckReport>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct RenderOutcome {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub warnings: Vec<String>,
}
