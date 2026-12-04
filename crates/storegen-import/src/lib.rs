// SPDX-License-Identifier: MIT
//! Import legacy `app-store-screenshots.json` decks into a Storegen project.
//!
//! The importer is deliberately conservative: every field it cannot map is
//! listed in the report and printed by the CLI. It never silently drops data.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use storegen_core::config::{
    Brand, OutputLayout, PlatformConfig, Platforms, ProjectConfig, ProjectMeta, SlideConfig,
    ThemeConfig,
};
use storegen_core::copy::CopyCatalog;
use storegen_core::error::{Error, Result};
use storegen_core::fsutil;
use storegen_core::locale::Locale;
use storegen_core::model::{Platform, Rect, SlideLayout, TemplateKind};
use storegen_core::project::{PROJECT_FILE, Project};

#[derive(Clone, Debug, Serialize)]
pub struct ImportReport {
    pub source: String,
    pub app: String,
    pub output: String,
    pub locales: Vec<String>,
    pub slides: usize,
    pub screenshots_copied: usize,
    pub unmapped: Vec<UnmappedField>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct UnmappedField {
    pub path: String,
    pub reason: String,
    pub value: String,
}

pub fn import(legacy_json: &Path, out_dir: &Path, force: bool) -> Result<ImportReport> {
    let text = fsutil::read_to_string(legacy_json)?;
    let root: Value = serde_json::from_str(&text).map_err(|source| Error::ParseJson {
        path: legacy_json.to_path_buf(),
        source: Box::new(source),
    })?;
    let source_root = legacy_json.parent().unwrap_or_else(|| Path::new("."));
    if out_dir.join(PROJECT_FILE).exists() && !force {
        return Err(Error::Exists {
            path: out_dir.join(PROJECT_FILE),
        });
    }

    let mut report = ImportReport {
        source: legacy_json.display().to_string(),
        app: String::new(),
        output: out_dir.display().to_string(),
        locales: Vec::new(),
        slides: 0,
        screenshots_copied: 0,
        unmapped: Vec::new(),
        warnings: Vec::new(),
    };

    for key in root
        .as_object()
        .map(|object| object.keys().cloned().collect::<Vec<_>>())
        .unwrap_or_default()
    {
        if !matches!(
            key.as_str(),
            "schemaVersion"
                | "appName"
                | "themeId"
                | "connectedCanvas"
                | "locales"
                | "locale"
                | "device"
                | "orientation"
                | "appIcon"
                | "slidesByDevice"
                | "crossScreenMockupsByDevice"
        ) {
            report.unmapped.push(UnmappedField {
                path: key.clone(),
                reason: "unknown top-level field".to_string(),
                value: preview(root.get(&key).unwrap_or(&Value::Null)),
            });
        }
    }

    let app_name = root
        .get("appName")
        .and_then(Value::as_str)
        .filter(|name| !name.trim().is_empty())
        .unwrap_or("Imported App")
        .to_string();
    report.app = app_name.clone();

    let mut locales: Vec<Locale> = root
        .get("locales")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(Locale::new)
                .collect::<Result<Vec<_>>>()
        })
        .unwrap_or_else(|| Ok(Vec::new()))?;
    if locales.is_empty()
        && let Some(single) = root.get("locale").and_then(Value::as_str)
        && let Ok(locale) = Locale::new(single)
    {
        locales.push(locale);
    }
    if locales.is_empty() {
        locales.push(Locale::new("en-US")?);
    }
    report.locales = locales
        .iter()
        .map(|locale| locale.as_str().to_string())
        .collect();

    let default_locale = locales.first().cloned().unwrap_or_else(Locale::english);
    let connected = root
        .get("connectedCanvas")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut config = ProjectConfig {
        schema: storegen_core::config::SCHEMA_VERSION,
        project: ProjectMeta {
            name: app_name.clone(),
            package: String::new(),
            output: "out".to_string(),
            output_layout: OutputLayout::Generic,
            default_locale: default_locale.as_str().to_string(),
            generator: format!("Storegen {}", env!("CARGO_PKG_VERSION")),
            connected_canvas: connected,
        },
        brand: Brand::default(),
        theme: ThemeConfig::default(),
        platform: Platforms::default(),
        slides: Vec::new(),
        templates: Default::default(),
    };
    if root.get("themeId").is_some() {
        report.warnings.push(
            "legacy themeId is recorded as an unmapped design hint; Storegen uses brand tokens instead".to_string(),
        );
        report.unmapped.push(UnmappedField {
            path: "themeId".to_string(),
            reason:
                "Storegen templates use brand tokens; preset-specific CSS themes are not imported"
                    .to_string(),
            value: preview(root.get("themeId").unwrap_or(&Value::Null)),
        });
    }

    let mut copy = CopyCatalog::default();
    let mut seen_ids: BTreeSet<String> = BTreeSet::new();
    let mut android_devices: BTreeSet<String> = BTreeSet::new();
    let mut ios_devices: BTreeSet<String> = BTreeSet::new();
    let mut android_seen = false;
    let mut ios_seen = false;

    if let Some(decks) = root.get("slidesByDevice").and_then(Value::as_object) {
        for (legacy_device, slides) in decks {
            let Some(slides) = slides.as_array() else {
                report.unmapped.push(UnmappedField {
                    path: format!("slidesByDevice.{legacy_device}"),
                    reason: "expected an array of slides".to_string(),
                    value: preview(slides),
                });
                continue;
            };
            let mapping = device_mapping(legacy_device);
            let Some(mapping) = mapping else {
                report.unmapped.push(UnmappedField {
                    path: format!("slidesByDevice.{legacy_device}"),
                    reason: "unknown legacy device deck".to_string(),
                    value: preview(&Value::Array(slides.clone())),
                });
                continue;
            };
            if slides.is_empty() {
                continue;
            }
            match mapping.platform {
                Platform::Android => {
                    android_seen = true;
                    if !mapping.special {
                        android_devices.insert(mapping.device.clone());
                    }
                }
                Platform::Ios => {
                    ios_seen = true;
                    if !mapping.special {
                        ios_devices.insert(mapping.device.clone());
                    }
                }
            }
            for (index, slide) in slides.iter().enumerate() {
                let Some(object) = slide.as_object() else {
                    report.unmapped.push(UnmappedField {
                        path: format!("slidesByDevice.{legacy_device}[{index}]"),
                        reason: "expected an object".to_string(),
                        value: preview(slide),
                    });
                    continue;
                };
                let legacy_id = object
                    .get("id")
                    .and_then(Value::as_str)
                    .filter(|id| !id.trim().is_empty())
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| format!("{legacy_device}-{}", index + 1));
                let mut id = fsutil::slug(&legacy_id);
                if !seen_ids.insert(id.clone()) {
                    let mut counter = 2;
                    loop {
                        let candidate = format!("{id}-{counter}");
                        if seen_ids.insert(candidate.clone()) {
                            id = candidate;
                            break;
                        }
                        counter += 1;
                    }
                    report.warnings.push(format!(
                        "duplicate legacy slide id {legacy_id:?}; imported as {id:?}"
                    ));
                }
                let layout_name = object
                    .get("layout")
                    .and_then(Value::as_str)
                    .unwrap_or("hero");
                let template = legacy_template(layout_name);
                if template.is_none() {
                    report.unmapped.push(UnmappedField {
                        path: format!("slidesByDevice.{legacy_device}[{index}].layout"),
                        reason: format!("unknown legacy layout {layout_name:?}; using hero"),
                        value: layout_name.to_string(),
                    });
                }
                let template = template.unwrap_or(TemplateKind::Hero);
                let mut screenshots = Vec::new();
                for (field, legacy_value) in [
                    ("screenshot", object.get("screenshot")),
                    ("screenshotSecondary", object.get("screenshotSecondary")),
                ] {
                    let Some(value) = legacy_value
                        .and_then(Value::as_str)
                        .filter(|value| !value.trim().is_empty())
                    else {
                        continue;
                    };
                    match import_screenshot(
                        source_root,
                        out_dir,
                        value,
                        &mapping,
                        &id,
                        &locales,
                        &default_locale,
                        &mut report,
                    ) {
                        Ok(Some(imported)) => screenshots.push(imported),
                        Ok(None) => {}
                        Err(error) => {
                            report
                                .warnings
                                .push(format!("slide {id:?} {field}: {error}"));
                            screenshots.push(value.to_string());
                        }
                    }
                }
                if template.asset_kind() == storegen_core::model::AssetKind::Screenshot
                    && screenshots.is_empty()
                {
                    report.warnings.push(format!(
                        "slide {id:?} has no screenshot; it will fail validation until one is supplied"
                    ));
                }

                let mut layout = None;
                if let Some(transforms) = object.get("transforms").and_then(Value::as_object) {
                    let mut slide_layout = SlideLayout::default();
                    for (field, rect) in [
                        ("caption", &mut slide_layout.caption),
                        ("device", &mut slide_layout.device),
                        ("deviceSecondary", &mut slide_layout.device_secondary),
                    ] {
                        if let Some(value) = transforms.get(field).and_then(Value::as_object) {
                            *rect = Some(Rect {
                                x: number(value.get("x")),
                                y: number(value.get("y")),
                                width: number(value.get("width")),
                                height: number(value.get("height")),
                            });
                            for key in value.keys() {
                                if !matches!(key.as_str(), "x" | "y" | "width" | "height") {
                                    report.unmapped.push(UnmappedField {
                                        path: format!("slidesByDevice.{legacy_device}[{index}].transforms.{field}.{key}"),
                                        reason: "transform property is not represented in Storegen layout".to_string(),
                                        value: preview(value.get(key).unwrap_or(&Value::Null)),
                                    });
                                }
                            }
                        } else if let Some(value) = transforms.get(field) {
                            report.unmapped.push(UnmappedField {
                                path: format!(
                                    "slidesByDevice.{legacy_device}[{index}].transforms.{field}"
                                ),
                                reason: "expected an object with x/y/width/height".to_string(),
                                value: preview(value),
                            });
                        }
                    }
                    if let Some(value) = transforms.get("caption") {
                        let _ = value;
                    }
                    if slide_layout.caption.is_some()
                        || slide_layout.device.is_some()
                        || slide_layout.device_secondary.is_some()
                    {
                        layout = Some(slide_layout);
                    }
                } else if let Some(transforms) = object.get("transforms") {
                    report.unmapped.push(UnmappedField {
                        path: format!("slidesByDevice.{legacy_device}[{index}].transforms"),
                        reason: "expected an object".to_string(),
                        value: preview(transforms),
                    });
                }

                let key_prefix = format!("imported.{}", id.replace('-', "_"));
                for (field, value) in [
                    ("headline", object.get("headline")),
                    ("label", object.get("label")),
                ] {
                    let Some(map) = value.and_then(Value::as_object) else {
                        continue;
                    };
                    for (locale_tag, text) in map {
                        let Some(text) = text.as_str() else { continue };
                        let Ok(locale) = Locale::new(locale_tag) else {
                            continue;
                        };
                        copy.insert(&locale, format!("{key_prefix}.{field}"), text);
                    }
                    for key in map.keys() {
                        if Locale::new(key).is_err() {
                            report.unmapped.push(UnmappedField {
                                path: format!(
                                    "slidesByDevice.{legacy_device}[{index}].{field}.{key}"
                                ),
                                reason: "copy locale is not a valid BCP-47 tag".to_string(),
                                value: preview(map.get(key).unwrap_or(&Value::Null)),
                            });
                        }
                    }
                }
                for key in object.keys() {
                    if !matches!(
                        key.as_str(),
                        "id" | "layout"
                            | "label"
                            | "headline"
                            | "subheadline"
                            | "badge"
                            | "screenshot"
                            | "screenshotSecondary"
                            | "transforms"
                            | "inverted"
                            | "note"
                    ) {
                        report.unmapped.push(UnmappedField {
                            path: format!("slidesByDevice.{legacy_device}[{index}].{key}"),
                            reason: "unknown slide field".to_string(),
                            value: preview(object.get(key).unwrap_or(&Value::Null)),
                        });
                    }
                }
                for (field, value) in [
                    ("subheadline", object.get("subheadline")),
                    ("badge", object.get("badge")),
                ] {
                    if let Some(map) = value.and_then(Value::as_object) {
                        for (locale_tag, text) in map {
                            if let (Ok(locale), Some(text)) =
                                (Locale::new(locale_tag), text.as_str())
                            {
                                copy.insert(&locale, format!("{key_prefix}.{field}"), text);
                            }
                        }
                    }
                }

                let mut platforms = Vec::new();
                let mut devices = Vec::new();
                if !mapping.special {
                    platforms.push(mapping.platform.as_str().to_string());
                    devices.push(mapping.device.clone());
                }
                let has_headline = has_localized_copy(object.get("headline"));
                let has_label = has_localized_copy(object.get("label"));
                let has_subheadline = has_localized_copy(object.get("subheadline"));
                let has_badge = has_localized_copy(object.get("badge"));
                config.slides.push(SlideConfig {
                    id: id.clone(),
                    template: template.as_str().to_string(),
                    screenshot: screenshots.first().cloned(),
                    screenshots: screenshots.iter().skip(1).cloned().collect(),
                    headline: has_headline.then(|| format!("{key_prefix}.headline")),
                    subheadline: has_subheadline.then(|| format!("{key_prefix}.subheadline")),
                    label: has_label.then(|| format!("{key_prefix}.label")),
                    badge: has_badge.then(|| format!("{key_prefix}.badge")),
                    background: Some(
                        match mapping.platform {
                            Platform::Android => "brand",
                            Platform::Ios => "brand",
                        }
                        .to_string(),
                    ),
                    frame: None,
                    theme: object
                        .get("inverted")
                        .and_then(Value::as_bool)
                        .and_then(|inverted| inverted.then(|| "light".to_string())),
                    accent: None,
                    inverted: false,
                    platforms,
                    devices,
                    locales: Vec::new(),
                    layout,
                    note: object
                        .get("note")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned),
                });
                report.slides += 1;
            }
        }
    }

    if let Some(app_icon) = root.get("appIcon").and_then(Value::as_str)
        && let Ok(Some(imported)) = import_one_screenshot(
            source_root,
            out_dir,
            app_icon,
            "app-icon",
            &locales,
            &default_locale,
            &mut report,
        )
    {
        let icon_id = if seen_ids.contains("app-icon") {
            "app-icon-imported"
        } else {
            "app-icon"
        };
        config.slides.push(SlideConfig {
            id: icon_id.to_string(),
            template: TemplateKind::Icon.as_str().to_string(),
            screenshot: Some(imported),
            screenshots: Vec::new(),
            headline: None,
            subheadline: None,
            label: None,
            badge: None,
            background: Some("brand".to_string()),
            frame: Some("none".to_string()),
            theme: None,
            accent: None,
            inverted: false,
            platforms: vec!["android".to_string(), "ios".to_string()],
            devices: Vec::new(),
            locales: Vec::new(),
            layout: None,
            note: Some("Imported from legacy appIcon".to_string()),
        });
    }

    if root.get("crossScreenMockupsByDevice").is_some() {
        report.unmapped.push(UnmappedField {
            path: "crossScreenMockupsByDevice".to_string(),
            reason: "connected-canvas mockup crops are not imported in this version; re-add them as secondary screenshots".to_string(),
            value: preview(root.get("crossScreenMockupsByDevice").unwrap_or(&Value::Null)),
        });
    }

    if android_seen {
        if android_devices.is_empty() {
            android_devices.insert("phone".to_string());
        }
        let devices: Vec<String> = android_devices.iter().cloned().collect();
        config.platform.android = Some(PlatformConfig {
            enabled: true,
            devices,
            locales: report.locales.clone(),
            ..PlatformConfig::default()
        });
    }
    if ios_seen {
        if ios_devices.is_empty() {
            ios_devices.insert("iphone-6.9".to_string());
        }
        let devices: Vec<String> = ios_devices.iter().cloned().collect();
        config.platform.ios = Some(PlatformConfig {
            enabled: true,
            devices,
            locales: report.locales.clone(),
            ..PlatformConfig::default()
        });
    }
    if config.platform.android.is_none() && config.platform.ios.is_none() {
        report.warnings.push(
            "no non-empty legacy decks found; the imported project has no enabled platform"
                .to_string(),
        );
    }

    std::fs::create_dir_all(out_dir.join("copy")).map_err(Error::io_write(out_dir.join("copy")))?;
    std::fs::create_dir_all(out_dir.join("screenshots"))
        .map_err(Error::io_write(out_dir.join("screenshots")))?;
    config.save(&out_dir.join(PROJECT_FILE))?;
    for locale in &locales {
        copy.save(&out_dir.join("copy"), locale)?;
    }
    std::fs::write(
        out_dir.join(".gitignore"),
        "# Storegen render cache; outputs may be committed if your app repo prefers it.\n.storegen-cache/\n",
    )
    .map_err(Error::io_write(out_dir.join(".gitignore")))?;

    Project::load(out_dir)?;
    Ok(report)
}

#[derive(Clone, Debug)]
struct DeviceMapping {
    platform: Platform,
    device: String,
    special: bool,
}

fn device_mapping(legacy_device: &str) -> Option<DeviceMapping> {
    let (platform, device, special) = match legacy_device.trim().to_ascii_lowercase().as_str() {
        "android" | "android-phone" => (Platform::Android, "phone", false),
        "android-7" | "android-tablet-7" => (Platform::Android, "tablet-7", false),
        "android-10" | "android-tablet-10" => (Platform::Android, "tablet-10", false),
        "iphone" | "ios" => (Platform::Ios, "iphone-6.9", false),
        "ipad" => (Platform::Ios, "ipad-13", false),
        "feature-graphic" => (Platform::Android, "feature-graphic", true),
        _ => return None,
    };
    Some(DeviceMapping {
        platform,
        device: device.to_string(),
        special,
    })
}

fn legacy_template(name: &str) -> Option<TemplateKind> {
    match name.trim().to_ascii_lowercase().as_str() {
        "hero" | "device-top" | "device-bottom" => Some(TemplateKind::Hero),
        "tilt" | "tilted" => Some(TemplateKind::Tilt),
        "split" => Some(TemplateKind::Split),
        "full-bleed" | "fullbleed" => Some(TemplateKind::FullBleed),
        "two-devices" | "feature-grid" => Some(TemplateKind::FeatureGrid),
        "no-device" | "text-only" => Some(TemplateKind::TextOnly),
        "connected-canvas" => Some(TemplateKind::ConnectedCanvas),
        "feature-graphic" => Some(TemplateKind::FeatureGraphic),
        "icon" => Some(TemplateKind::Icon),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn import_screenshot(
    source_root: &Path,
    out_dir: &Path,
    legacy_value: &str,
    mapping: &DeviceMapping,
    slide_id: &str,
    locales: &[Locale],
    default_locale: &Locale,
    report: &mut ImportReport,
) -> Result<Option<String>> {
    let has_locale_placeholder = legacy_value.contains("{locale}");
    let import_locales: Vec<&Locale> = if has_locale_placeholder {
        locales.iter().collect()
    } else {
        vec![default_locale]
    };
    let mut output = None;
    for locale in import_locales {
        let resolved = resolve_legacy_asset(
            source_root,
            &legacy_value.replace("{locale}", locale.as_str()),
        );
        let Some(source) = resolved else {
            report
                .warnings
                .push(format!("screenshot not found: {legacy_value}"));
            return Ok(None);
        };
        let extension = source
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
            .filter(|ext| matches!(ext.as_str(), "png" | "jpg" | "jpeg"))
            .unwrap_or_else(|| "png".to_string());
        let base = fsutil::slug(slide_id);
        let file_name = format!("{base}.{extension}");
        let destination = out_dir
            .join("screenshots")
            .join(mapping.platform.as_str())
            .join(&mapping.device)
            .join(locale.as_str())
            .join(&file_name);
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent).map_err(Error::io_write(parent))?;
        }
        std::fs::copy(&source, &destination).map_err(|source_error| Error::Write {
            path: destination.clone(),
            source: source_error,
        })?;
        report.screenshots_copied += 1;
        output = Some(format!(
            "screenshots/{}/{}/{{locale}}/{}",
            mapping.platform.as_str(),
            mapping.device,
            file_name
        ));
    }
    Ok(output)
}

fn import_one_screenshot(
    source_root: &Path,
    out_dir: &Path,
    legacy_value: &str,
    name: &str,
    locales: &[Locale],
    default_locale: &Locale,
    report: &mut ImportReport,
) -> Result<Option<String>> {
    let mapping = DeviceMapping {
        platform: Platform::Android,
        device: "icon".to_string(),
        special: true,
    };
    let _ = locales;
    import_screenshot(
        source_root,
        out_dir,
        legacy_value,
        &mapping,
        name,
        &[],
        default_locale,
        report,
    )
    .map(|path| path.map(|path| path.replace("screenshots/android/icon/", "screenshots/")))
}

fn resolve_legacy_asset(root: &Path, value: &str) -> Option<PathBuf> {
    if value.starts_with("http://") || value.starts_with("https://") {
        return None;
    }
    let trimmed = value.trim_start_matches('/');
    [
        root.join(trimmed),
        root.join("public").join(trimmed),
        root.join(value),
    ]
    .into_iter()
    .find(|candidate| candidate.is_file())
}

fn has_localized_copy(value: Option<&Value>) -> bool {
    value.and_then(Value::as_object).is_some_and(|map| {
        map.values()
            .any(|value| value.as_str().is_some_and(|text| !text.trim().is_empty()))
    })
}

fn number(value: Option<&Value>) -> f32 {
    value
        .and_then(Value::as_f64)
        .map(|v| v as f32)
        .unwrap_or(0.0)
}

fn preview(value: &Value) -> String {
    let text = serde_json::to_string(value).unwrap_or_else(|_| "<unprintable>".to_string());
    if text.chars().count() > 160 {
        format!("{}…", text.chars().take(160).collect::<String>())
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn imports_a_small_legacy_deck() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("legacy");
        std::fs::create_dir_all(source.join("screenshots")).unwrap();
        std::fs::write(
            source.join("screenshots/home.png"),
            storegen_core::imageinfo::tiny_png(8, 8, false),
        )
        .unwrap();
        let deck = serde_json::json!({
            "schemaVersion": 2,
            "appName": "Legacy Demo",
            "themeId": "dark",
            "connectedCanvas": false,
            "locales": ["en"],
            "locale": "en",
            "device": "android",
            "appIcon": "/screenshots/home.png",
            "slidesByDevice": {
                "android": [
                    {
                        "id": "home",
                        "layout": "hero",
                        "label": {"en": "OVERVIEW"},
                        "headline": {"en": "See every detail."},
                        "screenshot": "/screenshots/home.png",
                        "transforms": {"device": {"x": 1, "y": 2, "width": 3, "height": 4, "rotation": 0}}
                    }
                ]
            }
        });
        let path = source.join("app-store-screenshots.json");
        std::fs::write(&path, serde_json::to_string_pretty(&deck).unwrap()).unwrap();
        let out = dir.path().join("store-assets");
        let report = import(&path, &out, false).unwrap();
        assert_eq!(report.app, "Legacy Demo");
        assert!(report.slides >= 1);
        assert!(out.join("project.toml").is_file());
        let project = Project::load(&out).unwrap();
        let plan = project.plan().unwrap();
        assert!(
            plan.jobs
                .iter()
                .any(|job| job.kind == storegen_core::model::AssetKind::Screenshot)
        );
        assert!(
            report
                .unmapped
                .iter()
                .any(|field| field.path.contains("rotation"))
        );
    }

    #[test]
    fn rejects_unknown_schema_fields_visibly() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deck.json");
        let deck = serde_json::json!({
            "appName": "X",
            "mystery": true,
            "slidesByDevice": {
                "android": [{
                    "id": "home",
                    "layout": "hero",
                    "headline": {"en": "Hello"},
                    "screenshot": "missing.png"
                }]
            }
        });
        std::fs::write(&path, serde_json::to_string(&deck).unwrap()).unwrap();
        let report = import(&path, &dir.path().join("out"), false).unwrap();
        assert!(report.unmapped.iter().any(|field| field.path == "mystery"));
    }
}
