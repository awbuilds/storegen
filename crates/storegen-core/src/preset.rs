// SPDX-License-Identifier: MIT
//! Versioned store presets. Defaults are embedded so a clean clone works offline;
//! projects can override them with a local `presets/*.toml` directory.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::fsutil;
use crate::model::{AssetKind, ImageFormat, Platform};

pub const ANDROID_PRESETS: &str = include_str!("presets/android.toml");
pub const APPLE_PRESETS: &str = include_str!("presets/apple.toml");
pub const PROMO_PRESETS: &str = include_str!("presets/promo.toml");

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PresetLibrary {
    pub schema: u32,
    pub version: String,
    pub updated: String,
    #[serde(default)]
    pub presets: Vec<Preset>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub platform: Platform,
    pub device: String,
    pub kind: AssetKind,
    pub label: String,
    pub width: u32,
    pub height: u32,
    pub format: ImageFormat,
    pub alpha: bool,
    /// Maximum output bytes; 0 means no Storegen-imposed limit.
    #[serde(default)]
    pub max_bytes: u64,
    #[serde(default)]
    pub min_screenshots: u32,
    #[serde(default)]
    pub max_screenshots: u32,
    /// Folder (screenshots) or file name (feature graphic / icon) inside a store graphics directory.
    pub store_folder: String,
    #[serde(default)]
    pub min_source_width: u32,
    #[serde(default)]
    pub min_source_height: u32,
}

impl Preset {
    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn is_portrait(&self) -> bool {
        self.height >= self.width
    }

    pub fn validate(&self) -> Result<()> {
        if self.width == 0 || self.height == 0 {
            return Err(Error::Preset {
                preset: self.id.clone(),
                message: "width and height must be positive".to_string(),
            });
        }
        if self.width > 8192 || self.height > 8192 {
            return Err(Error::Preset {
                preset: self.id.clone(),
                message: "dimensions exceed the 8192px render limit".to_string(),
            });
        }
        if self.alpha
            && matches!(
                self.kind,
                AssetKind::Screenshot | AssetKind::FeatureGraphic | AssetKind::Promo
            )
        {
            return Err(Error::Preset {
                preset: self.id.clone(),
                message: "screenshots and feature graphics must not have an alpha channel"
                    .to_string(),
            });
        }
        if self.id.is_empty() || self.id.contains('/') || self.id.contains('\\') {
            return Err(Error::Preset {
                preset: self.id.clone(),
                message: "invalid preset id".to_string(),
            });
        }
        if self.min_screenshots > self.max_screenshots {
            return Err(Error::Preset {
                preset: self.id.clone(),
                message: "min_screenshots is greater than max_screenshots".to_string(),
            });
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct Presets {
    pub version: String,
    pub updated: String,
    by_id: BTreeMap<String, Preset>,
}

impl Default for Presets {
    fn default() -> Self {
        Self::builtin().unwrap_or_else(|_| Self {
            version: "unavailable".to_string(),
            updated: "1970-01-01".to_string(),
            by_id: BTreeMap::new(),
        })
    }
}

impl Presets {
    pub fn builtin() -> Result<Self> {
        let mut all = Vec::new();
        let mut version = String::new();
        let mut updated = String::new();
        for text in [ANDROID_PRESETS, APPLE_PRESETS, PROMO_PRESETS] {
            let lib: PresetLibrary = toml::from_str(text).map_err(|source| Error::Parse {
                path: PathBuf::from("<embedded presets>"),
                source: Box::new(source),
            })?;
            if lib.schema != 1 {
                return Err(Error::Config(format!(
                    "unsupported preset schema {}",
                    lib.schema
                )));
            }
            if version.is_empty() {
                version = lib.version.clone();
                updated = lib.updated.clone();
            }
            all.extend(lib.presets);
        }
        Self::from_presets(version, updated, all)
    }

    /// Load embedded defaults plus optional overrides from `<project>/presets`.
    pub fn load(project_root: &Path) -> Result<Self> {
        let mut presets = Self::builtin()?;
        let dir = project_root.join("presets");
        if dir.is_dir() {
            let entries = std::fs::read_dir(&dir).map_err(Error::io_read(&dir))?;
            for entry in entries {
                let entry = entry.map_err(Error::io_read(&dir))?;
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("toml") {
                    continue;
                }
                let text = fsutil::read_to_string(&path)?;
                let lib: PresetLibrary = toml::from_str(&text).map_err(|source| Error::Parse {
                    path: path.clone(),
                    source: Box::new(source),
                })?;
                for preset in lib.presets {
                    preset.validate()?;
                    presets.by_id.insert(preset.id.clone(), preset);
                }
                presets.updated = lib.updated;
                presets.version = format!("{} + custom", presets.version);
            }
        }
        Ok(presets)
    }

    fn from_presets(version: String, updated: String, presets: Vec<Preset>) -> Result<Self> {
        let mut by_id = BTreeMap::new();
        for preset in presets {
            preset.validate()?;
            by_id.insert(preset.id.clone(), preset);
        }
        Ok(Self {
            version,
            updated,
            by_id,
        })
    }

    pub fn get(&self, id: &str) -> Result<&Preset> {
        self.by_id
            .get(id)
            .ok_or_else(|| Error::Invalid(format!("unknown store preset {id:?}")))
    }

    pub fn list(&self) -> impl Iterator<Item = &Preset> {
        self.by_id.values()
    }

    pub fn for_device(&self, platform: Platform, device: &str) -> Result<&Preset> {
        let id = default_preset_id(platform, device).ok_or_else(|| {
            Error::Invalid(format!(
                "device {device:?} has no preset for {}; use a known device or set platform.{}.presets.{}",
                platform.as_str(),
                platform.as_str(),
                device
            ))
        })?;
        self.get(id)
    }

    pub fn resolved_for_device(
        &self,
        platform: Platform,
        device: &str,
        override_id: Option<&str>,
    ) -> Result<&Preset> {
        match override_id {
            Some(id) => self.get(id),
            None => self.for_device(platform, device),
        }
    }

    pub fn age_days(&self) -> Option<i64> {
        let updated = time::Date::parse(
            &self.updated,
            &time::format_description::well_known::Iso8601::DATE,
        )
        .ok()?;
        let now = time::OffsetDateTime::now_utc().date();
        Some((now - updated).whole_days())
    }

    pub fn android_icon(&self) -> Option<&Preset> {
        self.by_id
            .values()
            .find(|p| p.platform == Platform::Android && p.kind == AssetKind::Icon)
    }

    pub fn feature_for(&self, platform: Platform) -> Option<&Preset> {
        self.by_id
            .values()
            .find(|p| p.platform == platform && p.kind == AssetKind::FeatureGraphic)
    }

    pub fn icon_for(&self, platform: Platform) -> Option<&Preset> {
        self.by_id
            .values()
            .find(|p| p.platform == platform && p.kind == AssetKind::Icon)
    }
}

pub fn default_preset_id(platform: Platform, device: &str) -> Option<&'static str> {
    let device = device.trim().to_ascii_lowercase();
    match (platform, device.as_str()) {
        (Platform::Android, "phone") => Some("android-phone-1080x1920"),
        (Platform::Android, "phone-tall") => Some("android-phone-1440x2560"),
        (Platform::Android, "tablet-7") => Some("android-tablet-7-1200x1920"),
        (Platform::Android, "tablet-10") => Some("android-tablet-10-1600x2560"),
        (Platform::Android, "feature-graphic") => Some("android-feature-graphic-1024x500"),
        (Platform::Android, "icon") => Some("android-icon-512x512"),
        (Platform::Ios, "iphone-6.9") => Some("ios-iphone-6.9-1320x2868"),
        (Platform::Ios, "iphone-6.5") => Some("ios-iphone-6.5-1242x2688"),
        (Platform::Ios, "ipad-13") => Some("ios-ipad-13-2064x2752"),
        (Platform::Ios, "feature-graphic") => Some("ios-feature-graphic-1024x500"),
        (Platform::Ios, "icon") => Some("ios-icon-1024x1024"),
        _ => None,
    }
}

pub fn available_devices(platform: Platform) -> &'static [&'static str] {
    match platform {
        Platform::Android => &[
            "phone",
            "phone-tall",
            "tablet-7",
            "tablet-10",
            "feature-graphic",
            "icon",
        ],
        Platform::Ios => &[
            "iphone-6.9",
            "iphone-6.5",
            "ipad-13",
            "feature-graphic",
            "icon",
        ],
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn builtin_presets_are_valid() {
        let presets = Presets::builtin().unwrap();
        assert!(presets.list().count() >= 10);
        assert_eq!(presets.get("android-phone-1080x1920").unwrap().height, 1920);
        assert!(!presets.get("android-phone-1080x1920").unwrap().alpha);
        assert!(presets.get("android-icon-512x512").unwrap().alpha);
    }

    #[test]
    fn unknown_device_reports_an_actionable_error() {
        let presets = Presets::builtin().unwrap();
        let err = presets
            .for_device(Platform::Android, "watch")
            .unwrap_err()
            .to_string();
        assert!(err.contains("watch"));
        assert!(err.contains("presets"));
    }
}
