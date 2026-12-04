// SPDX-License-Identifier: MIT
//! Rendering orchestration: input fingerprints, atomic output encoding, cache, manifest.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::Brand;
use crate::error::{Error, Result};
use crate::fsutil;
use crate::manifest::{Manifest, ManifestOutput};
use crate::model::{AssetKind, ImageFormat, RenderJob, RenderOutcome};
use crate::output::safe_join;
use crate::project::Project;

/// Version of the built-in template geometry. Bump when a template change should
/// invalidate every cached asset.
pub const TEMPLATE_VERSION: u32 = 3;

pub trait Renderer {
    fn render(&mut self, project: &Project, job: &RenderJob) -> Result<RenderOutcome>;
}

#[derive(Clone, Debug)]
pub struct RenderOptions {
    pub force: bool,
    pub output_root: PathBuf,
    /// Update the incremental cache after a successful render.
    pub update_cache: bool,
    /// Merge rendered entries into the existing manifest instead of replacing it.
    pub merge_manifest: bool,
    /// Namespace for cache keys when several render roots share one project
    /// (for example `promo/`). Empty for the normal render.
    pub cache_prefix: &'static str,
}

#[derive(Clone, Debug)]
pub struct RenderSummary {
    pub manifest: Manifest,
    pub rendered: usize,
    pub skipped: usize,
    pub warnings: Vec<String>,
}

impl Default for RenderSummary {
    fn default() -> Self {
        Self {
            manifest: Manifest::new(""),
            rendered: 0,
            skipped: 0,
            warnings: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct CacheFile {
    #[serde(default)]
    outputs: BTreeMap<String, CacheEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CacheEntry {
    fingerprint: String,
    blake3: String,
    bytes: u64,
    width: u32,
    height: u32,
    format: ImageFormat,
    template: String,
    template_version: u32,
    preset: String,
}

pub fn render_all(
    project: &Project,
    renderer: &mut dyn Renderer,
    jobs: &[RenderJob],
    options: &RenderOptions,
) -> Result<RenderSummary> {
    std::fs::create_dir_all(&options.output_root).map_err(Error::io_write(&options.output_root))?;
    let cache_path = project.root.join(".storegen-cache").join("cache.json");
    let mut cache = load_cache(&cache_path);
    let mut manifest = Manifest::new(&project.config.project.name);
    manifest.presets_version = project.presets.version.clone();
    if options.merge_manifest
        && let Some(existing) = Manifest::load(&options.output_root.join("manifest.json"))?
    {
        manifest.outputs = existing.outputs;
    }
    let mut summary = RenderSummary::default();
    for job in jobs {
        let output_path = safe_join(&options.output_root, &job.output)?;
        let relative = job.output.clone();
        let fingerprint = input_fingerprint(project, job)?;
        let cache_key = format!(
            "{}{}",
            options.cache_prefix,
            job.output.to_string_lossy().replace('\\', "/")
        );
        let cache_matches = !options.force
            && cache.outputs.get(&cache_key).is_some_and(|entry| {
                entry.fingerprint == fingerprint
                    && std::fs::read(&output_path)
                        .map(|bytes| blake3::hash(&bytes).to_hex().to_string() == entry.blake3)
                        .unwrap_or(false)
            });
        if cache_matches && let Some(entry) = cache.outputs.get(&cache_key) {
            tracing::info!(path = %relative.display(), "cached");
            let output = ManifestOutput {
                path: relative,
                platform: job.platform,
                device: job.device.clone(),
                locale: job.locale.as_str().to_string(),
                kind: job.kind,
                slide: job.slide.id.clone(),
                width: entry.width,
                height: entry.height,
                format: entry.format,
                bytes: entry.bytes,
                blake3: entry.blake3.clone(),
                preset: entry.preset.clone(),
                template: entry.template.clone(),
                template_version: entry.template_version,
                input_fingerprint: fingerprint,
                warnings: Vec::new(),
            };
            manifest.outputs.push(output);
            summary.skipped += 1;
            continue;
        }

        tracing::info!(path = %relative.display(), "rendering");
        let outcome = renderer.render(project, job)?;
        if outcome.width == 0 || outcome.height == 0 {
            return Err(Error::Render(format!(
                "renderer returned an empty image for {}",
                job.slide.id
            )));
        }
        if outcome.rgba.len() != outcome.width as usize * outcome.height as usize * 4 {
            return Err(Error::Render(format!(
                "renderer returned {} bytes for a {}x{} image",
                outcome.rgba.len(),
                outcome.width,
                outcome.height
            )));
        }
        if outcome.width != job.preset.width || outcome.height != job.preset.height {
            return Err(Error::Render(format!(
                "{} rendered at {}x{}; preset {} requires {}x{}",
                job.slide.id,
                outcome.width,
                outcome.height,
                job.preset.id,
                job.preset.width,
                job.preset.height
            )));
        }
        let bytes = encode(&outcome, job, &project.config.brand)?;
        fsutil::atomic_write(&output_path, &bytes)?;
        let hash = blake3::hash(&bytes).to_hex().to_string();
        let cache_entry = CacheEntry {
            fingerprint: fingerprint.clone(),
            blake3: hash.clone(),
            bytes: bytes.len() as u64,
            width: outcome.width,
            height: outcome.height,
            format: job.preset.format,
            template: job.slide.template.as_str().to_string(),
            template_version: TEMPLATE_VERSION,
            preset: job.preset.id.clone(),
        };
        if options.update_cache {
            cache.outputs.insert(cache_key, cache_entry);
        }
        manifest.outputs.push(ManifestOutput {
            path: relative,
            platform: job.platform,
            device: job.device.clone(),
            locale: job.locale.as_str().to_string(),
            kind: job.kind,
            slide: job.slide.id.clone(),
            width: outcome.width,
            height: outcome.height,
            format: job.preset.format,
            bytes: bytes.len() as u64,
            blake3: hash,
            preset: job.preset.id.clone(),
            template: job.slide.template.as_str().to_string(),
            template_version: TEMPLATE_VERSION,
            input_fingerprint: fingerprint,
            warnings: outcome.warnings.clone(),
        });
        summary.warnings.extend(outcome.warnings);
        summary.rendered += 1;
    }
    // A merged render may have touched only a subset of paths. Keep the latest
    // entry for each path and preserve every other committed output.
    let mut by_path = BTreeMap::new();
    for output in manifest.outputs {
        by_path.insert(output.path.clone(), output);
    }
    manifest.outputs = by_path.into_values().collect();
    manifest.outputs.sort_by(|a, b| a.path.cmp(&b.path));
    manifest.save(&options.output_root.join("manifest.json"))?;
    if options.update_cache {
        save_cache(&cache_path, &cache)?;
    }
    summary.manifest = manifest;
    Ok(summary)
}

/// Compare a freshly rendered manifest with the one committed before rendering.
pub fn check_manifest(expected: &Manifest, actual: &Manifest) -> Vec<String> {
    let expected = expected.by_path();
    let actual = actual.by_path();
    let mut problems = Vec::new();
    for (path, output) in &expected {
        match actual.get(path) {
            None => problems.push(format!(
                "{} is committed but was not rendered",
                path.display()
            )),
            Some(new) if new.blake3 != output.blake3 => problems.push(format!(
                "{} changed: committed {}, rendered {}",
                path.display(),
                output.blake3,
                new.blake3
            )),
            Some(_) => {}
        }
    }
    for path in actual.keys() {
        if !expected.contains_key(path) {
            problems.push(format!(
                "{} was rendered but is not in the committed manifest",
                path.display()
            ));
        }
    }
    problems
}

/// Verify that the committed files on disk still match their manifest hashes.
pub fn check_committed_files(manifest: &Manifest, output_root: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    for output in &manifest.outputs {
        let path = match safe_join(output_root, &output.path) {
            Ok(path) => path,
            Err(error) => {
                problems.push(format!("{}: {error}", output.path.display()));
                continue;
            }
        };
        match std::fs::read(&path) {
            Ok(bytes) => {
                let hash = blake3::hash(&bytes).to_hex().to_string();
                if hash != output.blake3 {
                    problems.push(format!(
                        "{} is changed on disk; re-render it",
                        output.path.display()
                    ));
                }
            }
            Err(error) => problems.push(format!(
                "{} is missing or unreadable: {error}",
                output.path.display()
            )),
        }
    }
    problems
}

pub fn input_fingerprint(project: &Project, job: &RenderJob) -> Result<String> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"storegen-render-v1\0");
    hasher.update(&TEMPLATE_VERSION.to_le_bytes());
    hasher.update(env!("CARGO_PKG_VERSION").as_bytes());
    hasher.update(job.platform.as_str().as_bytes());
    hasher.update(job.device.as_bytes());
    hasher.update(job.locale.as_str().as_bytes());
    hasher.update(job.preset.id.as_bytes());
    hasher.update(job.slide.template.as_str().as_bytes());
    hasher.update(job.slide.copy.headline.as_bytes());
    hasher.update(job.slide.copy.subheadline.as_bytes());
    hasher.update(job.slide.copy.label.as_bytes());
    hasher.update(job.slide.copy.badge.as_bytes());
    hasher.update(job.slide.background.as_bytes());
    hasher.update(job.slide.frame.as_bytes());
    hasher.update(&[u8::from(job.slide.dark), u8::from(job.slide.rtl)]);
    if let Some(accent) = job.slide.accent {
        hasher.update(&[accent.r, accent.g, accent.b, accent.a]);
    }
    if let Ok(layout) = serde_json::to_vec(&job.slide.layout) {
        hasher.update(&layout);
    }
    hasher.update(brand_fingerprint(&project.config.brand).as_bytes());
    if let Ok(theme) = serde_json::to_vec(&project.config.theme) {
        hasher.update(&theme);
    }
    if let Ok(templates) = serde_json::to_vec(&project.config.templates) {
        hasher.update(&templates);
    }
    if let Ok(meta) = serde_json::to_vec(&project.config.project) {
        hasher.update(&meta);
    }
    for path in &job.slide.screenshots {
        hasher.update(path.to_string_lossy().as_bytes());
        match std::fs::read(path) {
            Ok(bytes) => {
                hasher.update(blake3::hash(&bytes).as_bytes());
            }
            Err(_) => {
                hasher.update(b"<missing>");
            }
        }
    }
    Ok(hasher.finalize().to_hex().to_string())
}

fn brand_fingerprint(brand: &Brand) -> String {
    let mut hasher = blake3::Hasher::new();
    for colour in [
        brand.primary,
        brand.accent,
        brand.background,
        brand.text,
        brand.muted,
    ] {
        hasher.update(&[colour.r, colour.g, colour.b, colour.a]);
    }
    hasher.update(brand.font_display.as_bytes());
    hasher.update(brand.font_body.as_bytes());
    if let Some(logo) = &brand.logo {
        hasher.update(logo.as_bytes());
    }
    if let Some(image) = &brand.background_image {
        hasher.update(image.as_bytes());
    }
    hasher.finalize().to_hex().to_string()
}

pub fn encode(outcome: &RenderOutcome, job: &RenderJob, brand: &Brand) -> Result<Vec<u8>> {
    let expected = channel_count(job.kind, job.preset.alpha);
    let mut rgba = outcome.rgba.clone();
    if expected == 3 {
        composite_over(&mut rgba, brand.background);
    }
    let png = matches!(job.preset.format, ImageFormat::Png);
    let mut out = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut out);
    if png {
        let encoder = image::codecs::png::PngEncoder::new(&mut cursor);
        if expected == 4 {
            let image = image::RgbaImage::from_raw(outcome.width, outcome.height, rgba)
                .ok_or_else(|| Error::Render("raw RGBA buffer had the wrong size".to_string()))?;
            image
                .write_with_encoder(encoder)
                .map_err(|source| Error::Image {
                    path: PathBuf::from("<render>"),
                    message: source.to_string(),
                })?;
        } else {
            let rgb: Vec<u8> = rgba
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect();
            let image = image::RgbImage::from_raw(outcome.width, outcome.height, rgb)
                .ok_or_else(|| Error::Render("raw RGB buffer had the wrong size".to_string()))?;
            image
                .write_with_encoder(encoder)
                .map_err(|source| Error::Image {
                    path: PathBuf::from("<render>"),
                    message: source.to_string(),
                })?;
        }
    } else {
        composite_over(&mut rgba, brand.background);
        let rgb: Vec<u8> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cursor, 92);
        encoder
            .encode(
                &rgb,
                outcome.width,
                outcome.height,
                image::ExtendedColorType::Rgb8,
            )
            .map_err(|source| Error::Image {
                path: PathBuf::from("<render>"),
                message: source.to_string(),
            })?;
    }
    Ok(out)
}

fn channel_count(kind: AssetKind, preset_alpha: bool) -> u8 {
    if preset_alpha && kind == AssetKind::Icon {
        4
    } else {
        3
    }
}

fn composite_over(rgba: &mut [u8], background: crate::color::Rgba) {
    if !rgba.len().is_multiple_of(4) {
        return;
    }
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let alpha = pixel[3] as u32;
        if alpha == 255 {
            pixel[3] = 255;
            continue;
        }
        let inverse = 255 - alpha;
        pixel[0] = ((pixel[0] as u32 * alpha + background.r as u32 * inverse) / 255) as u8;
        pixel[1] = ((pixel[1] as u32 * alpha + background.g as u32 * inverse) / 255) as u8;
        pixel[2] = ((pixel[2] as u32 * alpha + background.b as u32 * inverse) / 255) as u8;
        pixel[3] = 255;
    }
}

fn load_cache(path: &Path) -> CacheFile {
    let Ok(text) = std::fs::read_to_string(path) else {
        return CacheFile::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

fn save_cache(path: &Path, cache: &CacheFile) -> Result<()> {
    let text = serde_json::to_string(cache).map_err(|source| Error::ParseJson {
        path: path.to_path_buf(),
        source: Box::new(source),
    })?;
    fsutil::atomic_write(path, text.as_bytes())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn manifest_check_detects_changed_hash() {
        let mut expected = Manifest::new("Demo");
        let mut actual = Manifest::new("Demo");
        assert!(check_manifest(&expected, &actual).is_empty());
        expected.outputs.push(ManifestOutput {
            path: PathBuf::from("a.png"),
            platform: crate::model::Platform::Android,
            device: "phone".to_string(),
            locale: "en-US".to_string(),
            kind: AssetKind::Screenshot,
            slide: "home".to_string(),
            width: 1,
            height: 1,
            format: ImageFormat::Png,
            bytes: 1,
            blake3: "one".to_string(),
            preset: "p".to_string(),
            template: "hero".to_string(),
            template_version: TEMPLATE_VERSION,
            input_fingerprint: "f".to_string(),
            warnings: Vec::new(),
        });
        assert_eq!(check_manifest(&expected, &actual).len(), 1);
        actual.outputs = expected.outputs.clone();
        assert!(check_manifest(&expected, &actual).is_empty());
    }
}
