// SPDX-License-Identifier: MIT
//! Store-constraint validation and human / JSON reports.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;

use crate::config::SlideConfig;
use crate::copy::is_key;
use crate::error::Result;
use crate::imageinfo;
use crate::manifest::Manifest;
use crate::model::{AssetKind, Plan};
use crate::output::safe_join;
use crate::project::Project;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug, Serialize)]
pub struct Issue {
    pub severity: Severity,
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slide: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ValidationReport {
    pub issues: Vec<Issue>,
    pub checked_assets: usize,
    pub checked_decks: usize,
    pub errors: usize,
    pub warnings: usize,
    pub strict_failed: bool,
}

impl ValidationReport {
    pub fn error(&mut self, code: &'static str, message: impl Into<String>, path: Option<String>) {
        self.errors += 1;
        self.issues.push(Issue {
            severity: Severity::Error,
            code,
            message: message.into(),
            path,
            slide: None,
        });
    }

    pub fn warning(
        &mut self,
        code: &'static str,
        message: impl Into<String>,
        path: Option<String>,
    ) {
        self.warnings += 1;
        self.issues.push(Issue {
            severity: Severity::Warning,
            code,
            message: message.into(),
            path,
            slide: None,
        });
    }

    pub fn finish(mut self, strict: bool) -> Self {
        self.issues.sort_by(|a, b| {
            let rank = |s: Severity| if s == Severity::Error { 0 } else { 1 };
            rank(a.severity)
                .cmp(&rank(b.severity))
                .then_with(|| a.code.cmp(b.code))
                .then_with(|| a.message.cmp(&b.message))
        });
        self.strict_failed = strict && (self.errors > 0 || self.warnings > 0);
        self
    }

    pub fn ok(&self, strict: bool) -> bool {
        self.errors == 0 && (!strict || self.warnings == 0)
    }

    pub fn summary(&self) -> String {
        format!(
            "{} error(s), {} warning(s), {} asset(s), {} deck(s)",
            self.errors, self.warnings, self.checked_assets, self.checked_decks
        )
    }
}

pub fn validate_project(
    project: &Project,
    plan: &Plan,
    output_root: &Path,
    manifest: Option<&Manifest>,
    strict: bool,
) -> Result<ValidationReport> {
    let mut report = ValidationReport::default();
    validate_config(project, &mut report)?;
    validate_copy(project, &mut report)?;
    validate_contrast(project, &mut report);
    validate_decks(project, plan, &mut report)?;
    validate_assets(project, plan, output_root, manifest, &mut report)?;
    validate_duplicates(plan, output_root, manifest, &mut report);
    validate_unused_screenshots(project, plan, &mut report);
    Ok(report.finish(strict))
}

fn validate_config(project: &Project, report: &mut ValidationReport) -> Result<()> {
    let config = &project.config;
    for (platform, platform_config) in config.enabled_platforms() {
        if platform_config.devices.is_empty() {
            report.error(
                "config.devices",
                format!("{} has no devices", platform.display_name()),
                None,
            );
        }
        if platform_config.locales.is_empty() {
            report.error(
                "config.locales",
                format!("{} has no locales", platform.display_name()),
                None,
            );
        }
        for device in &platform_config.devices {
            if project.presets.for_device(platform, device).is_err() {
                report.error(
                    "preset.unknown",
                    format!("{} device {device:?} has no preset", platform.as_str()),
                    None,
                );
            }
        }
    }
    for slide in &config.slides {
        if slide.id.trim().is_empty() {
            report.error("slide.id", "slide has an empty id", None);
        }
        if slide.template_kind().is_err() {
            report.error(
                "slide.template",
                format!("slide {:?} has an unknown template", slide.id),
                None,
            );
        }
        if slide.template_kind().is_ok_and(|kind| {
            kind.asset_kind() == AssetKind::Screenshot
                && kind != crate::model::TemplateKind::TextOnly
        }) && slide.screenshot.is_none()
            && slide.screenshots.is_empty()
        {
            report.error(
                "slide.screenshot",
                format!("screenshot slide {:?} has no screenshot", slide.id),
                None,
            );
        }
    }
    Ok(())
}

fn validate_copy(project: &Project, report: &mut ValidationReport) -> Result<()> {
    let default = project.default_locale()?;
    for (_, config) in project.config.enabled_platforms() {
        for locale_tag in &config.locales {
            let locale = crate::locale::Locale::new(locale_tag)?;
            if !project.copy.contains_locale(&locale) {
                report.warning(
                    "copy.locale_missing",
                    format!(
                        "no copy/{}.toml; values fall back to {}",
                        locale.as_str(),
                        default.as_str()
                    ),
                    Some(format!("copy/{}.toml", locale.as_str())),
                );
            }
        }
    }
    for slide in &project.config.slides {
        let issue_start = report.issues.len();
        for (field, value) in slide_copy_fields(slide) {
            let Some(value) = value else { continue };
            if !is_key(value) {
                continue;
            }
            let mut missing_for = Vec::new();
            for (_, config) in project.config.enabled_platforms() {
                for locale_tag in &config.locales {
                    if let Ok(locale) = crate::locale::Locale::new(locale_tag)
                        && !project.copy.has_key(&locale, value)
                    {
                        missing_for.push(locale.as_str().to_string());
                    }
                }
            }
            missing_for.sort();
            missing_for.dedup();
            if !missing_for.is_empty() {
                report.error(
                    "copy.key_missing",
                    format!(
                        "slide {:?} {field} key {value:?} is missing for {}",
                        slide.id,
                        missing_for.join(", ")
                    ),
                    None,
                );
            }
        }
        for (field, value) in slide_copy_fields(slide) {
            let Some(value) = value else { continue };
            if !is_key(value) {
                continue;
            }
            let Some(source) = project.copy.lookup(&default, value) else {
                continue;
            };
            let source_len = source.chars().count();
            if source_len == 0 {
                continue;
            }
            for (_, config) in project.config.enabled_platforms() {
                for locale_tag in &config.locales {
                    let Ok(locale) = crate::locale::Locale::new(locale_tag) else {
                        continue;
                    };
                    if locale.as_str() == default.as_str() {
                        continue;
                    }
                    let Some(target) = project.copy.lookup(&locale, value) else {
                        continue;
                    };
                    let target_len = target.chars().count();
                    if target_len as f32 > source_len as f32 * 1.4 {
                        report.warning(
                            "copy.long_translation",
                            format!(
                                "slide {:?} {field} is {}% longer in {} than {}",
                                slide.id,
                                ((target_len as f32 / source_len as f32 - 1.0) * 100.0).round(),
                                locale.as_str(),
                                default.as_str()
                            ),
                            None,
                        );
                    }
                }
            }
        }
        for issue in &mut report.issues[issue_start..] {
            if issue.slide.is_none() {
                issue.slide = Some(slide.id.clone());
            }
        }
    }
    Ok(())
}

fn slide_copy_fields(slide: &SlideConfig) -> [(&'static str, Option<&str>); 4] {
    [
        ("headline", slide.headline.as_deref()),
        ("subheadline", slide.subheadline.as_deref()),
        ("label", slide.label.as_deref()),
        ("badge", slide.badge.as_deref()),
    ]
}

fn validate_contrast(project: &Project, report: &mut ValidationReport) {
    let brand = &project.config.brand;
    let ratio = brand.text.contrast(brand.background);
    if ratio < 4.5 {
        report.warning(
            "contrast.text",
            format!(
                "brand text/background contrast is {ratio:.1}:1; WCAG AA needs 4.5:1 for body text"
            ),
            None,
        );
    }
    let accent_ratio = brand.accent.contrast(brand.background);
    if accent_ratio < 3.0 {
        report.warning(
            "contrast.accent",
            format!(
                "brand accent/background contrast is {accent_ratio:.1}:1; large text needs 3:1"
            ),
            None,
        );
    }
}

fn validate_decks(project: &Project, plan: &Plan, report: &mut ValidationReport) -> Result<()> {
    report.checked_decks = plan.decks.len();
    for deck in &plan.decks {
        let override_id = project
            .config
            .platform
            .get(deck.platform)
            .and_then(|config| config.presets.get(&deck.device))
            .map(String::as_str);
        let preset =
            project
                .presets
                .resolved_for_device(deck.platform, &deck.device, override_id)?;
        let count = deck.screenshot_count as u32;
        if count < preset.min_screenshots {
            report.error(
                "deck.too_few",
                format!(
                    "{} {} {} has {count} screenshot(s); {} needs at least {}",
                    deck.platform.as_str(),
                    deck.device,
                    deck.locale,
                    preset.label,
                    preset.min_screenshots
                ),
                None,
            );
        }
        if preset.max_screenshots > 0 && count > preset.max_screenshots {
            report.error(
                "deck.too_many",
                format!(
                    "{} {} {} has {count} screenshot(s); {} allows at most {}",
                    deck.platform.as_str(),
                    deck.device,
                    deck.locale,
                    preset.label,
                    preset.max_screenshots
                ),
                None,
            );
        }
    }
    Ok(())
}

fn validate_assets(
    project: &Project,
    plan: &Plan,
    output_root: &Path,
    manifest: Option<&Manifest>,
    report: &mut ValidationReport,
) -> Result<()> {
    let committed = manifest.map(Manifest::by_path);
    let mut planned = BTreeSet::new();
    for job in &plan.jobs {
        let issue_start = report.issues.len();
        let path = safe_join(output_root, &job.output)?;
        let display = job.output.to_string_lossy().replace('\\', "/");
        planned.insert(job.output.clone());
        if !path.is_file() {
            report.error(
                "output.missing",
                format!("run `storegen render` to create {display}"),
                Some(display),
            );
            if let Some(issue) = report.issues.last_mut() {
                issue.slide = Some(job.slide.id.clone());
            }
            continue;
        }
        report.checked_assets += 1;
        let info = match imageinfo::inspect(&path) {
            Ok(info) => info,
            Err(error) => {
                report.error("output.unreadable", error.to_string(), Some(display));
                if let Some(issue) = report.issues.last_mut() {
                    issue.slide = Some(job.slide.id.clone());
                }
                continue;
            }
        };
        if info.width != job.preset.width || info.height != job.preset.height {
            report.error(
                "output.dimensions",
                format!(
                    "{} is {}x{}; {} requires {}x{}",
                    display,
                    info.width,
                    info.height,
                    job.preset.id,
                    job.preset.width,
                    job.preset.height
                ),
                Some(display.clone()),
            );
        }
        if !job.preset.alpha && info.has_alpha {
            report.error(
                "output.alpha",
                format!(
                    "{} has an alpha channel; {} must be opaque",
                    display, job.preset.id
                ),
                Some(display.clone()),
            );
        }
        let expected_format = job.preset.format;
        let format_ok = matches!(
            (expected_format, info.format),
            (crate::model::ImageFormat::Png, imageinfo::HeaderFormat::Png)
                | (
                    crate::model::ImageFormat::Jpeg,
                    imageinfo::HeaderFormat::Jpeg
                )
        );
        if !format_ok {
            report.error(
                "output.format",
                format!("{display} is not the expected format"),
                Some(display.clone()),
            );
        }
        if job.preset.max_bytes > 0 && info.bytes > job.preset.max_bytes {
            report.error(
                "output.size",
                format!(
                    "{} is {:.1} MB; {} allows at most {:.1} MB",
                    display,
                    info.bytes as f64 / 1_048_576.0,
                    job.preset.id,
                    job.preset.max_bytes as f64 / 1_048_576.0
                ),
                Some(display.clone()),
            );
        }
        if let Some(committed) = &committed {
            match committed.get(&job.output) {
                None => report.warning(
                    "manifest.stale",
                    format!("{display} is missing from manifest.json"),
                    Some(display.clone()),
                ),
                Some(entry) => {
                    match std::fs::read(&path) {
                        Ok(bytes) => {
                            let hash = blake3::hash(&bytes).to_hex().to_string();
                            if hash != entry.blake3 {
                                report.error(
                                    "manifest.hash",
                                    format!(
                                        "{display} does not match its manifest hash; re-render it"
                                    ),
                                    Some(display.clone()),
                                );
                            }
                        }
                        Err(error) => report.error(
                            "output.unreadable",
                            format!("could not read {display}: {error}"),
                            Some(display.clone()),
                        ),
                    }
                    if entry.width != job.preset.width || entry.height != job.preset.height {
                        report.warning(
                            "manifest.dimensions",
                            format!("manifest dimensions for {display} do not match the preset"),
                            Some(display.clone()),
                        );
                    }
                    if entry.preset != job.preset.id {
                        report.warning(
                            "manifest.preset",
                            format!("manifest preset for {display} is {:?}", entry.preset),
                            Some(display.clone()),
                        );
                    }
                }
            }
        }
        for warning in manifest
            .and_then(|manifest| {
                manifest
                    .outputs
                    .iter()
                    .find(|entry| entry.path == job.output)
            })
            .map(|entry| entry.warnings.clone())
            .unwrap_or_default()
        {
            report.warning("render.warning", warning, Some(display.clone()));
        }
        for issue in &mut report.issues[issue_start..] {
            if issue.slide.is_none() {
                issue.slide = Some(job.slide.id.clone());
            }
        }
    }
    if let Some(manifest) = manifest {
        for output in &manifest.outputs {
            if !planned.contains(&output.path) {
                report.warning(
                    "manifest.orphan",
                    format!(
                        "manifest lists {} but the current plan does not",
                        output.path.display()
                    ),
                    Some(output.path.to_string_lossy().to_string()),
                );
            }
        }
    }
    let _ = project;
    Ok(())
}

fn validate_duplicates(
    plan: &Plan,
    output_root: &Path,
    manifest: Option<&Manifest>,
    report: &mut ValidationReport,
) {
    let mut hashes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if let Some(manifest) = manifest {
        for output in &manifest.outputs {
            if matches!(
                output.kind,
                AssetKind::Screenshot | AssetKind::FeatureGraphic
            ) {
                // The same feature graphic is legitimately shared by Android and iOS.
                // Warn about duplicates within the same platform + device + kind.
                let key = format!(
                    "{:?}/{} /{}/{}",
                    output.platform,
                    output.device,
                    output.kind.as_str(),
                    output.blake3
                );
                hashes
                    .entry(key)
                    .or_default()
                    .push(output.path.to_string_lossy().to_string());
            }
        }
    } else {
        for job in &plan.jobs {
            if !matches!(job.kind, AssetKind::Screenshot | AssetKind::FeatureGraphic) {
                continue;
            }
            let Ok(path) = safe_join(output_root, &job.output) else {
                continue;
            };
            let Ok(bytes) = std::fs::read(path) else {
                continue;
            };
            let key = format!(
                "{:?}/{} /{}/{}",
                job.platform,
                job.device,
                job.kind.as_str(),
                blake3::hash(&bytes).to_hex()
            );
            hashes
                .entry(key)
                .or_default()
                .push(job.output.to_string_lossy().to_string());
        }
    }
    for (key, paths) in hashes {
        if paths.len() > 1 {
            let hash = key.rsplit('/').next().unwrap_or_default();
            report.warning(
                "output.duplicate",
                format!(
                    "{} assets are byte-identical ({}): {}",
                    paths.len(),
                    &hash[..12.min(hash.len())],
                    paths.join(", ")
                ),
                None,
            );
        }
    }
}

fn validate_unused_screenshots(project: &Project, plan: &Plan, report: &mut ValidationReport) {
    let used: BTreeSet<_> = plan
        .jobs
        .iter()
        .flat_map(|job| job.slide.screenshots.iter().cloned())
        .collect();
    let dir = project.root.join("screenshots");
    if !dir.is_dir() {
        return;
    }
    for entry in walkdir::WalkDir::new(&dir)
        .into_iter()
        .filter_map(std::result::Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if matches!(
            path.extension().and_then(|ext| ext.to_str()),
            Some("png" | "jpg" | "jpeg")
        ) && !used.contains(path)
        {
            report.warning(
                "screenshot.unused",
                format!("{} is not referenced by any planned slide", path.display()),
                None,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn report_counts_errors_and_warnings() {
        let mut report = ValidationReport::default();
        report.error("x", "bad", None);
        report.warning("y", "meh", None);
        let report = report.finish(true);
        assert!(!report.ok(true));
        assert!(!report.ok(false));
        assert_eq!(report.errors, 1);
        assert_eq!(report.warnings, 1);

        let mut warnings = ValidationReport::default();
        warnings.warning("y", "meh", None);
        let warnings = warnings.finish(false);
        assert!(warnings.ok(false));
        assert!(!warnings.ok(true));
    }
}
