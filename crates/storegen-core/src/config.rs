// SPDX-License-Identifier: MIT
//! project.toml schema and load/save helpers.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::color::Rgba;
use crate::error::{Error, Result};
use crate::fsutil;
use crate::locale::Locale;
use crate::model::{Platform, SlideLayout, TemplateKind};

pub const SCHEMA_VERSION: u32 = 1;

fn yes() -> bool {
    true
}

fn default_output() -> String {
    "out".to_string()
}

fn default_locale() -> String {
    "en-US".to_string()
}

fn default_template() -> String {
    "hero".to_string()
}

fn default_dark() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectConfig {
    #[serde(default = "default_schema")]
    pub schema: u32,
    pub project: ProjectMeta,
    #[serde(default)]
    pub brand: Brand,
    #[serde(default)]
    pub theme: ThemeConfig,
    #[serde(default)]
    pub platform: Platforms,
    #[serde(default)]
    pub slides: Vec<SlideConfig>,
    #[serde(default)]
    pub templates: BTreeMap<String, TemplateOverride>,
}

fn default_schema() -> u32 {
    SCHEMA_VERSION
}

impl ProjectConfig {
    pub fn load(path: &Path) -> Result<Self> {
        let text = fsutil::read_to_string(path)?;
        let config: Self = toml::from_str(&text).map_err(|source| Error::Parse {
            path: path.to_path_buf(),
            source: Box::new(source),
        })?;
        config.validate()?;
        Ok(config)
    }

    pub fn from_toml(text: &str) -> Result<Self> {
        let config: Self = toml::from_str(text).map_err(|source| Error::Parse {
            path: PathBuf::from("<memory>"),
            source: Box::new(source),
        })?;
        config.validate()?;
        Ok(config)
    }

    pub fn to_toml(&self) -> Result<String> {
        toml::to_string_pretty(self).map_err(|source| Error::Serialize {
            what: "project.toml".to_string(),
            source: Box::new(source),
        })
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        self.validate()?;
        let text = self.to_toml()?;
        fsutil::atomic_write(path, text.as_bytes())
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema != SCHEMA_VERSION {
            return Err(Error::Config(format!(
                "unsupported project schema {}; this Storegen understands schema {}",
                self.schema, SCHEMA_VERSION
            )));
        }
        if self.project.name.trim().is_empty() {
            return Err(Error::Config("project.name must not be empty".to_string()));
        }
        if !self.brand.font_display.eq_ignore_ascii_case("Inter")
            || !self.brand.font_body.eq_ignore_ascii_case("Inter")
        {
            return Err(Error::Config(
                "Storegen 0.11.0 renders with Inter (embedded in Rune); custom brand fonts are not supported yet"
                    .to_string(),
            ));
        }
        Locale::new(&self.project.default_locale)?;
        if self.project.output.trim().is_empty() {
            return Err(Error::Config(
                "project.output must not be empty".to_string(),
            ));
        }
        if self.slides.is_empty() {
            return Err(Error::Config("project has no [[slides]]".to_string()));
        }
        let mut ids = BTreeSet::new();
        for slide in &self.slides {
            let id = slide.id.trim();
            if id.is_empty() {
                return Err(Error::Config("every slide needs an id".to_string()));
            }
            if !ids.insert(id.to_string()) {
                return Err(Error::Config(format!("duplicate slide id {id:?}")));
            }
            TemplateKind::parse(&slide.template)?;
            if let Some(layout) = &slide.layout
                && (layout.canvas[0] <= 0.0 || layout.canvas[1] <= 0.0)
            {
                return Err(Error::Config(format!(
                    "slide {id:?} layout canvas must be positive"
                )));
            }
        }
        for (platform, cfg) in self.platform.iter() {
            if !cfg.enabled {
                continue;
            }
            if cfg.devices.is_empty() {
                return Err(Error::Config(format!(
                    "platform.{} is enabled but has no devices",
                    platform.as_str()
                )));
            }
            if cfg.locales.is_empty() {
                return Err(Error::Config(format!(
                    "platform.{} is enabled but has no locales",
                    platform.as_str()
                )));
            }
            for locale in &cfg.locales {
                Locale::new(locale)?;
            }
        }
        if self.enabled_platforms().is_empty() {
            return Err(Error::Config(
                "at least one platform must be enabled".to_string(),
            ));
        }
        Ok(())
    }

    pub fn enabled_platforms(&self) -> Vec<(Platform, &PlatformConfig)> {
        let mut out = Vec::new();
        if let Some(cfg) = &self.platform.android
            && cfg.enabled
        {
            out.push((Platform::Android, cfg));
        }
        if let Some(cfg) = &self.platform.ios
            && cfg.enabled
        {
            out.push((Platform::Ios, cfg));
        }
        out
    }

    pub fn slide(&self, id: &str) -> Option<&SlideConfig> {
        self.slides.iter().find(|slide| slide.id == id)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectMeta {
    pub name: String,
    #[serde(default)]
    pub package: String,
    #[serde(default = "default_output")]
    pub output: String,
    #[serde(default)]
    pub output_layout: OutputLayout,
    #[serde(default = "default_locale")]
    pub default_locale: String,
    #[serde(default = "default_generator")]
    pub generator: String,
    #[serde(default)]
    pub connected_canvas: bool,
}

fn default_generator() -> String {
    format!("Storegen {}", env!("CARGO_PKG_VERSION"))
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OutputLayout {
    #[default]
    Generic,
    Gpp,
    Fastlane,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Brand {
    #[serde(default = "default_primary")]
    pub primary: Rgba,
    #[serde(default = "default_accent")]
    pub accent: Rgba,
    #[serde(default = "default_background")]
    pub background: Rgba,
    #[serde(default = "default_text")]
    pub text: Rgba,
    #[serde(default = "default_muted")]
    pub muted: Rgba,
    #[serde(default = "default_font")]
    pub font_display: String,
    #[serde(default = "default_font")]
    pub font_body: String,
    #[serde(default)]
    pub logo: Option<String>,
    #[serde(default)]
    pub background_image: Option<String>,
}

fn default_primary() -> Rgba {
    Rgba::parse("#0b0f14").unwrap_or(Rgba::BLACK)
}
fn default_accent() -> Rgba {
    Rgba::parse("#39d0ff").unwrap_or(Rgba::WHITE)
}
fn default_background() -> Rgba {
    Rgba::parse("#070b14").unwrap_or(Rgba::BLACK)
}
fn default_text() -> Rgba {
    Rgba::parse("#f7faff").unwrap_or(Rgba::WHITE)
}
fn default_muted() -> Rgba {
    Rgba::parse("#9aa8bc").unwrap_or(Rgba::WHITE)
}
fn default_font() -> String {
    "Inter".to_string()
}

impl Default for Brand {
    fn default() -> Self {
        Self {
            primary: default_primary(),
            accent: default_accent(),
            background: default_background(),
            text: default_text(),
            muted: default_muted(),
            font_display: default_font(),
            font_body: default_font(),
            logo: None,
            background_image: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ThemeConfig {
    #[serde(default = "default_dark")]
    pub dark: bool,
    #[serde(default = "default_radius")]
    pub corner_radius: f32,
    #[serde(default = "default_body_scale")]
    pub body_scale: f32,
    #[serde(default = "default_display_scale")]
    pub display_scale: f32,
}

fn default_radius() -> f32 {
    40.0
}
fn default_body_scale() -> f32 {
    1.0
}
fn default_display_scale() -> f32 {
    1.0
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            dark: true,
            corner_radius: 40.0,
            body_scale: 1.0,
            display_scale: 1.0,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Platforms {
    #[serde(default)]
    pub android: Option<PlatformConfig>,
    #[serde(default)]
    pub ios: Option<PlatformConfig>,
}

impl Platforms {
    pub fn get(&self, platform: Platform) -> Option<&PlatformConfig> {
        match platform {
            Platform::Android => self.android.as_ref(),
            Platform::Ios => self.ios.as_ref(),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (Platform, &PlatformConfig)> {
        [
            self.android.as_ref().map(|cfg| (Platform::Android, cfg)),
            self.ios.as_ref().map(|cfg| (Platform::Ios, cfg)),
        ]
        .into_iter()
        .flatten()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlatformConfig {
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub devices: Vec<String>,
    #[serde(default)]
    pub locales: Vec<String>,
    /// Device alias to preset id overrides, e.g. phone = "android-phone-1440x2560".
    #[serde(default)]
    pub presets: BTreeMap<String, String>,
    #[serde(default)]
    pub output: Option<String>,
    /// Per-platform override for the project output layout.
    #[serde(default)]
    pub output_layout: Option<OutputLayout>,
    #[serde(default = "default_template")]
    pub template: String,
}

impl Default for PlatformConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            devices: Vec::new(),
            locales: Vec::new(),
            presets: BTreeMap::new(),
            output: None,
            output_layout: None,
            template: default_template(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SlideConfig {
    pub id: String,
    #[serde(default = "default_template")]
    pub template: String,
    #[serde(default)]
    pub screenshot: Option<String>,
    #[serde(default)]
    pub screenshots: Vec<String>,
    #[serde(default)]
    pub headline: Option<String>,
    #[serde(default)]
    pub subheadline: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub badge: Option<String>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub frame: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub accent: Option<Rgba>,
    #[serde(default)]
    pub inverted: bool,
    #[serde(default)]
    pub platforms: Vec<String>,
    #[serde(default)]
    pub devices: Vec<String>,
    #[serde(default)]
    pub locales: Vec<String>,
    #[serde(default)]
    pub layout: Option<SlideLayout>,
    #[serde(default)]
    pub note: Option<String>,
}

impl SlideConfig {
    pub fn template_kind(&self) -> Result<TemplateKind> {
        TemplateKind::parse(&self.template)
    }

    pub fn matches(&self, platform: Platform, device: &str, locale: &str) -> bool {
        fn matches_filter(filter: &[String], value: &str) -> bool {
            filter.is_empty() || filter.iter().any(|item| item.eq_ignore_ascii_case(value))
        }
        matches_filter(&self.platforms, platform.as_str())
            && matches_filter(&self.devices, device)
            && matches_filter(&self.locales, locale)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TemplateOverride {
    #[serde(default)]
    pub accent: Option<Rgba>,
    #[serde(default)]
    pub headline_scale: Option<f32>,
    #[serde(default)]
    pub body_scale: Option<f32>,
    #[serde(default)]
    pub padding: Option<f32>,
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    const MINIMAL: &str = r##"
[project]
name = "Demo"
[platform.android]
devices = ["phone"]
locales = ["en-US"]
[[slides]]
id = "home"
template = "hero"
screenshot = "screenshots/home.png"
headline = "home.headline"
"##;

    #[test]
    fn parses_minimal_project() {
        let config = ProjectConfig::from_toml(MINIMAL).unwrap();
        assert_eq!(config.project.name, "Demo");
        assert_eq!(config.enabled_platforms().len(), 1);
        assert_eq!(
            config.slides[0].template_kind().unwrap(),
            TemplateKind::Hero
        );
    }

    #[test]
    fn rejects_duplicate_slide_ids() {
        let mut config = ProjectConfig::from_toml(MINIMAL).unwrap();
        config.slides.push(config.slides[0].clone());
        assert!(config.validate().is_err());
    }

    #[test]
    fn rejects_enabled_platform_without_locales() {
        let text = MINIMAL.replace("locales = [\"en-US\"]", "locales = []");
        assert!(ProjectConfig::from_toml(&text).is_err());
    }
}
