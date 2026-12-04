// SPDX-License-Identifier: MIT
//! Loading, scaffolding, and planning a Storegen project.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::color::Rgba;
use crate::config::{OutputLayout, PlatformConfig, ProjectConfig, SlideConfig};
use crate::copy::CopyCatalog;
use crate::error::{Error, Result};
use crate::fsutil;
use crate::locale::Locale;
use crate::model::{
    AssetKind, DeckReport, Plan, Platform, RenderJob, ResolvedSlide, SlideCopy, TemplateKind,
};
use crate::preset::{Preset, Presets};

pub const PROJECT_FILE: &str = "project.toml";

#[derive(Clone, Debug)]
pub struct Project {
    pub root: PathBuf,
    pub config_path: PathBuf,
    pub config: ProjectConfig,
    pub copy: CopyCatalog,
    pub presets: Presets,
}

impl Project {
    pub fn load(path: &Path) -> Result<Self> {
        let (root, config_path) = resolve_project_paths(path)?;
        let config = ProjectConfig::load(&config_path)?;
        let default_locale = Locale::new(&config.project.default_locale)?;
        let copy = CopyCatalog::load(&root.join("copy"), &default_locale)?;
        let presets = Presets::load(&root)?;
        Ok(Self {
            root,
            config_path,
            config,
            copy,
            presets,
        })
    }

    pub fn output_root(&self) -> PathBuf {
        let output = Path::new(&self.config.project.output);
        if output.is_absolute() {
            output.to_path_buf()
        } else {
            self.root.join(output)
        }
    }

    pub fn default_locale(&self) -> Result<Locale> {
        Locale::new(&self.config.project.default_locale)
    }

    /// Build every render job for the enabled platforms, devices, locales, and slides.
    pub fn plan(&self) -> Result<Plan> {
        self.config.validate()?;
        let default_locale = self.default_locale()?;
        let mut plan = Plan::default();
        for (platform, platform_config) in self.config.enabled_platforms() {
            let mut locale_tags = platform_config.locales.clone();
            if locale_tags.is_empty() {
                locale_tags.push(default_locale.as_str().to_string());
            }
            let mut seen_locales = BTreeSet::new();
            let mut locales = Vec::new();
            for tag in locale_tags {
                let locale = Locale::new(&tag)?;
                if seen_locales.insert(locale.as_str().to_string()) {
                    locales.push(locale);
                }
            }

            let output_layout = platform_config
                .output_layout
                .unwrap_or(self.config.project.output_layout);
            let mut devices: Vec<String> = platform_config.devices.clone();
            if devices.is_empty() {
                devices.push("phone".to_string());
            }
            devices.retain(|device| {
                if is_special_device(device) {
                    plan.warnings.push(format!(
                        "platform.{} devices lists special device {device:?}; special assets come from slides with the matching template",
                        platform.as_str()
                    ));
                    false
                } else {
                    true
                }
            });

            for locale in &locales {
                for device in &devices {
                    self.plan_screenshot_deck(
                        &mut plan,
                        platform,
                        platform_config,
                        output_layout,
                        device,
                        locale,
                        &default_locale,
                    )?;
                }
                self.plan_special_assets(
                    &mut plan,
                    platform,
                    platform_config,
                    output_layout,
                    locale,
                    &default_locale,
                )?;
            }
        }
        if plan.jobs.is_empty() {
            plan.warnings.push(
                "no render jobs were planned; check platform, device, locale, and slide filters"
                    .to_string(),
            );
        }
        Ok(plan)
    }

    /// Build 1920×1080 landscape promo stills for every screenshot slide.
    ///
    /// Promo frames reuse the feature-graphic composition so one deck produces a
    /// consistent 16:9 set for trailers, social posts, and press kits. They are
    /// written under `<output>/promo/` with their own manifest.
    pub fn plan_promo(&self) -> Result<Plan> {
        self.config.validate()?;
        let default_locale = self.default_locale()?;
        let mut plan = Plan::default();
        for (platform, platform_config) in self.config.enabled_platforms() {
            let mut locale_tags = platform_config.locales.clone();
            if locale_tags.is_empty() {
                locale_tags.push(default_locale.as_str().to_string());
            }
            let mut seen_locales = BTreeSet::new();
            let mut locales = Vec::new();
            for tag in locale_tags {
                let locale = Locale::new(&tag)?;
                if seen_locales.insert(locale.as_str().to_string()) {
                    locales.push(locale);
                }
            }
            let mut devices: Vec<String> = platform_config.devices.clone();
            if devices.is_empty() {
                devices.push("phone".to_string());
            }
            devices.retain(|device| !is_special_device(device));
            let preset_id = format!("promo-{}-1920x1080", platform.as_str());
            let preset = self.presets.get(&preset_id)?.clone();

            for locale in &locales {
                for device in &devices {
                    let mut slides = Vec::new();
                    for slide in &self.config.slides {
                        let template = slide.template_kind()?;
                        if template.asset_kind() != AssetKind::Screenshot
                            || !slide.matches(platform, device, locale.as_str())
                        {
                            continue;
                        }
                        slides.push(slide);
                    }
                    if slides.is_empty() {
                        continue;
                    }
                    plan.decks.push(DeckReport {
                        platform,
                        device: device.clone(),
                        locale: locale.as_str().to_string(),
                        screenshot_count: slides.len(),
                    });
                    let deck_len = slides.len();
                    for (index, slide) in slides.into_iter().enumerate() {
                        let position = index + 1;
                        let mut promo_slide = slide.clone();
                        promo_slide.template = "feature-graphic".to_string();
                        let resolved = self.resolve_slide(
                            &promo_slide,
                            platform,
                            device,
                            locale,
                            &default_locale,
                            position,
                            deck_len,
                        )?;
                        let output = PathBuf::from(platform.as_str())
                            .join(device)
                            .join(locale.as_str())
                            .join(format!(
                                "{position:02}-{}.{}",
                                fsutil::slug(&slide.id),
                                preset.format.extension()
                            ));
                        plan.jobs.push(RenderJob {
                            platform,
                            device: device.clone(),
                            locale: locale.clone(),
                            preset: preset.clone(),
                            kind: AssetKind::Promo,
                            slide: resolved,
                            output,
                            fingerprint: String::new(),
                        });
                    }
                }
            }
        }
        if plan.jobs.is_empty() {
            plan.warnings.push(
                "no promo jobs were planned; check platform, device, locale, and slide filters"
                    .to_string(),
            );
        }
        Ok(plan)
    }

    #[allow(clippy::too_many_arguments)]
    fn plan_screenshot_deck(
        &self,
        plan: &mut Plan,
        platform: Platform,
        platform_config: &PlatformConfig,
        output_layout: OutputLayout,
        device: &str,
        locale: &Locale,
        default_locale: &Locale,
    ) -> Result<()> {
        let mut slides = Vec::new();
        for slide in &self.config.slides {
            let template = slide.template_kind()?;
            if template.asset_kind() != AssetKind::Screenshot
                || !slide.matches(platform, device, locale.as_str())
            {
                continue;
            }
            slides.push(slide);
        }
        if slides.is_empty() {
            plan.warnings.push(format!(
                "{} {device} {locale}: no screenshot slides matched",
                platform.as_str()
            ));
            return Ok(());
        }
        let preset = self.preset_for(platform, platform_config, device)?;
        if preset.kind != AssetKind::Screenshot {
            return Err(Error::Preset {
                preset: preset.id.clone(),
                message: format!(
                    "device {device:?} resolved to a {} preset",
                    preset.kind.as_str()
                ),
            });
        }
        plan.decks.push(DeckReport {
            platform,
            device: device.to_string(),
            locale: locale.as_str().to_string(),
            screenshot_count: slides.len(),
        });
        let deck_len = slides.len();
        for (index, slide) in slides.into_iter().enumerate() {
            let position = index + 1;
            let resolved = self.resolve_slide(
                slide,
                platform,
                device,
                locale,
                default_locale,
                position,
                deck_len,
            )?;
            let output = screenshot_output(
                output_layout,
                platform,
                device,
                locale,
                preset,
                position,
                &slide.id,
            )?;
            plan.jobs.push(RenderJob {
                platform,
                device: device.to_string(),
                locale: locale.clone(),
                preset: preset.clone(),
                kind: AssetKind::Screenshot,
                slide: resolved,
                output,
                fingerprint: String::new(),
            });
        }
        Ok(())
    }

    fn plan_special_assets(
        &self,
        plan: &mut Plan,
        platform: Platform,
        platform_config: &PlatformConfig,
        output_layout: OutputLayout,
        locale: &Locale,
        default_locale: &Locale,
    ) -> Result<()> {
        for slide in &self.config.slides {
            let template = slide.template_kind()?;
            let kind = template.asset_kind();
            if kind == AssetKind::Screenshot || !slide.matches(platform, "", locale.as_str()) {
                continue;
            }
            let preset = match kind {
                AssetKind::FeatureGraphic => self.presets.resolved_for_device(
                    platform,
                    "feature-graphic",
                    platform_config
                        .presets
                        .get("feature-graphic")
                        .map(String::as_str),
                )?,
                AssetKind::Icon => self.presets.resolved_for_device(
                    platform,
                    "icon",
                    platform_config.presets.get("icon").map(String::as_str),
                )?,
                AssetKind::Screenshot | AssetKind::Promo => continue,
            };
            let icon_once = kind == AssetKind::Icon && output_layout == OutputLayout::Generic;
            if icon_once && locale.as_str() != default_locale.as_str() {
                continue;
            }
            if preset.kind != kind {
                return Err(Error::Preset {
                    preset: preset.id.clone(),
                    message: format!(
                        "slide {:?} is a {} asset but the preset is {}",
                        slide.id,
                        kind.as_str(),
                        preset.kind.as_str()
                    ),
                });
            }
            let resolved =
                self.resolve_slide(slide, platform, "icon", locale, default_locale, 1, 1)?;
            let output = special_output(output_layout, platform, locale, kind, preset)?;
            plan.jobs.push(RenderJob {
                platform,
                device: preset.device.clone(),
                locale: locale.clone(),
                preset: preset.clone(),
                kind,
                slide: resolved,
                output,
                fingerprint: String::new(),
            });
        }
        Ok(())
    }

    fn preset_for<'a>(
        &'a self,
        platform: Platform,
        platform_config: &PlatformConfig,
        device: &str,
    ) -> Result<&'a Preset> {
        let override_id = platform_config.presets.get(device).map(String::as_str);
        self.presets
            .resolved_for_device(platform, device, override_id)
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_slide(
        &self,
        slide: &SlideConfig,
        platform: Platform,
        device: &str,
        locale: &Locale,
        default_locale: &Locale,
        position: usize,
        deck_len: usize,
    ) -> Result<ResolvedSlide> {
        let template = slide.template_kind()?;
        let copy = SlideCopy {
            headline: resolve_copy(&self.copy, locale, slide.headline.as_deref()),
            subheadline: resolve_copy(&self.copy, locale, slide.subheadline.as_deref()),
            label: resolve_copy(&self.copy, locale, slide.label.as_deref()),
            badge: resolve_copy(&self.copy, locale, slide.badge.as_deref()),
        };
        let mut screenshot_specs = Vec::new();
        if let Some(screenshot) = &slide.screenshot {
            screenshot_specs.push(screenshot.clone());
        }
        screenshot_specs.extend(slide.screenshots.iter().cloned());
        let mut screenshots = Vec::new();
        for spec in screenshot_specs {
            let path = resolve_screenshot_path(
                &self.root,
                &spec,
                platform,
                device,
                locale,
                default_locale,
                &slide.id,
            );
            screenshots.push(path);
        }
        let dark = match slide.theme.as_deref() {
            Some("light") => false,
            Some("dark") => true,
            _ => self.config.theme.dark,
        };
        let dark = if slide.inverted { !dark } else { dark };
        let background = slide
            .background
            .clone()
            .unwrap_or_else(|| "brand".to_string());
        let frame = slide
            .frame
            .clone()
            .unwrap_or_else(|| infer_frame(platform, device, template));
        Ok(ResolvedSlide {
            id: slide.id.clone(),
            template,
            copy,
            background,
            frame,
            accent: slide.accent,
            dark,
            rtl: locale.is_rtl(),
            layout: slide.layout.clone().unwrap_or_default(),
            screenshots,
            position,
            deck_len,
        })
    }

    /// Resolve the existing screenshot file for a slide, following locale fallbacks.
    pub fn resolved_screenshot_path(
        &self,
        slide: &SlideConfig,
        platform: Platform,
        device: &str,
        locale: &Locale,
    ) -> Result<Option<PathBuf>> {
        let default = self.default_locale()?;
        let mut specs: Vec<&String> = Vec::new();
        if let Some(spec) = &slide.screenshot {
            specs.push(spec);
        }
        specs.extend(slide.screenshots.iter());
        for spec in specs {
            for tag in locale.fallback_chain(&default) {
                let rendered = render_screenshot_spec(spec, platform, device, &tag, &slide.id);
                let path = self.asset_path(&rendered)?;
                if path.is_file() {
                    return Ok(Some(path));
                }
            }
        }
        Ok(None)
    }

    /// Resolve a project-relative asset path, rejecting paths that escape the project.
    pub fn asset_path(&self, relative: &str) -> Result<PathBuf> {
        let path = Path::new(relative);
        if path.is_absolute() {
            return Err(Error::Config(format!(
                "asset path {} must be relative",
                path.display()
            )));
        }
        let mut joined = self.root.clone();
        for component in path.components() {
            match component {
                std::path::Component::Normal(part) => joined.push(part),
                std::path::Component::CurDir => {}
                _ => {
                    return Err(Error::Config(format!(
                        "asset path {} may not contain parent or root components",
                        path.display()
                    )));
                }
            }
        }
        let canonical_root = self
            .root
            .canonicalize()
            .unwrap_or_else(|_| self.root.clone());
        // The target may not exist yet (a new screenshot), so verify the nearest
        // existing ancestor. Walking up avoids treating a symlinked temp root as
        // an escape: the ancestor canonicalizes to the real root.
        let mut check = joined.clone();
        loop {
            if let Ok(canonical) = check.canonicalize() {
                if !canonical.starts_with(&canonical_root) {
                    return Err(Error::Config(format!(
                        "asset path {} escapes the project root {}",
                        path.display(),
                        self.root.display()
                    )));
                }
                break;
            }
            match check.parent() {
                Some(parent) if parent != check => check = parent.to_path_buf(),
                _ => break,
            }
        }
        Ok(joined)
    }
}

fn resolve_project_paths(path: &Path) -> Result<(PathBuf, PathBuf)> {
    if path.is_file() {
        let root = path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        return Ok((root, path.to_path_buf()));
    }
    if path.is_dir() {
        let config = path.join(PROJECT_FILE);
        if config.is_file() {
            return Ok((path.to_path_buf(), config));
        }
        return Err(Error::Config(format!(
            "{} does not contain {PROJECT_FILE}",
            path.display()
        )));
    }
    Err(Error::Config(format!(
        "project path {} does not exist",
        path.display()
    )))
}

fn resolve_copy(catalog: &CopyCatalog, locale: &Locale, value: Option<&str>) -> String {
    value
        .map(|value| catalog.resolve(locale, value))
        .unwrap_or_default()
}

fn is_special_device(device: &str) -> bool {
    matches!(
        device.trim().to_ascii_lowercase().as_str(),
        "feature-graphic" | "icon"
    )
}

fn infer_frame(platform: Platform, device: &str, template: TemplateKind) -> String {
    let device = device.to_ascii_lowercase();
    if matches!(
        template,
        TemplateKind::Icon | TemplateKind::FeatureGraphic | TemplateKind::TextOnly
    ) {
        return "none".to_string();
    }
    if device.contains("ipad") || device.contains("tablet") {
        return "tablet".to_string();
    }
    match platform {
        Platform::Ios => "iphone".to_string(),
        Platform::Android => "android".to_string(),
    }
}

fn render_screenshot_spec(
    spec: &str,
    platform: Platform,
    device: &str,
    locale: &str,
    slide_id: &str,
) -> String {
    spec.replace("{platform}", platform.as_str())
        .replace("{device}", device)
        .replace("{locale}", locale)
        .replace("{slide}", slide_id)
        .replace("{id}", slide_id)
}

fn resolve_screenshot_path(
    root: &Path,
    spec: &str,
    platform: Platform,
    device: &str,
    locale: &Locale,
    default_locale: &Locale,
    slide_id: &str,
) -> PathBuf {
    let mut candidates = Vec::new();
    for candidate_locale in locale.fallback_chain(default_locale) {
        candidates.push(render_screenshot_spec(
            spec,
            platform,
            device,
            &candidate_locale,
            slide_id,
        ));
    }
    for candidate in &candidates {
        let path = Path::new(candidate);
        let joined = if path.is_absolute() {
            path.to_path_buf()
        } else {
            root.join(path)
        };
        if joined.is_file() {
            return joined;
        }
    }
    let first = candidates
        .first()
        .cloned()
        .unwrap_or_else(|| spec.to_string());
    let path = Path::new(&first);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

fn screenshot_output(
    layout: OutputLayout,
    platform: Platform,
    device: &str,
    locale: &Locale,
    preset: &Preset,
    position: usize,
    slide_id: &str,
) -> Result<PathBuf> {
    let number = format!("{position:02}");
    Ok(match layout {
        OutputLayout::Generic => {
            let slug = fsutil::slug(slide_id);
            PathBuf::from(platform.as_str())
                .join(device)
                .join(locale.as_str())
                .join(format!("{number}-{slug}.{}", preset.format.extension()))
        }
        OutputLayout::Gpp => {
            if platform != Platform::Android {
                return Err(Error::Unsupported(
                    "GPP output layout is only available for Android; use generic or fastlane for iOS".to_string(),
                ));
            }
            PathBuf::from(locale.store_tag())
                .join("graphics")
                .join(&preset.store_folder)
                .join(format!("{number}.{}", preset.format.extension()))
        }
        OutputLayout::Fastlane => {
            if platform != Platform::Android {
                return Err(Error::Unsupported(
                    "Fastlane Android output is only available for Android; use generic for iOS"
                        .to_string(),
                ));
            }
            PathBuf::from(locale.store_tag())
                .join("images")
                .join(&preset.store_folder)
                .join(format!("{number}.{}", preset.format.extension()))
        }
    })
}

fn special_output(
    layout: OutputLayout,
    platform: Platform,
    locale: &Locale,
    kind: AssetKind,
    preset: &Preset,
) -> Result<PathBuf> {
    let name = match kind {
        AssetKind::FeatureGraphic => "featureGraphic",
        AssetKind::Icon => "icon",
        AssetKind::Screenshot | AssetKind::Promo => {
            return Err(Error::Invalid(
                "this asset kind has no special output".to_string(),
            ));
        }
    };
    Ok(match layout {
        OutputLayout::Generic => PathBuf::from(platform.as_str())
            .join(locale.as_str())
            .join(format!("{name}.{}", preset.format.extension())),
        OutputLayout::Gpp => {
            if platform != Platform::Android {
                return Err(Error::Unsupported(
                    "GPP output layout is Android-only".to_string(),
                ));
            }
            PathBuf::from(locale.store_tag())
                .join("graphics")
                .join(format!("{name}.{}", preset.format.extension()))
        }
        OutputLayout::Fastlane => {
            if platform != Platform::Android {
                return Err(Error::Unsupported(
                    "Fastlane Android output layout is Android-only".to_string(),
                ));
            }
            PathBuf::from(locale.store_tag())
                .join("images")
                .join(format!("{name}.{}", preset.format.extension()))
        }
    })
}

/// Scaffold a new project with synthetic, owned placeholder art so the first
/// render works without any private assets.
pub fn init(directory: &Path, name: &str, package: &str, force: bool) -> Result<Project> {
    if directory.join(PROJECT_FILE).exists() && !force {
        return Err(Error::Exists {
            path: directory.join(PROJECT_FILE),
        });
    }
    std::fs::create_dir_all(directory.join("copy")).map_err(Error::io_write(directory))?;
    std::fs::create_dir_all(directory.join("screenshots")).map_err(Error::io_write(directory))?;
    std::fs::create_dir_all(directory.join("frames")).map_err(Error::io_write(directory))?;
    std::fs::create_dir_all(directory.join("templates")).map_err(Error::io_write(directory))?;
    std::fs::create_dir_all(directory.join("out")).map_err(Error::io_write(directory))?;

    let config = demo_config(name, package);
    config.save(&directory.join(PROJECT_FILE))?;

    let default_locale = Locale::new(&config.project.default_locale)?;
    let mut copy = CopyCatalog::default();
    copy.insert(&default_locale, "home.headline", "See every detail.");
    copy.insert(
        &default_locale,
        "home.subheadline",
        "A fast, focused view of what matters.",
    );
    copy.insert(&default_locale, "home.label", "OVERVIEW");
    copy.insert(
        &default_locale,
        "insights.headline",
        "Understand your trends.",
    );
    copy.insert(
        &default_locale,
        "insights.subheadline",
        "Clear signals, no noise.",
    );
    copy.insert(&default_locale, "insights.label", "INSIGHTS");
    copy.insert(&default_locale, "settings.headline", "Make it yours.");
    copy.insert(
        &default_locale,
        "settings.subheadline",
        "Sensible defaults, honest controls.",
    );
    copy.insert(&default_locale, "settings.label", "SETTINGS");
    copy.save(&directory.join("copy"), &default_locale)?;

    for (index, id) in ["home", "insights"].iter().enumerate() {
        let path = directory
            .join("screenshots")
            .join("android")
            .join("phone")
            .join(default_locale.as_str())
            .join(format!("{id}.png"));
        write_placeholder_screenshot(&path, index as u8, name)?;
    }

    std::fs::write(
        directory.join(".gitignore"),
        "# Storegen render cache; outputs may be committed if your app repo prefers it.\n.storegen-cache/\n",
    )
    .map_err(Error::io_write(directory.join(".gitignore")))?;

    Project::load(directory)
}

fn demo_config(name: &str, package: &str) -> ProjectConfig {
    use crate::config::{
        Brand, OutputLayout, PlatformConfig, Platforms, ProjectMeta, SlideConfig, ThemeConfig,
    };
    ProjectConfig {
        schema: crate::config::SCHEMA_VERSION,
        project: ProjectMeta {
            name: name.to_string(),
            package: package.to_string(),
            output: "out".to_string(),
            output_layout: OutputLayout::Generic,
            default_locale: "en-US".to_string(),
            generator: format!("Storegen {}", env!("CARGO_PKG_VERSION")),
            connected_canvas: false,
        },
        brand: Brand::default(),
        theme: ThemeConfig::default(),
        platform: Platforms {
            android: Some(PlatformConfig {
                enabled: true,
                devices: vec!["phone".to_string()],
                locales: vec!["en-US".to_string()],
                ..PlatformConfig::default()
            }),
            ios: Some(PlatformConfig {
                enabled: false,
                devices: vec!["iphone-6.9".to_string()],
                locales: vec!["en-US".to_string()],
                ..PlatformConfig::default()
            }),
        },
        slides: vec![
            SlideConfig {
                id: "home".to_string(),
                template: "hero".to_string(),
                screenshot: Some("screenshots/{platform}/{device}/{locale}/home.png".to_string()),
                screenshots: Vec::new(),
                headline: Some("home.headline".to_string()),
                subheadline: Some("home.subheadline".to_string()),
                label: Some("home.label".to_string()),
                badge: None,
                background: Some("brand".to_string()),
                frame: None,
                theme: None,
                accent: None,
                inverted: false,
                platforms: Vec::new(),
                devices: Vec::new(),
                locales: Vec::new(),
                layout: None,
                note: None,
            },
            SlideConfig {
                id: "insights".to_string(),
                template: "split".to_string(),
                screenshot: Some(
                    "screenshots/{platform}/{device}/{locale}/insights.png".to_string(),
                ),
                screenshots: Vec::new(),
                headline: Some("insights.headline".to_string()),
                subheadline: Some("insights.subheadline".to_string()),
                label: Some("insights.label".to_string()),
                badge: None,
                background: Some("accent".to_string()),
                frame: None,
                theme: None,
                accent: None,
                inverted: false,
                platforms: Vec::new(),
                devices: Vec::new(),
                locales: Vec::new(),
                layout: None,
                note: None,
            },
            SlideConfig {
                id: "settings".to_string(),
                template: "text-only".to_string(),
                screenshot: None,
                screenshots: Vec::new(),
                headline: Some("settings.headline".to_string()),
                subheadline: Some("settings.subheadline".to_string()),
                label: Some("settings.label".to_string()),
                badge: None,
                background: Some("brand".to_string()),
                frame: None,
                theme: None,
                accent: None,
                inverted: false,
                platforms: Vec::new(),
                devices: Vec::new(),
                locales: Vec::new(),
                layout: None,
                note: None,
            },
        ],
        templates: Default::default(),
    }
}

fn write_placeholder_screenshot(path: &Path, variant: u8, app_name: &str) -> Result<()> {
    let width = 1080u32;
    let height = 2400u32;
    let mut image = image::RgbaImage::new(width, height);
    let palettes: [[u8; 3]; 3] = [[11, 18, 32], [10, 26, 40], [19, 14, 34]];
    let palette = palettes[(variant as usize) % palettes.len()];
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let t = y as f32 / height as f32;
        let glow = (1.0 - ((x as f32 - width as f32 * 0.5).abs() / (width as f32 * 0.7)))
            .clamp(0.0, 1.0)
            * (1.0 - t).clamp(0.0, 1.0);
        *pixel = image::Rgba([
            (palette[0] as f32 + glow * 30.0) as u8,
            (palette[1] as f32 + glow * 40.0) as u8,
            (palette[2] as f32 + glow * 55.0) as u8,
            255,
        ]);
    }
    // A simple, owned mock UI: status bar, title, cards.
    draw_rect(&mut image, 72, 180, 300, 36, [247, 250, 255, 230]);
    draw_rect(&mut image, 72, 250, 520, 20, [154, 168, 188, 180]);
    for row in 0..4 {
        let y = 420 + row * 360;
        draw_round_rect(&mut image, 72, y, width - 144, 280, 34, [255, 255, 255, 18]);
        draw_rect(&mut image, 120, y + 52, 240, 26, [57, 208, 255, 230]);
        draw_rect(
            &mut image,
            120,
            y + 108,
            width - 300,
            16,
            [247, 250, 255, 120],
        );
        draw_rect(
            &mut image,
            120,
            y + 148,
            width - 420,
            16,
            [247, 250, 255, 80],
        );
        draw_rect(&mut image, 120, y + 208, 180, 22, [154, 168, 188, 120]);
    }
    draw_rect(
        &mut image,
        72,
        height - 180,
        width - 144,
        4,
        [57, 208, 255, 120],
    );
    let small = format!("{app_name} sample screen");
    let _ = small;
    fsutil::atomic_write(path, &encode_png(&image)?)
}

fn encode_png(image: &image::RgbaImage) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut out);
    let encoder = image::codecs::png::PngEncoder::new(&mut cursor);
    image
        .write_with_encoder(encoder)
        .map_err(|source| Error::Image {
            path: PathBuf::from("<generated>"),
            message: source.to_string(),
        })?;
    Ok(out)
}

fn draw_rect(image: &mut image::RgbaImage, x: u32, y: u32, w: u32, h: u32, colour: [u8; 4]) {
    for py in y..(y + h).min(image.height()) {
        for px in x..(x + w).min(image.width()) {
            image.put_pixel(px, py, image::Rgba(colour));
        }
    }
}

fn draw_round_rect(
    image: &mut image::RgbaImage,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    radius: u32,
    colour: [u8; 4],
) {
    for py in y..(y + h).min(image.height()) {
        for px in x..(x + w).min(image.width()) {
            let dx = if px < x + radius {
                (x + radius) as i64 - px as i64
            } else if px > x + w - radius {
                px as i64 - (x + w - radius) as i64
            } else {
                0
            };
            let dy = if py < y + radius {
                (y + radius) as i64 - py as i64
            } else if py > y + h - radius {
                py as i64 - (y + h - radius) as i64
            } else {
                0
            };
            if dx * dx + dy * dy <= (radius as i64) * (radius as i64) {
                image.put_pixel(px, py, image::Rgba(colour));
            }
        }
    }
}

/// Convenience: a brand colour that reacts to the slide theme.
pub fn theme_colours(brand: &crate::config::Brand, dark: bool) -> (Rgba, Rgba, Rgba, Rgba) {
    if dark {
        (brand.background, brand.text, brand.muted, brand.accent)
    } else {
        (Rgba::WHITE, brand.primary, brand.muted, brand.accent)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn init_and_plan_work_together() {
        let dir = tempfile::tempdir().unwrap();
        let project = init(dir.path(), "Demo", "dev.storegen.demo", false).unwrap();
        let plan = project.plan().unwrap();
        assert_eq!(plan.jobs.len(), 3);
        assert_eq!(plan.jobs[0].preset.width, 1080);
        assert!(project.root.join("copy/en-US.toml").is_file());
    }

    #[test]
    fn init_refuses_to_overwrite_without_force() {
        let dir = tempfile::tempdir().unwrap();
        init(dir.path(), "Demo", "dev.storegen.demo", false).unwrap();
        assert!(matches!(
            init(dir.path(), "Demo", "dev.storegen.demo", false),
            Err(Error::Exists { .. })
        ));
    }

    #[test]
    fn plans_generic_and_fastlane_paths() {
        let dir = tempfile::tempdir().unwrap();
        let project = init(dir.path(), "Paths", "dev.storegen.paths", false).unwrap();
        let mut plan = project.plan().unwrap();
        let generic = plan
            .jobs
            .iter()
            .find(|job| job.kind == AssetKind::Screenshot)
            .unwrap();
        assert!(generic.output.starts_with("android/phone/en-US/"));

        let mut project = project;
        project.config.project.output_layout = OutputLayout::Fastlane;
        if let Some(android) = &mut project.config.platform.android {
            android.output_layout = Some(OutputLayout::Fastlane);
        }
        project.config.save(&project.config_path).unwrap();
        let project = Project::load(&project.root).unwrap();
        plan = project.plan().unwrap();
        let fastlane = plan
            .jobs
            .iter()
            .find(|job| job.kind == AssetKind::Screenshot)
            .unwrap();
        assert_eq!(
            fastlane.output,
            PathBuf::from("en-US/images/phoneScreenshots/01.png")
        );
    }

    #[test]
    fn screenshot_paths_fall_back_to_the_default_locale() {
        let root = Path::new("/tmp/storegen-example");
        let locale = Locale::new("de-DE").unwrap();
        let default = Locale::new("en-US").unwrap();
        let path = resolve_screenshot_path(
            root,
            "screenshots/{locale}/home.png",
            Platform::Android,
            "phone",
            &locale,
            &default,
            "home",
        );
        assert!(path.ends_with("screenshots/de-DE/home.png"));

        let dir = tempfile::tempdir().unwrap();
        let en = dir.path().join("screenshots/en-US");
        std::fs::create_dir_all(&en).unwrap();
        std::fs::write(en.join("home.png"), b"x").unwrap();
        let path = resolve_screenshot_path(
            dir.path(),
            "screenshots/{locale}/home.png",
            Platform::Android,
            "phone",
            &locale,
            &default,
            "home",
        );
        assert!(path.ends_with("screenshots/en-US/home.png"));
    }
    #[test]
    fn resolved_screenshot_path_follows_locale_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let project = init(
            &dir.path().join("store-assets"),
            "Path Test",
            "dev.storegen.path",
            false,
        )
        .unwrap();
        let slide = project.config.slides[0].clone();
        let locale = Locale::new("de-DE").unwrap();
        let path = project
            .resolved_screenshot_path(&slide, Platform::Android, "phone", &locale)
            .unwrap()
            .expect("falls back to en-US");
        assert!(path.ends_with("screenshots/android/phone/en-US/home.png"));

        let mut missing = slide;
        missing.screenshot = None;
        missing.screenshots.clear();
        assert!(
            project
                .resolved_screenshot_path(&missing, Platform::Android, "phone", &locale)
                .unwrap()
                .is_none()
        );
    }
    #[test]
    fn promo_plan_uses_landscape_feature_graphic_frames() {
        let dir = tempfile::tempdir().unwrap();
        let project = init(
            &dir.path().join("store-assets"),
            "Promo Test",
            "dev.storegen.promo",
            false,
        )
        .unwrap();
        let normal = project.plan().unwrap();
        let screenshots = normal
            .jobs
            .iter()
            .filter(|job| job.kind == AssetKind::Screenshot)
            .count();
        let promo = project.plan_promo().unwrap();
        assert_eq!(promo.jobs.len(), screenshots);
        assert!(!promo.jobs.is_empty());
        for job in &promo.jobs {
            assert_eq!(job.kind, AssetKind::Promo);
            assert_eq!(job.preset.width, 1920);
            assert_eq!(job.preset.height, 1080);
            assert_eq!(job.slide.template, TemplateKind::FeatureGraphic);
            assert!(job.output.starts_with("android/phone"));
        }
    }
}
