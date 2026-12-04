// SPDX-License-Identifier: MIT
//! Render manifests: the committed record of what was generated and with which inputs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::fsutil;
use crate::model::{AssetKind, ImageFormat, Platform};

pub const MANIFEST_SCHEMA: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub schema: u32,
    pub generator: String,
    pub version: String,
    pub generated_at: Option<String>,
    pub project: String,
    #[serde(default)]
    pub presets_version: String,
    #[serde(default)]
    pub outputs: Vec<ManifestOutput>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ManifestOutput {
    pub path: PathBuf,
    pub platform: Platform,
    pub device: String,
    pub locale: String,
    pub kind: AssetKind,
    pub slide: String,
    pub width: u32,
    pub height: u32,
    pub format: ImageFormat,
    pub bytes: u64,
    pub blake3: String,
    pub preset: String,
    pub template: String,
    #[serde(default)]
    pub template_version: u32,
    pub input_fingerprint: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

impl Manifest {
    pub fn new(project: &str) -> Self {
        Self {
            schema: MANIFEST_SCHEMA,
            generator: format!("Storegen {}", env!("CARGO_PKG_VERSION")),
            version: env!("CARGO_PKG_VERSION").to_string(),
            generated_at: generated_at(),
            project: project.to_string(),
            presets_version: String::new(),
            outputs: Vec::new(),
        }
    }

    pub fn load(path: &Path) -> Result<Option<Self>> {
        if !path.is_file() {
            return Ok(None);
        }
        let text = fsutil::read_to_string(path)?;
        let manifest: Self = serde_json::from_str(&text).map_err(|source| Error::ParseJson {
            path: path.to_path_buf(),
            source: Box::new(source),
        })?;
        if manifest.schema != MANIFEST_SCHEMA {
            return Err(Error::Config(format!(
                "unsupported manifest schema {}; this Storegen understands {}",
                manifest.schema, MANIFEST_SCHEMA
            )));
        }
        Ok(Some(manifest))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(|source| Error::ParseJson {
            path: path.to_path_buf(),
            source: Box::new(source),
        })?;
        fsutil::atomic_write(path, format!("{text}\n").as_bytes())
    }

    pub fn by_path(&self) -> BTreeMap<PathBuf, &ManifestOutput> {
        self.outputs
            .iter()
            .map(|output| (output.path.clone(), output))
            .collect()
    }
}

fn generated_at() -> Option<String> {
    let seconds = std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|value| value.parse::<i64>().ok())
        .and_then(|seconds| time::OffsetDateTime::from_unix_timestamp(seconds).ok());
    let time = seconds.unwrap_or_else(time::OffsetDateTime::now_utc);
    time.format(&time::format_description::well_known::Rfc3339)
        .ok()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn manifest_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("manifest.json");
        let mut manifest = Manifest::new("Demo");
        manifest.outputs.push(ManifestOutput {
            path: PathBuf::from("android/phone/en-US/01-home.png"),
            platform: Platform::Android,
            device: "phone".to_string(),
            locale: "en-US".to_string(),
            kind: AssetKind::Screenshot,
            slide: "home".to_string(),
            width: 1080,
            height: 1920,
            format: ImageFormat::Png,
            bytes: 1234,
            blake3: "abc".to_string(),
            preset: "android-phone-1080x1920".to_string(),
            template: "hero".to_string(),
            template_version: crate::render::TEMPLATE_VERSION,
            input_fingerprint: "def".to_string(),
            warnings: Vec::new(),
        });
        manifest.save(&path).unwrap();
        let loaded = Manifest::load(&path).unwrap().unwrap();
        assert_eq!(loaded.outputs.len(), 1);
        assert_eq!(loaded.outputs[0].width, 1080);
    }
}
