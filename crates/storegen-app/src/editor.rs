// SPDX-License-Identifier: MIT
//! Native Storegen Studio editor built with Rune.
//!
//! The editor owns an in-memory project, a live preview built from the same
//! template views as the CLI renderer, and an autosave boundary. Rendering and
//! validation are delegated to the CLI in a background thread so the window
//! stays responsive.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use rune::{
    App, AppSpec, Color, Cx, El, FileDialogOptions, KeyEvent, Phase, Pixels, ScrollSpec, TextEdit,
    TextStyle, Tx, Waker, col, el, row, spacer, text, text_input,
};
use serde::{Deserialize, Serialize};
use storegen_core::config::{ProjectConfig, SlideConfig};
use storegen_core::copy::{CopyCatalog, is_key};
use storegen_core::error::{Error, Result};
use storegen_core::locale::Locale;
use storegen_core::model::{AssetKind, Platform, RenderJob, TemplateKind};
use storegen_core::project::Project;
use storegen_core::recent::{self, RecentProjects};

use storegen_templates::templates;

const BG: Color = Color {
    r: 0.0027,
    g: 0.0040,
    b: 0.0070,
    a: 1.0,
};
const PANEL: Color = Color {
    r: 0.0040,
    g: 0.0070,
    b: 0.0130,
    a: 1.0,
};
const PANEL_2: Color = Color {
    r: 0.0065,
    g: 0.0110,
    b: 0.0200,
    a: 1.0,
};
const LINE: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 0.09,
};
const TEXT: Color = Color {
    r: 0.93,
    g: 0.96,
    b: 1.0,
    a: 1.0,
};
const MUTED: Color = Color {
    r: 0.55,
    g: 0.63,
    b: 0.73,
    a: 1.0,
};
const ACCENT: Color = Color {
    r: 0.045,
    g: 0.64,
    b: 1.0,
    a: 1.0,
};
const ERROR: Color = Color {
    r: 0.95,
    g: 0.12,
    b: 0.12,
    a: 1.0,
};
const WARNING: Color = Color {
    r: 0.96,
    g: 0.58,
    b: 0.10,
    a: 1.0,
};
const SLIDE_ROW_STEP: f32 = 47.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum TaskKind {
    Capture,
    Render,
    Validate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum QueueStatus {
    Pending,
    Running,
    Done,
    Failed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QueueItem {
    id: u64,
    kind: TaskKind,
    slide_id: Option<String>,
    #[serde(default)]
    platform: Option<String>,
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    locale: Option<String>,
    label: String,
    status: QueueStatus,
    message: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct QueueState {
    items: Vec<QueueItem>,
    next_id: u64,
    running: bool,
    #[serde(default)]
    generation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CanvasMode {
    Isolated,
    Connected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CompareMode {
    Off,
    Split,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DropScope {
    CurrentLocale,
    AllLocales,
}

struct Baseline {
    pixels: Pixels,
    width: f32,
    height: f32,
    slide_id: String,
}

#[derive(Clone, Debug)]
struct ValidationIssueView {
    severity: String,
    code: String,
    message: String,
    slide: Option<String>,
}

#[derive(Clone, Default)]
struct Fields {
    headline: TextEdit,
    subheadline: TextEdit,
    label: TextEdit,
    badge: TextEdit,
}

#[derive(Clone)]
struct Snapshot {
    config: ProjectConfig,
    copy: CopyCatalog,
}

struct EditorInner {
    project: Project,
    platform: Platform,
    device: String,
    locale: Locale,
    deck: Vec<RenderJob>,
    selected: usize,
    preview: Option<storegen_templates::Scene>,
    template: TemplateKind,
    background: String,
    dark: bool,
    drop_over: bool,
    show_safe_area: bool,
    canvas_mode: CanvasMode,
    compare: CompareMode,
    drop_scope: DropScope,
    connected: Vec<(usize, storegen_templates::Scene)>,
    baseline: Option<Baseline>,
    dirty: bool,
    last_edit: f64,
    preview_dirty: bool,
    status: String,
    history: Vec<Snapshot>,
    future: Vec<Snapshot>,
}

pub struct EditorState {
    inner: Option<EditorInner>,
    fields: Fields,
    queue: Arc<Mutex<QueueState>>,
    queue_file: PathBuf,
    validation: Arc<Mutex<Vec<ValidationIssueView>>>,
    last_generation: u64,
    waker: Option<Waker>,
    drag_origin: Option<usize>,
    drag_target: Option<usize>,
    recent: RecentProjects,
    recent_path: Option<PathBuf>,
    cwd_project: Option<PathBuf>,
    launcher_message: String,
    new_project_open: bool,
    new_project_name: TextEdit,
    new_project_parent: Option<PathBuf>,
    new_project_message: String,
}

impl EditorState {
    fn empty() -> Self {
        Self {
            inner: None,
            fields: Fields::default(),
            queue: Arc::new(Mutex::new(QueueState::default())),
            queue_file: PathBuf::new(),
            validation: Arc::new(Mutex::new(Vec::new())),
            last_generation: 0,
            waker: None,
            drag_origin: None,
            drag_target: None,
            recent: RecentProjects::default(),
            recent_path: None,
            cwd_project: None,
            launcher_message: String::new(),
            new_project_open: false,
            new_project_name: TextEdit::new(""),
            new_project_parent: None,
            new_project_message: String::new(),
        }
    }

    fn launcher() -> Self {
        let recent_path = recent::default_path();
        let recent = recent_path
            .as_deref()
            .map(RecentProjects::load)
            .unwrap_or_default();
        let cwd_project = discover_cwd_project();
        Self {
            inner: None,
            fields: Fields::default(),
            queue: Arc::new(Mutex::new(QueueState::default())),
            queue_file: PathBuf::new(),
            validation: Arc::new(Mutex::new(Vec::new())),
            last_generation: 0,
            waker: None,
            drag_origin: None,
            drag_target: None,
            recent,
            recent_path,
            cwd_project,
            launcher_message: String::new(),
            new_project_open: false,
            new_project_name: TextEdit::new(""),
            new_project_parent: std::env::current_dir().ok(),
            new_project_message: String::new(),
        }
    }

    fn load(path: &Path) -> Result<Self> {
        let project = Project::load(path)?;
        let recent_path = recent::default_path();
        let recent = recent_path
            .as_deref()
            .map(RecentProjects::load)
            .unwrap_or_default();
        Self::from_project(project, recent, recent_path)
    }

    fn from_project(
        project: Project,
        mut recent: RecentProjects,
        recent_path: Option<PathBuf>,
    ) -> Result<Self> {
        recent.remember(&project.root, &project.config.project.name);
        let (platform, device, locale) = first_selection(&project)?;
        let mut inner = EditorInner {
            project,
            platform,
            device,
            locale,
            deck: Vec::new(),
            selected: 0,
            preview: None,
            template: TemplateKind::Hero,
            background: "brand".to_string(),
            dark: true,
            drop_over: false,
            show_safe_area: false,
            canvas_mode: CanvasMode::Isolated,
            compare: CompareMode::Off,
            drop_scope: DropScope::CurrentLocale,
            connected: Vec::new(),
            baseline: None,
            dirty: false,
            last_edit: 0.0,
            preview_dirty: true,
            status: "Ready".to_string(),
            history: Vec::new(),
            future: Vec::new(),
        };
        inner.refresh_deck()?;
        let queue_file = inner
            .project
            .root
            .join(".storegen-cache")
            .join("editor-queue.json");
        let queue = load_queue(&queue_file);
        let mut state = Self {
            inner: Some(inner),
            fields: Fields::default(),
            queue: Arc::new(Mutex::new(queue)),
            queue_file,
            validation: Arc::new(Mutex::new(Vec::new())),
            last_generation: 0,
            waker: None,
            drag_origin: None,
            drag_target: None,
            recent,
            recent_path,
            cwd_project: None,
            launcher_message: String::new(),
            new_project_open: false,
            new_project_name: TextEdit::new(""),
            new_project_parent: None,
            new_project_message: String::new(),
        };
        state.sync_from_selection();
        state.rebuild_preview();
        Ok(state)
    }

    fn open_project(&mut self, path: &Path) -> Result<()> {
        let project = Project::load(path)?;
        let waker = self.waker.take();
        let mut state = Self::from_project(project, self.recent.clone(), self.recent_path.clone())?;
        state.waker = waker;
        *self = state;
        self.persist_recent();
        Ok(())
    }

    fn show_launcher(&mut self) {
        self.apply_field_edits(0.0);
        self.save_now();
        let waker = self.waker.take();
        let mut state = Self::launcher();
        state.waker = waker;
        *self = state;
    }

    fn create_project(&mut self, name: &str, parent: &Path) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::Message("project name is required".to_string()));
        }
        let slug = storegen_core::fsutil::slug(name);
        let root = parent.join(&slug);
        let package = format!("dev.storegen.{slug}");
        storegen_core::project::init(&root, name, &package, false)?;
        self.open_project(&root)
    }

    fn import_project(
        &mut self,
        legacy: &Path,
        out: &Path,
    ) -> Result<storegen_import::ImportReport> {
        let report = storegen_import::import(legacy, out, false)?;
        self.open_project(out)?;
        if let Some(inner) = &mut self.inner {
            inner.status = format!("Imported {} slide(s) from {}", report.slides, report.source);
            if !report.unmapped.is_empty() {
                inner
                    .status
                    .push_str(&format!(" · {} unmapped field(s)", report.unmapped.len()));
            }
            if !report.warnings.is_empty() {
                inner
                    .status
                    .push_str(&format!(" · {} warning(s)", report.warnings.len()));
            }
        }
        Ok(report)
    }

    fn persist_recent(&self) {
        if let Some(path) = &self.recent_path {
            // A read-only or missing config directory must not block opening a project.
            let _ = self.recent.save(path);
        }
    }

    fn current_slide_index(&self) -> Option<usize> {
        let inner = self.inner.as_ref()?;
        let id = inner.deck.get(inner.selected)?.slide.id.as_str();
        inner
            .project
            .config
            .slides
            .iter()
            .position(|slide| slide.id == id)
    }

    fn sync_from_selection(&mut self) {
        let Some(inner) = &self.inner else { return };
        let Some(job) = inner.deck.get(inner.selected) else {
            return;
        };
        let Some(slide) = inner.project.config.slide(&job.slide.id) else {
            return;
        };
        let locale = &inner.locale;
        self.fields = Fields {
            headline: TextEdit::new(resolve_text(
                &inner.project.copy,
                locale,
                slide.headline.as_deref(),
            )),
            subheadline: TextEdit::new(resolve_text(
                &inner.project.copy,
                locale,
                slide.subheadline.as_deref(),
            )),
            label: TextEdit::new(resolve_text(
                &inner.project.copy,
                locale,
                slide.label.as_deref(),
            )),
            badge: TextEdit::new(resolve_text(
                &inner.project.copy,
                locale,
                slide.badge.as_deref(),
            )),
        };
    }

    fn select(&mut self, index: usize) {
        let Some(inner) = &mut self.inner else { return };
        if index >= inner.deck.len() {
            return;
        }
        inner.selected = index;
        self.sync_from_selection();
        self.rebuild_preview();
    }

    fn set_platform(&mut self, platform: Platform) {
        let Some(inner) = &mut self.inner else { return };
        if inner.platform == platform {
            return;
        }
        let Some(config) = inner.project.config.platform.get(platform) else {
            return;
        };
        let Some(device) = config.devices.first().cloned() else {
            return;
        };
        let Some(locale) = config.locales.first().cloned() else {
            return;
        };
        inner.platform = platform;
        inner.device = device;
        inner.locale = Locale::new(&locale).unwrap_or_else(|_| Locale::english());
        inner.selected = 0;
        if let Err(error) = inner.refresh_deck() {
            inner.status = format!("Could not switch platform: {error}");
            return;
        }
        self.sync_from_selection();
        self.rebuild_preview();
    }

    fn set_device(&mut self, device: String) {
        let Some(inner) = &mut self.inner else { return };
        if inner.device == device {
            return;
        }
        inner.device = device;
        inner.selected = 0;
        if let Err(error) = inner.refresh_deck() {
            inner.status = format!("Could not switch device: {error}");
            return;
        }
        self.sync_from_selection();
        self.rebuild_preview();
    }

    fn set_locale(&mut self, locale: Locale) {
        let Some(inner) = &mut self.inner else { return };
        if inner.locale == locale {
            return;
        }
        inner.locale = locale;
        inner.selected = 0;
        if let Err(error) = inner.refresh_deck() {
            inner.status = format!("Could not switch locale: {error}");
            return;
        }
        self.sync_from_selection();
        self.rebuild_preview();
    }

    fn rebuild_preview(&mut self) {
        let Some(inner) = &mut self.inner else { return };
        match inner.build_preview() {
            Ok(()) => {}
            Err(error) => {
                inner.status = format!("Preview: {error}");
                inner.preview_dirty = false;
            }
        }
        self.refresh_baseline(false);
    }

    fn refresh_baseline(&mut self, force: bool) {
        let Some(inner) = &mut self.inner else { return };
        let Some(preview) = &inner.preview else {
            return;
        };
        let Some(job) = inner.deck.get(inner.selected) else {
            return;
        };
        let same = inner.baseline.as_ref().is_some_and(|baseline| {
            baseline.slide_id == job.slide.id
                && (baseline.width - preview.width).abs() < 0.5
                && (baseline.height - preview.height).abs() < 0.5
        });
        if same && !force {
            return;
        }
        let path = inner.project.output_root().join(&job.output);
        let Ok(image) = image::open(&path) else {
            inner.baseline = None;
            return;
        };
        let width = preview.width.max(1.0) as u32;
        let height = preview.height.max(1.0) as u32;
        let rgba = image.to_rgba8();
        let rgba = if rgba.width() == width && rgba.height() == height {
            rgba
        } else {
            image::imageops::resize(&rgba, width, height, image::imageops::FilterType::Lanczos3)
        };
        inner.baseline = Some(Baseline {
            pixels: Pixels::from_rgba(width, height, rgba.into_raw()),
            width: preview.width,
            height: preview.height,
            slide_id: job.slide.id.clone(),
        });
    }

    fn apply_field_edits(&mut self, now: f64) -> bool {
        let Some(inner) = &mut self.inner else {
            return false;
        };
        let Some(job) = inner.deck.get(inner.selected) else {
            return false;
        };
        let slide_id = job.slide.id.clone();
        let Some(slide_index) = inner
            .project
            .config
            .slides
            .iter()
            .position(|slide| slide.id == slide_id)
        else {
            return false;
        };
        let locale = inner.locale.clone();
        let current = [
            self.fields.headline.text.clone(),
            self.fields.subheadline.text.clone(),
            self.fields.label.text.clone(),
            self.fields.badge.text.clone(),
        ];

        let slide = &inner.project.config.slides[slide_index];
        let resolved = [
            resolve_text(&inner.project.copy, &locale, slide.headline.as_deref()),
            resolve_text(&inner.project.copy, &locale, slide.subheadline.as_deref()),
            resolve_text(&inner.project.copy, &locale, slide.label.as_deref()),
            resolve_text(&inner.project.copy, &locale, slide.badge.as_deref()),
        ];
        if current == resolved {
            return false;
        }

        inner.push_history();
        for (field, value) in [
            (Field::Headline, current[0].clone()),
            (Field::Subheadline, current[1].clone()),
            (Field::Label, current[2].clone()),
            (Field::Badge, current[3].clone()),
        ] {
            apply_field(
                &mut inner.project.config.slides[slide_index],
                &mut inner.project.copy,
                &locale,
                field,
                &value,
            );
        }
        inner.dirty = true;
        inner.last_edit = now;
        inner.preview_dirty = true;
        inner.status = "Editing…".to_string();
        true
    }

    fn set_template(&mut self, template: TemplateKind) {
        let Some(index) = self.current_slide_index() else {
            return;
        };
        let Some(inner) = &mut self.inner else { return };
        inner.push_history();
        if let Some(slide) = inner.project.config.slides.get_mut(index) {
            slide.template = template.as_str().to_string();
        }
        inner.template = template;
        inner.dirty = true;
        inner.preview_dirty = true;
        inner.last_edit = 0.0;
        inner.status = format!("Template: {}", template.as_str());
        if let Err(error) = inner.refresh_deck() {
            inner.status = format!("Template: {error}");
        }
        self.sync_from_selection();
        self.rebuild_preview();
    }

    fn set_background(&mut self, background: &str) {
        let Some(index) = self.current_slide_index() else {
            return;
        };
        let Some(inner) = &mut self.inner else { return };
        inner.push_history();
        if let Some(slide) = inner.project.config.slides.get_mut(index) {
            slide.background = Some(background.to_string());
            slide.theme = match background {
                "light" => Some("light".to_string()),
                "dark" => Some("dark".to_string()),
                _ => slide.theme.clone(),
            };
        }
        inner.background = background.to_string();
        if background == "light" {
            inner.dark = false;
        } else if background == "dark" {
            inner.dark = true;
        }
        inner.dirty = true;
        inner.preview_dirty = true;
        inner.last_edit = 0.0;
        self.rebuild_preview();
    }

    fn toggle_theme(&mut self) {
        let Some(index) = self.current_slide_index() else {
            return;
        };
        let Some(inner) = &mut self.inner else { return };
        inner.push_history();
        let next = !inner.dark;
        if let Some(slide) = inner.project.config.slides.get_mut(index) {
            slide.theme = Some(if next { "dark" } else { "light" }.to_string());
        }
        inner.dark = next;
        inner.dirty = true;
        inner.preview_dirty = true;
        inner.last_edit = 0.0;
        self.rebuild_preview();
    }

    fn move_selected(&mut self, delta: isize) {
        let Some(index) = self.current_slide_index() else {
            return;
        };
        let Some(inner) = &mut self.inner else { return };
        let target = index as isize + delta;
        if target < 0 || target as usize >= inner.project.config.slides.len() {
            return;
        }
        inner.push_history();
        inner.project.config.slides.swap(index, target as usize);
        inner.dirty = true;
        if let Err(error) = inner.refresh_deck() {
            inner.status = format!("Reorder: {error}");
            return;
        }
        if let Some(inner) = &mut self.inner {
            inner.status = "Slide order changed".to_string();
        }
        self.sync_from_selection();
        self.rebuild_preview();
    }

    fn begin_slide_drag(&mut self, index: usize) {
        if self.inner.is_none() {
            return;
        }
        self.select(index);
        self.drag_origin = Some(index);
        self.drag_target = Some(index);
    }

    fn update_slide_drag(&mut self, drag: &rune::Drag) {
        let Some(inner) = &self.inner else {
            return;
        };
        let Some(origin) = self.drag_origin else {
            return;
        };
        self.drag_target = Some(drag_target_index(origin, drag.dy, inner.deck.len()));
    }

    fn finish_slide_drag(&mut self, drag: &rune::Drag) {
        let Some(origin) = self.drag_origin.take() else {
            return;
        };
        let target = self.drag_target.take().unwrap_or(origin);
        if drag.cancelled() || target == origin {
            return;
        }
        self.move_slide_to(origin, target);
    }

    fn move_slide_to(&mut self, from: usize, to: usize) {
        let Some(inner) = &self.inner else { return };
        let Some(from_id) = inner.deck.get(from).map(|job| job.slide.id.clone()) else {
            return;
        };
        let Some(to_id) = inner.deck.get(to).map(|job| job.slide.id.clone()) else {
            return;
        };
        let Some(from_index) = inner
            .project
            .config
            .slides
            .iter()
            .position(|slide| slide.id == from_id)
        else {
            return;
        };
        let Some(to_index) = inner
            .project
            .config
            .slides
            .iter()
            .position(|slide| slide.id == to_id)
        else {
            return;
        };
        if from_index == to_index {
            return;
        }
        let Some(inner) = &mut self.inner else { return };
        inner.push_history();
        let slide = inner.project.config.slides.remove(from_index);
        inner.project.config.slides.insert(to_index, slide);
        inner.dirty = true;
        inner.last_edit = 0.0;
        if let Err(error) = inner.refresh_deck() {
            inner.status = format!("Reorder: {error}");
            return;
        }
        if let Some(position) = inner.deck.iter().position(|job| job.slide.id == from_id) {
            inner.selected = position;
        }
        inner.status = "Slide order changed".to_string();
        self.sync_from_selection();
        self.rebuild_preview();
    }

    fn reveal_screenshot(&mut self) {
        let Some(inner) = &self.inner else { return };
        let Some(job) = inner.deck.get(inner.selected) else {
            return;
        };
        let Some(slide) = inner.project.config.slide(&job.slide.id) else {
            return;
        };
        let result = inner.project.resolved_screenshot_path(
            slide,
            inner.platform,
            &inner.device,
            &inner.locale,
        );
        let message = match result {
            Ok(Some(path)) => match open_path(&path) {
                Ok(()) => "Opened screenshot".to_string(),
                Err(error) => format!("Could not open {}: {error}", path.display()),
            },
            Ok(None) => "No screenshot file for this locale; render will fall back".to_string(),
            Err(error) => format!("Could not resolve screenshot: {error}"),
        };
        if let Some(inner) = &mut self.inner {
            inner.status = message;
        }
    }

    fn clear_screenshot(&mut self) {
        let Some(inner) = &mut self.inner else { return };
        let Some(job) = inner.deck.get(inner.selected) else {
            return;
        };
        let Some(index) = inner
            .project
            .config
            .slides
            .iter()
            .position(|slide| slide.id == job.slide.id)
        else {
            return;
        };
        if inner.project.config.slides[index].screenshot.is_none()
            && inner.project.config.slides[index].screenshots.is_empty()
        {
            inner.status = "This slide has no screenshot".to_string();
            return;
        }
        inner.push_history();
        inner.project.config.slides[index].screenshot = None;
        inner.project.config.slides[index].screenshots.clear();
        inner.dirty = true;
        inner.preview_dirty = true;
        inner.last_edit = 0.0;
        if let Err(error) = inner.refresh_deck() {
            inner.status = format!("Clear screenshot: {error}");
            return;
        }
        inner.status = "Screenshot cleared; the file is still on disk".to_string();
        self.rebuild_preview();
    }
    fn duplicate_slide(&mut self) {
        let Some(index) = self.current_slide_index() else {
            return;
        };
        let Some(inner) = &mut self.inner else { return };
        let Some(source) = inner.project.config.slides.get(index).cloned() else {
            return;
        };
        let mut id = format!("{}-copy", source.id);
        let mut counter = 2;
        while inner.project.config.slide(&id).is_some() {
            id = format!("{}-copy-{counter}", source.id);
            counter += 1;
        }
        let mut copy = source;
        copy.id = id;
        inner.push_history();
        inner.project.config.slides.insert(index + 1, copy);
        inner.dirty = true;
        if let Err(error) = inner.refresh_deck() {
            inner.status = format!("Duplicate: {error}");
            return;
        }
        self.sync_from_selection();
        self.rebuild_preview();
    }

    fn delete_slide(&mut self) {
        let Some(index) = self.current_slide_index() else {
            return;
        };
        let Some(inner) = &mut self.inner else { return };
        if inner.project.config.slides.len() <= 1 {
            inner.status = "A project needs at least one slide".to_string();
            return;
        }
        inner.push_history();
        inner.project.config.slides.remove(index);
        inner.dirty = true;
        if let Err(error) = inner.refresh_deck() {
            inner.status = format!("Delete: {error}");
            return;
        }
        self.sync_from_selection();
        self.rebuild_preview();
    }

    fn undo(&mut self) {
        let Some(inner) = &mut self.inner else { return };
        let Some(previous) = inner.history.pop() else {
            return;
        };
        inner.future.push(inner.snapshot());
        inner.project.config = previous.config;
        inner.project.copy = previous.copy;
        inner.dirty = true;
        inner.last_edit = 0.0;
        if let Err(error) = inner.refresh_deck() {
            inner.status = format!("Undo: {error}");
            return;
        }
        self.sync_from_selection();
        self.rebuild_preview();
        if let Some(inner) = &mut self.inner {
            inner.status = "Undo".to_string();
        }
    }

    fn redo(&mut self) {
        let Some(inner) = &mut self.inner else { return };
        let Some(next) = inner.future.pop() else {
            return;
        };
        inner.history.push(inner.snapshot());
        inner.project.config = next.config;
        inner.project.copy = next.copy;
        inner.dirty = true;
        inner.last_edit = 0.0;
        if let Err(error) = inner.refresh_deck() {
            inner.status = format!("Redo: {error}");
            return;
        }
        self.sync_from_selection();
        self.rebuild_preview();
        if let Some(inner) = &mut self.inner {
            inner.status = "Redo".to_string();
        }
    }

    fn save_now(&mut self) {
        let Some(inner) = &mut self.inner else { return };
        if !inner.dirty {
            return;
        }
        match inner.save() {
            Ok(()) => inner.status = "Saved".to_string(),
            Err(error) => inner.status = format!("Save failed: {error}"),
        }
    }

    fn enqueue_render_all(&mut self) {
        let slides = self
            .inner
            .as_ref()
            .map(|inner| {
                inner
                    .deck
                    .iter()
                    .map(|job| Some(job.slide.id.clone()))
                    .collect()
            })
            .unwrap_or_default();
        self.enqueue(TaskKind::Render, slides);
    }

    fn enqueue_render_selected(&mut self) {
        let slide = self.current_slide_index().and_then(|index| {
            self.inner.as_ref().and_then(|inner| {
                inner
                    .project
                    .config
                    .slides
                    .get(index)
                    .map(|slide| slide.id.clone())
            })
        });
        self.enqueue(TaskKind::Render, vec![slide]);
    }

    fn enqueue_validate(&mut self) {
        self.enqueue(TaskKind::Validate, vec![None]);
    }

    fn enqueue_capture_selected(&mut self) {
        let slide = self.current_slide_index().and_then(|index| {
            self.inner.as_ref().and_then(|inner| {
                inner
                    .project
                    .config
                    .slides
                    .get(index)
                    .map(|slide| slide.id.clone())
            })
        });
        self.enqueue(TaskKind::Capture, vec![slide]);
    }

    fn enqueue(&mut self, kind: TaskKind, slides: Vec<Option<String>>) {
        self.apply_field_edits(0.0);
        if self.inner.as_ref().is_some_and(|inner| inner.dirty)
            && let Some(inner) = &mut self.inner
            && let Err(error) = inner.save()
        {
            inner.status = format!("Save before queue failed: {error}");
            return;
        }
        let Some(inner) = &self.inner else { return };
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(error) => {
                if let Some(inner) = &mut self.inner {
                    inner.status = format!("Could not find the storegen binary: {error}");
                }
                return;
            }
        };
        let root = inner.project.root.clone();
        let platform = inner.platform.as_str().to_string();
        let device = inner.device.clone();
        let locale = inner.locale.as_str().to_string();
        let (queued, start) = {
            let Ok(mut queue) = self.queue.lock() else {
                return;
            };
            let mut queued = 0;
            for slide in slides {
                let label = match (kind, &slide) {
                    (TaskKind::Validate, _) => "Validate".to_string(),
                    (TaskKind::Capture, Some(id)) => format!("Capture {id}"),
                    (TaskKind::Capture, None) => "Capture".to_string(),
                    (TaskKind::Render, Some(id)) => format!("Render {id}"),
                    (TaskKind::Render, None) => "Render".to_string(),
                };
                let id = queue.next_id;
                queue.items.push(QueueItem {
                    id,
                    kind,
                    slide_id: slide,
                    platform: Some(platform.clone()),
                    device: Some(device.clone()),
                    locale: Some(locale.clone()),
                    label,
                    status: QueueStatus::Pending,
                    message: String::new(),
                });
                queue.next_id += 1;
                queued += 1;
            }
            queue.generation += 1;
            if queued == 0 {
                (0, false)
            } else if queue.running {
                (queued, false)
            } else {
                queue.running = true;
                (queued, true)
            }
        };
        save_queue(&self.queue_file, &self.queue);
        if let Some(inner) = &mut self.inner {
            inner.status = if queued == 0 {
                "Nothing queued".to_string()
            } else {
                format!("Queued {queued} job(s)")
            };
        }
        if start {
            let queue = self.queue.clone();
            let queue_file = self.queue_file.clone();
            let validation = self.validation.clone();
            let waker = self.waker.clone();
            std::thread::spawn(move || {
                process_queue(exe, root, queue, queue_file, validation, waker);
            });
        }
    }

    fn retry_queue_item(&mut self, id: u64) {
        let Some(inner) = &self.inner else { return };
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(error) => {
                if let Some(inner) = &mut self.inner {
                    inner.status = format!("Could not find the storegen binary: {error}");
                }
                return;
            }
        };
        let start = {
            let Ok(mut queue) = self.queue.lock() else {
                return;
            };
            if let Some(item) = queue.items.iter_mut().find(|item| item.id == id) {
                if item.status != QueueStatus::Failed {
                    return;
                }
                item.status = QueueStatus::Pending;
                item.message.clear();
                queue.generation += 1;
            }
            if queue
                .items
                .iter()
                .any(|item| item.status == QueueStatus::Pending)
                && !queue.running
            {
                queue.running = true;
                true
            } else {
                false
            }
        };
        save_queue(&self.queue_file, &self.queue);
        if start {
            let root = inner.project.root.clone();
            let queue = self.queue.clone();
            let queue_file = self.queue_file.clone();
            let validation = self.validation.clone();
            let waker = self.waker.clone();
            std::thread::spawn(move || {
                process_queue(exe, root, queue, queue_file, validation, waker);
            });
        }
    }

    fn clear_finished_queue(&mut self) {
        if let Ok(mut queue) = self.queue.lock() {
            queue
                .items
                .retain(|item| !matches!(item.status, QueueStatus::Done | QueueStatus::Failed));
            queue.generation += 1;
        }
        save_queue(&self.queue_file, &self.queue);
    }

    fn select_slide_id(&mut self, slide_id: &str) {
        let Some(inner) = &self.inner else { return };
        if let Some(index) = inner.deck.iter().position(|job| job.slide.id == slide_id) {
            self.select(index);
        }
    }

    fn set_canvas_mode(&mut self, mode: CanvasMode) {
        if let Some(inner) = &mut self.inner {
            inner.canvas_mode = mode;
        }
        self.rebuild_preview();
    }

    fn set_compare_mode(&mut self, mode: CompareMode) {
        if let Some(inner) = &mut self.inner {
            inner.compare = mode;
        }
    }

    fn set_drop_scope(&mut self, scope: DropScope) {
        if let Some(inner) = &mut self.inner {
            inner.drop_scope = scope;
        }
    }

    fn toggle_safe_area(&mut self) {
        if let Some(inner) = &mut self.inner {
            inner.show_safe_area = !inner.show_safe_area;
        }
    }

    fn handle_dropped_screenshot(&mut self, files: &[std::path::PathBuf]) {
        let Some(file) = files.first() else { return };
        let extension = file
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase());
        let Some(extension) =
            extension.filter(|ext| matches!(ext.as_str(), "png" | "jpg" | "jpeg"))
        else {
            if let Some(inner) = &mut self.inner {
                inner.status = "Drop a PNG or JPEG screenshot".to_string();
            }
            return;
        };
        let bytes = match std::fs::read(file) {
            Ok(bytes) => bytes,
            Err(error) => {
                if let Some(inner) = &mut self.inner {
                    inner.status = format!("Could not read {}: {error}", file.display());
                }
                return;
            }
        };
        if bytes.len() > 64 * 1024 * 1024 {
            if let Some(inner) = &mut self.inner {
                inner.status = "Screenshot is larger than 64 MB".to_string();
            }
            return;
        }
        let Some(index) = self.current_slide_index() else {
            return;
        };
        let Some(inner) = &mut self.inner else { return };
        let slide_id = inner
            .project
            .config
            .slides
            .get(index)
            .map(|slide| slide.id.clone())
            .unwrap_or_else(|| "screenshot".to_string());
        let platform = inner.platform.as_str().to_string();
        let device = inner.device.clone();
        let current_locale = inner.locale.as_str().to_string();
        let old_spec = inner
            .project
            .config
            .slides
            .get(index)
            .and_then(|slide| slide.screenshot.clone());
        let per_locale = old_spec
            .as_deref()
            .is_some_and(|spec| spec.contains("{locale}"));
        let scope = inner.drop_scope;

        if scope == DropScope::CurrentLocale {
            if !per_locale {
                inner.status =
                    "This slide uses a fixed screenshot path; choose All locales instead"
                        .to_string();
                return;
            }
            let spec = old_spec.unwrap_or_default();
            let rendered = spec
                .replace("{platform}", &platform)
                .replace("{device}", &device)
                .replace("{locale}", &current_locale)
                .replace("{slide}", &slide_id)
                .replace("{id}", &slide_id);
            let destination = match inner.project.asset_path(&rendered) {
                Ok(destination) => destination,
                Err(error) => {
                    inner.status = format!("Screenshot path rejected: {error}");
                    return;
                }
            };
            if let Err(error) = storegen_core::fsutil::atomic_write(&destination, &bytes) {
                inner.status = format!("Could not write screenshot: {error}");
                return;
            }
            inner.dirty = true;
            inner.preview_dirty = true;
            inner.last_edit = 0.0;
            inner.drop_over = false;
            inner.status = format!("Screenshot replaced for {current_locale}");
            self.rebuild_preview();
            return;
        }

        let locales = inner
            .project
            .config
            .platform
            .get(inner.platform)
            .map(|config| config.locales.clone())
            .filter(|locales| !locales.is_empty())
            .unwrap_or_else(|| vec![current_locale.clone()]);
        let file_name = format!("{}.{}", storegen_core::fsutil::slug(&slide_id), extension);
        let template = format!("screenshots/{platform}/{device}/{{locale}}/{file_name}");
        inner.push_history();
        for locale in locales {
            let rendered = format!("screenshots/{platform}/{device}/{locale}/{file_name}");
            let destination = match inner.project.asset_path(&rendered) {
                Ok(destination) => destination,
                Err(error) => {
                    inner.status = format!("Screenshot path rejected: {error}");
                    return;
                }
            };
            if let Err(error) = storegen_core::fsutil::atomic_write(&destination, &bytes) {
                inner.status = format!("Could not write screenshot: {error}");
                return;
            }
        }
        if let Some(slide) = inner.project.config.slides.get_mut(index) {
            slide.screenshot = Some(template);
        }
        inner.dirty = true;
        inner.preview_dirty = true;
        inner.last_edit = 0.0;
        inner.drop_over = false;
        inner.status = format!("Screenshot replaced from {}", file.display());
        self.rebuild_preview();
    }

    fn open_output(&mut self) {
        let Some(inner) = &self.inner else { return };
        let output = inner.project.output_root();
        if let Err(error) = open_path(&output)
            && let Some(inner) = &mut self.inner
        {
            inner.status = format!("Could not open {}: {error}", output.display());
        }
    }
}

impl EditorInner {
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            config: self.project.config.clone(),
            copy: self.project.copy.clone(),
        }
    }

    fn push_history(&mut self) {
        self.history.push(self.snapshot());
        if self.history.len() > 80 {
            self.history.remove(0);
        }
        self.future.clear();
    }

    fn current_slide_id(&self) -> Option<String> {
        self.deck.get(self.selected).map(|job| job.slide.id.clone())
    }

    fn refresh_deck(&mut self) -> Result<()> {
        let keep = self.current_slide_id();
        let plan = self.project.plan()?;
        let deck: Vec<RenderJob> = plan
            .jobs
            .into_iter()
            .filter(|job| {
                job.platform == self.platform
                    && job.locale == self.locale
                    && (job.kind != storegen_core::model::AssetKind::Screenshot
                        || job.device == self.device)
            })
            .collect();
        if deck.is_empty() {
            return Err(Error::Message(format!(
                "no slides for {} {} {}",
                self.platform.as_str(),
                self.device,
                self.locale.as_str()
            )));
        }
        self.selected = keep
            .and_then(|id| deck.iter().position(|job| job.slide.id == id))
            .unwrap_or(0);
        self.deck = deck;
        self.sync_style_from_slide();
        Ok(())
    }

    fn sync_style_from_slide(&mut self) {
        let Some(job) = self.deck.get(self.selected) else {
            return;
        };
        let Some(slide) = self.project.config.slide(&job.slide.id) else {
            return;
        };
        self.template = slide.template_kind().unwrap_or(TemplateKind::Hero);
        self.background = slide
            .background
            .clone()
            .unwrap_or_else(|| "brand".to_string());
        self.dark = match slide.theme.as_deref() {
            Some("light") => false,
            Some("dark") => true,
            _ => self.project.config.theme.dark,
        };
    }

    fn build_preview(&mut self) -> Result<()> {
        let slide_id = self
            .current_slide_id()
            .ok_or_else(|| Error::Message("no selected slide".to_string()))?;
        let plan = self.project.plan()?;
        let job = plan
            .jobs
            .iter()
            .find(|job| {
                job.slide.id == slide_id
                    && job.platform == self.platform
                    && job.locale == self.locale
                    && (job.kind != storegen_core::model::AssetKind::Screenshot
                        || job.device == self.device)
            })
            .or_else(|| plan.jobs.iter().find(|job| job.slide.id == slide_id))
            .cloned()
            .ok_or_else(|| Error::Message(format!("no render job for slide {slide_id}")))?;
        let mut job = job;
        let scale = (330.0 / job.preset.width as f32).min(560.0 / job.preset.height as f32);
        job.preset.width = (job.preset.width as f32 * scale).round().max(1.0) as u32;
        job.preset.height = (job.preset.height as f32 * scale).round().max(1.0) as u32;
        self.preview = Some(storegen_templates::Scene::build(&self.project, &job)?);
        self.connected.clear();
        if self.canvas_mode == CanvasMode::Connected {
            let target_height = self
                .preview
                .as_ref()
                .map(|scene| scene.height)
                .unwrap_or(560.0);
            let start = self.selected.saturating_sub(1);
            let end = (self.selected + 1).min(self.deck.len().saturating_sub(1));
            for index in start..=end {
                let Some(next) = self.deck.get(index).cloned() else {
                    continue;
                };
                if next.kind != storegen_core::model::AssetKind::Screenshot {
                    continue;
                }
                let mut next = next;
                let scale = target_height / next.preset.height as f32;
                next.preset.width = (next.preset.width as f32 * scale).round().max(1.0) as u32;
                next.preset.height = (next.preset.height as f32 * scale).round().max(1.0) as u32;
                if let Ok(scene) = storegen_templates::Scene::build(&self.project, &next) {
                    self.connected.push((index, scene));
                }
            }
        }
        self.preview_dirty = false;
        Ok(())
    }

    fn save(&mut self) -> Result<()> {
        self.project.config.save(&self.project.config_path)?;
        let copy_dir = self.project.root.join("copy");
        let locales: Vec<String> = self.project.copy.locales().cloned().collect();
        for tag in locales {
            let locale = Locale::new(&tag)?;
            self.project.copy.save(&copy_dir, &locale)?;
        }
        self.dirty = false;
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Field {
    Headline,
    Subheadline,
    Label,
    Badge,
}

fn discover_cwd_project() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    if cwd.join("project.toml").is_file() {
        return Some(cwd);
    }
    let nested = cwd.join("store-assets");
    if nested.join("project.toml").is_file() {
        return Some(nested);
    }
    None
}

fn first_selection(project: &Project) -> Result<(Platform, String, Locale)> {
    let platforms = project.config.enabled_platforms();
    let (platform, config) = platforms
        .first()
        .ok_or_else(|| Error::Message("project has no enabled platform".to_string()))?;
    let device = config
        .devices
        .first()
        .cloned()
        .ok_or_else(|| Error::Message("platform has no devices".to_string()))?;
    let locale_tag = config
        .locales
        .first()
        .cloned()
        .ok_or_else(|| Error::Message("platform has no locales".to_string()))?;
    Ok((*platform, device, Locale::new(&locale_tag)?))
}

fn resolve_text(copy: &CopyCatalog, locale: &Locale, value: Option<&str>) -> String {
    value
        .map(|value| copy.resolve(locale, value))
        .unwrap_or_default()
}

fn apply_field(
    slide: &mut SlideConfig,
    copy: &mut CopyCatalog,
    locale: &Locale,
    field: Field,
    value: &str,
) {
    let slot = match field {
        Field::Headline => &mut slide.headline,
        Field::Subheadline => &mut slide.subheadline,
        Field::Label => &mut slide.label,
        Field::Badge => &mut slide.badge,
    };
    if let Some(key) = slot.clone().filter(|key| is_key(key)) {
        copy.insert(locale, key, value);
    } else {
        *slot = (!value.trim().is_empty()).then(|| value.to_string());
    }
}

fn drag_target_index(origin: usize, dy: f32, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let offset = (dy / SLIDE_ROW_STEP).round() as isize;
    (origin as isize + offset).clamp(0, len as isize - 1) as usize
}

fn open_path(path: &Path) -> std::io::Result<()> {
    let command = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    Command::new(command).arg(path).spawn().map(|_| ())
}

fn load_queue(path: &Path) -> QueueState {
    let mut queue: QueueState = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    queue.running = false;
    for item in &mut queue.items {
        if item.status == QueueStatus::Running {
            item.status = QueueStatus::Pending;
        }
    }
    queue.generation = queue.generation.saturating_add(1);
    queue
}

fn save_queue(path: &Path, queue: &Arc<Mutex<QueueState>>) {
    let Ok(state) = queue.lock() else { return };
    let Ok(text) = serde_json::to_string_pretty(&*state) else {
        return;
    };
    let _ = storegen_core::fsutil::atomic_write(path, format!("{text}\n").as_bytes());
}

fn process_queue(
    exe: PathBuf,
    root: PathBuf,
    queue: Arc<Mutex<QueueState>>,
    queue_file: PathBuf,
    validation: Arc<Mutex<Vec<ValidationIssueView>>>,
    waker: Option<Waker>,
) {
    loop {
        let item = {
            let Ok(mut state) = queue.lock() else { return };
            let Some(item) = state
                .items
                .iter_mut()
                .find(|item| item.status == QueueStatus::Pending)
            else {
                state.running = false;
                state.generation = state.generation.saturating_add(1);
                drop(state);
                save_queue(&queue_file, &queue);
                if let Some(waker) = &waker {
                    waker();
                }
                return;
            };
            item.status = QueueStatus::Running;
            let item = item.clone();
            state.generation = state.generation.saturating_add(1);
            item
        };
        save_queue(&queue_file, &queue);
        if let Some(waker) = &waker {
            waker();
        }

        let (ok, message, issues) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_queue_item(&exe, &root, &item)
        }))
        .unwrap_or_else(|_| {
            (
                false,
                "Command failed: internal error".to_string(),
                Vec::new(),
            )
        });

        if !issues.is_empty()
            && let Ok(mut current) = validation.lock()
        {
            *current = issues;
        }

        if let Ok(mut state) = queue.lock() {
            if let Some(current) = state.items.iter_mut().find(|entry| entry.id == item.id) {
                current.status = if ok {
                    QueueStatus::Done
                } else {
                    QueueStatus::Failed
                };
                current.message = message;
            }
            state.generation = state.generation.saturating_add(1);
        }
        save_queue(&queue_file, &queue);
        if let Some(waker) = &waker {
            waker();
        }
    }
}

fn run_queue_item(
    exe: &Path,
    root: &Path,
    item: &QueueItem,
) -> (bool, String, Vec<ValidationIssueView>) {
    let mut command = Command::new(exe);
    match item.kind {
        TaskKind::Capture => {
            command
                .args(["capture", "--project"])
                .arg(root)
                .arg("--json");
            if let Some(slide) = &item.slide_id {
                command.arg("--only").arg(slide);
            }
            if let Some(platform) = &item.platform {
                command.arg("--platform").arg(platform);
            }
            if let Some(device) = &item.device {
                command.arg("--device").arg(device);
            }
            if let Some(locale) = &item.locale {
                command.arg("--locale").arg(locale);
            }
        }
        TaskKind::Render => {
            command
                .args(["render", "--project"])
                .arg(root)
                .arg("--force")
                .arg("--merge-manifest");
            if let Some(slide) = &item.slide_id {
                command.arg("--only").arg(slide);
            }
        }
        TaskKind::Validate => {
            command
                .args(["validate", "--project"])
                .arg(root)
                .arg("--strict")
                .arg("--json");
        }
    }
    match command.output() {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let ok = output.status.success();
            let issues = if item.kind == TaskKind::Validate {
                parse_validation(&stdout)
            } else {
                Vec::new()
            };
            let mut message = if ok {
                match item.kind {
                    TaskKind::Capture => "Capture complete".to_string(),
                    TaskKind::Render => "Render complete".to_string(),
                    TaskKind::Validate => "Validation complete".to_string(),
                }
            } else if item.kind == TaskKind::Validate {
                let errors = issues
                    .iter()
                    .filter(|issue| issue.severity == "error")
                    .count();
                let warnings = issues.len().saturating_sub(errors);
                format!("Validation failed: {errors} error(s), {warnings} warning(s)")
            } else {
                "Command failed".to_string()
            };
            if item.kind == TaskKind::Capture && ok {
                if let Ok(value) = serde_json::from_str::<serde_json::Value>(stdout.trim())
                    && let Some(path) = value
                        .get("capture")
                        .and_then(|capture| capture.get("path"))
                        .and_then(serde_json::Value::as_str)
                {
                    message = format!("Captured {path}");
                }
            } else if !stdout.trim().is_empty() && item.kind == TaskKind::Render {
                message.push_str(" · ");
                message.push_str(stdout.trim());
            }
            if !stderr.trim().is_empty() {
                message.push_str(" · ");
                message.push_str(stderr.trim());
            }
            if message.len() > 800 {
                message = message
                    .chars()
                    .rev()
                    .take(800)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect();
            }
            (ok, message, issues)
        }
        Err(error) => (false, format!("Could not run the CLI: {error}"), Vec::new()),
    }
}

fn parse_validation(stdout: &str) -> Vec<ValidationIssueView> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(stdout.trim()) else {
        return Vec::new();
    };
    value
        .get("report")
        .and_then(|report| report.get("issues"))
        .and_then(serde_json::Value::as_array)
        .map(|issues| {
            issues
                .iter()
                .filter_map(|issue| {
                    Some(ValidationIssueView {
                        severity: issue.get("severity")?.as_str()?.to_string(),
                        code: issue.get("code")?.as_str()?.to_string(),
                        message: issue.get("message")?.as_str()?.to_string(),
                        slide: issue
                            .get("slide")
                            .and_then(serde_json::Value::as_str)
                            .map(ToOwned::to_owned),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn setup(state: &mut EditorState, waker: Waker) {
    state.waker = Some(waker);
}

fn close(state: &mut EditorState, _: &mut Tx) {
    state.apply_field_edits(0.0);
    state.save_now();
}

fn on_key(state: &mut EditorState, event: &KeyEvent, _: &mut Tx) -> bool {
    if event.is_command('s') {
        state.apply_field_edits(0.0);
        state.save_now();
        return true;
    }
    if event.is_command('z') {
        if event.mods.shift {
            state.redo();
        } else {
            state.undo();
        }
        return true;
    }
    if event.is_command('r') {
        state.rebuild_preview();
        return true;
    }
    false
}

fn poll(state: &mut EditorState, now: f64, _: &mut Tx) -> bool {
    let mut changed = false;
    let generation = state
        .queue
        .lock()
        .map(|queue| queue.generation)
        .unwrap_or(0);
    if generation != state.last_generation {
        state.last_generation = generation;
        changed = true;
        let running = state
            .queue
            .lock()
            .map(|queue| queue.running)
            .unwrap_or(false);
        if !running {
            state.refresh_baseline(true);
            if let Some(inner) = &mut state.inner {
                inner.preview_dirty = true;
            }
        }
    }

    if state.apply_field_edits(now) {
        changed = true;
    }

    let preview_due = state
        .inner
        .as_ref()
        .is_some_and(|inner| inner.preview_dirty && now - inner.last_edit > 0.18);
    if preview_due {
        state.rebuild_preview();
        changed = true;
    }

    let save_due = state
        .inner
        .as_ref()
        .is_some_and(|inner| inner.dirty && now - inner.last_edit > 0.65);
    if save_due {
        state.save_now();
        changed = true;
    }
    changed
}

fn launcher_view(state: &EditorState) -> El {
    let mut projects = col().w_full().gap(6.0);
    if let Some(cwd) = &state.cwd_project {
        let path = cwd.clone();
        projects = projects.child(project_row(
            "recent-current".to_string(),
            "Open current folder",
            &cwd.display().to_string(),
            move |s| {
                if let Err(error) = s.open_project(&path) {
                    s.launcher_message = format!("Could not open {}: {error}", path.display());
                }
            },
        ));
    }
    for (index, entry) in state.recent.projects.iter().enumerate() {
        let path = entry.path.clone();
        projects = projects.child(project_row(
            format!("recent-{index}"),
            &entry.name,
            &entry.path.display().to_string(),
            move |s| {
                if let Err(error) = s.open_project(&path) {
                    s.launcher_message = format!("Could not open {}: {error}", path.display());
                }
            },
        ));
    }
    if state.cwd_project.is_none() && state.recent.projects.is_empty() {
        projects = projects.child(
            text("No recent projects yet.")
                .font(TextStyle::new(12.0, 450.0))
                .color(MUTED),
        );
    }

    let mut card = col()
        .w(720.0)
        .gap(10.0)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(
                    text("storegen")
                        .font(TextStyle::new(26.0, 750.0))
                        .color(TEXT),
                )
                .child(
                    text("studio")
                        .font(TextStyle::new(13.0, 600.0))
                        .color(ACCENT),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text("Open a project")
                        .font(TextStyle::new(20.0, 650.0))
                        .color(TEXT)
                        .grow(1.0),
                )
                .child(action_tx("New project…", false, true, |s, _| {
                    s.new_project_open = !s.new_project_open;
                    s.new_project_message.clear();
                }))
                .child(action_tx("Import deck…", false, true, |_s, tx| {
                    tx.open_file(
                        FileDialogOptions {
                            title: "Import app-store-screenshots.json".to_string(),
                            ..Default::default()
                        }
                        .filter("JSON", &["json"]),
                        |s: &mut EditorState, result, tx| match result {
                            Ok(Some(legacy)) => {
                                let directory =
                                    legacy.parent().map(|path| path.to_path_buf());
                                tx.open_folder(
                                    FileDialogOptions {
                                        title: "Choose an output folder".to_string(),
                                        directory,
                                        ..Default::default()
                                    },
                                    move |s: &mut EditorState, result, _| match result {
                                        Ok(Some(out)) => {
                                            if let Err(error) =
                                                s.import_project(&legacy, &out)
                                            {
                                                s.launcher_message =
                                                    format!("Import failed: {error}");
                                            }
                                        }
                                        Ok(None) => {}
                                        Err(error) => {
                                            s.launcher_message =
                                                format!("Folder picker failed: {error}");
                                        }
                                    },
                                );
                            }
                            Ok(None) => {}
                            Err(error) => {
                                s.launcher_message = format!("File picker failed: {error}");
                            }
                        },
                    );
                }))
                .child(
                    el().key("open-folder")
                        .h(32.0)
                        .px(12.0)
                        .center()
                        .radius(8.0)
                        .border(1.0, LINE)
                        .fill(PANEL)
                        .on_press_tx(|_s: &mut EditorState, tx: &mut Tx| {
                            tx.open_folder(
                                FileDialogOptions {
                                    title: "Open a Storegen project".to_string(),
                                    ..Default::default()
                                },
                                |s: &mut EditorState, result, _| match result {
                                    Ok(Some(path)) => {
                                        if let Err(error) = s.open_project(&path) {
                                            s.launcher_message = format!(
                                                "Could not open {}: {error}",
                                                path.display()
                                            );
                                        }
                                    }
                                    Ok(None) => {}
                                    Err(error) => {
                                        s.launcher_message =
                                            format!("File picker failed: {error}");
                                    }
                                },
                            );
                        })
                        .child(
                            text("Open folder…")
                                .font(TextStyle::new(11.0, 570.0))
                                .color(TEXT),
                        ),
                ),
        )
        .child(
            text("Recent decks are remembered per user. Pass --project to open any store-assets folder.")
                .font(TextStyle::new(12.0, 480.0))
                .color(MUTED),
        )
        .child(el().h(6.0))
        .child(projects);
    if state.new_project_open {
        card = card.child(new_project_form(state));
    }
    if !state.launcher_message.is_empty() {
        card = card.child(
            text(state.launcher_message.clone())
                .font(TextStyle::new(11.0, 500.0))
                .color(ERROR)
                .max_lines(3),
        );
    }
    card = card.child(
        text("Start a deck with storegen init \"My App\", then storegen edit --project store-assets.")
            .font(TextStyle::new(10.5, 460.0))
            .color(MUTED),
    );
    col().w_full().h_full().fill(BG).center().child(card)
}

fn new_project_form(state: &EditorState) -> El {
    let parent = state
        .new_project_parent
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "Current folder".to_string());
    let mut form = col()
        .w_full()
        .gap(8.0)
        .padding(12.0)
        .radius(10.0)
        .fill(PANEL)
        .border(1.0, LINE)
        .child(field_label("PROJECT NAME"))
        .child(
            text_input(&state.new_project_name, TextStyle::new(12.0, 500.0))
                .key("new-project-name")
                .label("Project name")
                .single_line()
                .w_full()
                .h(36.0)
                .padding(9.0)
                .radius(8.0)
                .fill(PANEL_2)
                .color(TEXT)
                .on_edit(|s: &mut EditorState| &mut s.new_project_name),
        )
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(
                    text(parent)
                        .font(TextStyle::new(10.5, 450.0))
                        .color(MUTED)
                        .grow(1.0)
                        .max_lines(1),
                )
                .child(action_tx("Choose folder…", false, true, |s, tx| {
                    tx.open_folder(
                        FileDialogOptions {
                            title: "Choose a parent folder".to_string(),
                            directory: s.new_project_parent.clone(),
                            ..Default::default()
                        },
                        |s: &mut EditorState, result, _| match result {
                            Ok(Some(path)) => s.new_project_parent = Some(path),
                            Ok(None) => {}
                            Err(error) => {
                                s.new_project_message = format!("Folder picker failed: {error}");
                            }
                        },
                    );
                })),
        )
        .child(
            row()
                .gap(6.0)
                .child(action(
                    "Create project",
                    true,
                    !state.new_project_name.text.trim().is_empty(),
                    |s| {
                        let name = s.new_project_name.text.trim().to_string();
                        let parent = s
                            .new_project_parent
                            .clone()
                            .or_else(|| std::env::current_dir().ok());
                        match parent {
                            Some(parent) => {
                                if let Err(error) = s.create_project(&name, &parent) {
                                    s.new_project_message =
                                        format!("Could not create project: {error}");
                                }
                            }
                            None => {
                                s.new_project_message = "Choose a parent folder".to_string();
                            }
                        }
                    },
                ))
                .child(action("Cancel", false, true, |s| {
                    s.new_project_open = false;
                    s.new_project_message.clear();
                })),
        );
    if !state.new_project_message.is_empty() {
        form = form.child(
            text(state.new_project_message.clone())
                .font(TextStyle::new(10.5, 480.0))
                .color(ERROR)
                .max_lines(2),
        );
    }
    form
}

fn project_row(
    key: String,
    title: &str,
    subtitle: &str,
    open: impl Fn(&mut EditorState) + 'static,
) -> El {
    col()
        .key(key)
        .w_full()
        .padding(12.0)
        .gap(2.0)
        .radius(10.0)
        .fill(PANEL)
        .border(1.0, LINE)
        .on_press(open)
        .child(
            text(title.to_string())
                .font(TextStyle::new(13.0, 600.0))
                .color(TEXT),
        )
        .child(
            text(subtitle.to_string())
                .font(TextStyle::new(10.5, 450.0))
                .color(MUTED)
                .max_lines(1),
        )
}

fn view(state: &EditorState, _: &mut Cx<EditorState>) -> El {
    let Some(inner) = &state.inner else {
        return launcher_view(state);
    };

    let running = state
        .queue
        .lock()
        .map(|queue| queue.running)
        .unwrap_or(false);
    let header = row()
        .w_full()
        .h(58.0)
        .px(18.0)
        .gap(12.0)
        .center_y()
        .fill(PANEL)
        .border(1.0, LINE)
        .child(
            text("storegen")
                .font(TextStyle::new(17.0, 750.0))
                .color(TEXT),
        )
        .child(
            text("studio")
                .font(TextStyle::new(12.0, 600.0))
                .color(ACCENT),
        )
        .child(spacer())
        .child(
            text(&inner.project.config.project.name)
                .font(TextStyle::new(12.0, 550.0))
                .color(MUTED),
        )
        .child(action("Refresh", false, !running, |s| s.rebuild_preview()))
        .child(action("Render slide", false, !running, |s| {
            s.enqueue_render_selected()
        }))
        .child(action("Undo", false, !inner.history.is_empty(), |s| {
            s.undo()
        }))
        .child(action("Redo", false, !inner.future.is_empty(), |s| {
            s.redo()
        }))
        .child(action(
            "Compare",
            false,
            inner.compare == CompareMode::Off,
            |s| {
                s.set_compare_mode(
                    if s.inner
                        .as_ref()
                        .is_some_and(|i| i.compare == CompareMode::Off)
                    {
                        CompareMode::Split
                    } else {
                        CompareMode::Off
                    },
                )
            },
        ))
        .child(action("Render all", true, !running, |s| {
            s.enqueue_render_all()
        }))
        .child(action("Validate", false, !running, |s| {
            s.enqueue_validate()
        }));

    let sidebar = sidebar(state, inner);
    let inspector = inspector(state, inner);
    let canvas = canvas(state, inner);

    col().w_full().h_full().fill(BG).child(header).child(
        row()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(sidebar)
            .child(canvas)
            .child(inspector),
    )
}

fn sidebar(state: &EditorState, inner: &EditorInner) -> El {
    let platforms = inner.project.config.enabled_platforms();
    let devices = inner
        .project
        .config
        .platform
        .get(inner.platform)
        .map(|config| config.devices.clone())
        .unwrap_or_default();
    let locales = inner
        .project
        .config
        .platform
        .get(inner.platform)
        .map(|config| config.locales.clone())
        .unwrap_or_default();
    let platform = inner.platform;
    let current_device = inner.device.clone();
    let current_locale = inner.locale.as_str().to_string();

    let mut platform_row = row().gap(5.0);
    for (p, _) in platforms {
        platform_row = platform_row.child(chip(
            if p == Platform::Android {
                "Android"
            } else {
                "iOS"
            },
            p == platform,
            move |s| s.set_platform(p),
        ));
    }
    let mut device_row = row().gap(5.0).flex_wrap();
    for device in devices {
        let selected = device == current_device;
        let next = device.clone();
        device_row = device_row.child(chip(&device, selected, move |s| s.set_device(next.clone())));
    }
    let mut locale_row = row().gap(5.0).flex_wrap();
    for tag in locales {
        let selected = tag == current_locale;
        let locale = Locale::new(&tag).unwrap_or_else(|_| Locale::english());
        locale_row = locale_row.child(chip(&tag, selected, move |s| s.set_locale(locale.clone())));
    }

    let mut list = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(3.0)
        .scroll(ScrollSpec::default());
    for (index, job) in inner.deck.iter().enumerate() {
        let selected = index == inner.selected;
        let dragging = state.drag_origin == Some(index);
        let drop_target = state.drag_origin.is_some()
            && state.drag_origin != Some(index)
            && state.drag_target == Some(index);
        let mut item = row()
            .key(format!("slide-{index}"))
            .w_full()
            .min_h(44.0)
            .padding(8.0)
            .gap(8.0)
            .center_y()
            .radius(8.0)
            .fill(if selected {
                ACCENT.alpha(0.12)
            } else {
                Color::TRANSPARENT
            })
            .opacity(if dragging { 0.55 } else { 1.0 })
            .on_press(move |s: &mut EditorState| s.select(index))
            .on_drag(move |s: &mut EditorState, drag, _| match drag.phase {
                Phase::Down => s.begin_slide_drag(index),
                Phase::Move => s.update_slide_drag(drag),
                Phase::Up => s.finish_slide_drag(drag),
            });
        if drop_target {
            item = item.border(1.0, ACCENT);
        }
        list = list.child(
            item.child(
                text(format!("{:02}", index + 1))
                    .font(TextStyle::new(10.0, 600.0))
                    .color(if selected { ACCENT } else { MUTED }),
            )
            .child(
                col()
                    .gap(1.0)
                    .child(
                        text(&job.slide.id)
                            .font(TextStyle::new(12.0, 600.0))
                            .color(TEXT),
                    )
                    .child(
                        text(job.slide.template.as_str())
                            .font(TextStyle::new(10.0, 500.0))
                            .color(MUTED),
                    ),
            ),
        );
    }

    col()
        .w(232.0)
        .h_full()
        .min_h(0.0)
        .px(12.0)
        .py(14.0)
        .gap(10.0)
        .fill(PANEL)
        .border(1.0, LINE)
        .child(text("DECK").font(TextStyle::new(10.0, 700.0)).color(MUTED))
        .child(platform_row)
        .child(locale_row)
        .child(device_row)
        .child(el().h(1.0).w_full().fill(LINE))
        .child(list)
        .child(action("All projects", false, true, |s| s.show_launcher()))
}

fn canvas(state: &EditorState, inner: &EditorInner) -> El {
    let can_capture = inner.platform == Platform::Android
        && inner
            .deck
            .get(inner.selected)
            .is_some_and(|job| job.kind == AssetKind::Screenshot);
    let mut center = col().grow(1.0).min_h(0.0).padding(18.0).gap(10.0).center();
    if let Some(preview) = &inner.preview {
        let width = preview.width;
        let height = preview.height;
        let mut live = el()
            .key("canvas-drop")
            .w(width)
            .h(height)
            .radius(10.0)
            .clip_rounded(10.0)
            .border(
                if inner.drop_over { 1.5 } else { 1.0 },
                if inner.drop_over { ACCENT } else { LINE },
            )
            .shadow(24.0, 56.0, Color::BLACK.alpha(0.45))
            .on_drop_files(|s: &mut EditorState, files, _| s.handle_dropped_screenshot(files))
            .accepts_extensions(&["png", "jpg", "jpeg"])
            .on_drop_hover(|s: &mut EditorState, over, _| {
                if let Some(inner) = &mut s.inner {
                    inner.drop_over = over;
                }
            })
            .child(templates::build(preview));
        if inner.show_safe_area {
            live = live.child(
                el().absolute(width * 0.055, height * 0.055)
                    .w(width * 0.89)
                    .h(height * 0.89)
                    .border(1.0, ACCENT.alpha(0.65)),
            );
        }

        if inner.compare == CompareMode::Split
            && let Some(baseline) = &inner.baseline
        {
            let baseline_box = el()
                .w(width)
                .h(height)
                .radius(10.0)
                .clip_rounded(10.0)
                .border(1.0, LINE)
                .child(
                    el().w_full()
                        .h_full()
                        .pixels_fit(&baseline.pixels, rune::SurfaceFit::Fit),
                );
            center = center.child(
                row()
                    .gap(8.0)
                    .items_start()
                    .child(
                        col()
                            .gap(4.0)
                            .child(
                                text("Last render")
                                    .font(TextStyle::new(10.0, 560.0))
                                    .color(MUTED),
                            )
                            .child(baseline_box),
                    )
                    .child(
                        col()
                            .gap(4.0)
                            .child(text("Live").font(TextStyle::new(10.0, 560.0)).color(ACCENT))
                            .child(live),
                    ),
            );
        } else if inner.canvas_mode == CanvasMode::Connected && !inner.connected.is_empty() {
            let mut strip = row().gap(4.0);
            for (index, scene) in &inner.connected {
                let mut frame = el()
                    .w(scene.width)
                    .h(scene.height)
                    .radius(8.0)
                    .clip_rounded(8.0)
                    .border(
                        if *index == inner.selected { 2.0 } else { 1.0 },
                        if *index == inner.selected {
                            ACCENT
                        } else {
                            LINE
                        },
                    )
                    .child(templates::build(scene));
                if inner.show_safe_area {
                    frame = frame.child(
                        el().absolute(scene.width * 0.055, scene.height * 0.055)
                            .w(scene.width * 0.89)
                            .h(scene.height * 0.89)
                            .border(1.0, ACCENT.alpha(0.65)),
                    );
                }
                strip = strip.child(frame);
            }
            center = center.child(
                el().w_full()
                    .h(height)
                    .scroll_x()
                    .on_drop_files(|s: &mut EditorState, files, _| {
                        s.handle_dropped_screenshot(files)
                    })
                    .accepts_extensions(&["png", "jpg", "jpeg"])
                    .on_drop_hover(|s: &mut EditorState, over, _| {
                        if let Some(inner) = &mut s.inner {
                            inner.drop_over = over;
                        }
                    })
                    .child(strip),
            );
            center = center.child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(
                        text("Connected preview · scroll horizontally · drop replaces the selected slide")
                            .font(TextStyle::new(10.0, 480.0))
                            .color(MUTED),
                    )
                    .child(action("Capture device", false, can_capture, |s| {
                        s.enqueue_capture_selected()
                    })),
            );
        } else {
            center = center.child(live);
            if inner.compare == CompareMode::Split && inner.baseline.is_none() {
                center = center.child(
                    text("Render this slide once to enable comparison")
                        .font(TextStyle::new(10.0, 500.0))
                        .color(MUTED),
                );
            }
            center = center.child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(
                        text("Drop a PNG or JPEG on the canvas to replace the screenshot")
                            .font(TextStyle::new(10.0, 480.0))
                            .color(MUTED),
                    )
                    .child(action("Capture device", false, can_capture, |s| {
                        s.enqueue_capture_selected()
                    })),
            );
        }
    } else {
        center = center.child(
            text("No preview")
                .font(TextStyle::new(14.0, 550.0))
                .color(MUTED),
        );
    }
    let running = state
        .queue
        .lock()
        .map(|queue| queue.running)
        .unwrap_or(false);
    let active = state
        .queue
        .lock()
        .ok()
        .and_then(|queue| {
            queue
                .items
                .iter()
                .find(|item| item.status == QueueStatus::Running)
                .map(|item| item.label.clone())
        })
        .unwrap_or_else(|| inner.status.clone());
    col().grow(1.0).h_full().fill(BG).child(center).child(
        row()
            .w_full()
            .h(44.0)
            .px(14.0)
            .gap(10.0)
            .center_y()
            .border(1.0, LINE)
            .child(
                text(if running {
                    active
                } else {
                    inner.status.clone()
                })
                .font(TextStyle::new(11.0, 520.0))
                .color(if running { ACCENT } else { MUTED })
                .max_lines(2),
            )
            .child(spacer())
            .child(
                text(format!(
                    "{} · {} · {}",
                    inner.platform.as_str(),
                    inner.device,
                    inner.locale.as_str()
                ))
                .font(TextStyle::new(10.0, 500.0))
                .color(MUTED),
            ),
    )
}

fn inspector(state: &EditorState, inner: &EditorInner) -> El {
    let mut templates = col().gap(5.0);
    for group in [
        [TemplateKind::Hero, TemplateKind::Tilt, TemplateKind::Split],
        [
            TemplateKind::FullBleed,
            TemplateKind::FeatureGrid,
            TemplateKind::TextOnly,
        ],
        [
            TemplateKind::ConnectedCanvas,
            TemplateKind::FeatureGraphic,
            TemplateKind::Icon,
        ],
    ] {
        let mut row = row().gap(5.0);
        for template in group {
            let selected = inner.template == template;
            row = row.child(chip(template.as_str(), selected, move |s| {
                s.set_template(template)
            }));
        }
        templates = templates.child(row);
    }

    let mut copy = col().gap(8.0);
    copy = copy
        .child(field_label("HEADLINE"))
        .child(
            text_input(&state.fields.headline, TextStyle::new(12.0, 500.0))
                .key("headline")
                .label("Headline")
                .w_full()
                .h(74.0)
                .padding(9.0)
                .radius(8.0)
                .fill(PANEL_2)
                .color(TEXT)
                .on_edit(|s: &mut EditorState| &mut s.fields.headline),
        )
        .child(field_label("SUBHEADLINE"))
        .child(
            text_input(&state.fields.subheadline, TextStyle::new(12.0, 500.0))
                .key("subheadline")
                .label("Subheadline")
                .w_full()
                .h(58.0)
                .padding(9.0)
                .radius(8.0)
                .fill(PANEL_2)
                .color(TEXT)
                .on_edit(|s: &mut EditorState| &mut s.fields.subheadline),
        )
        .child(field_label("LABEL"))
        .child(
            text_input(&state.fields.label, TextStyle::new(12.0, 500.0))
                .key("label")
                .label("Label")
                .single_line()
                .w_full()
                .h(36.0)
                .padding(9.0)
                .radius(8.0)
                .fill(PANEL_2)
                .color(TEXT)
                .on_edit(|s: &mut EditorState| &mut s.fields.label),
        )
        .child(field_label("BADGE"))
        .child(
            text_input(&state.fields.badge, TextStyle::new(12.0, 500.0))
                .key("badge")
                .label("Badge")
                .single_line()
                .w_full()
                .h(36.0)
                .padding(9.0)
                .radius(8.0)
                .fill(PANEL_2)
                .color(TEXT)
                .on_edit(|s: &mut EditorState| &mut s.fields.badge),
        );

    let mut backgrounds = row().gap(5.0).flex_wrap();
    for background in ["brand", "accent", "light", "dark"] {
        let selected = inner.background == background;
        backgrounds = backgrounds.child(chip(background, selected, move |s| {
            s.set_background(background)
        }));
    }

    let canvas_chips = row()
        .gap(5.0)
        .child(chip(
            "Isolated",
            inner.canvas_mode == CanvasMode::Isolated,
            |s| s.set_canvas_mode(CanvasMode::Isolated),
        ))
        .child(chip(
            "Connected",
            inner.canvas_mode == CanvasMode::Connected,
            |s| s.set_canvas_mode(CanvasMode::Connected),
        ));
    let drop_chips = row()
        .gap(5.0)
        .child(chip(
            "This locale",
            inner.drop_scope == DropScope::CurrentLocale,
            |s| s.set_drop_scope(DropScope::CurrentLocale),
        ))
        .child(chip(
            "All locales",
            inner.drop_scope == DropScope::AllLocales,
            |s| s.set_drop_scope(DropScope::AllLocales),
        ));

    let queue_snapshot = state
        .queue
        .lock()
        .map(|queue| queue.items.clone())
        .unwrap_or_default();
    let mut queue_list = col().gap(4.0);
    for item in queue_snapshot.iter().rev().take(6) {
        let status = match item.status {
            QueueStatus::Pending => "pending",
            QueueStatus::Running => "running",
            QueueStatus::Done => "done",
            QueueStatus::Failed => "failed",
        };
        let color = match item.status {
            QueueStatus::Failed => ERROR,
            QueueStatus::Done => ACCENT,
            QueueStatus::Running => TEXT,
            QueueStatus::Pending => MUTED,
        };
        let mut row = row()
            .w_full()
            .gap(6.0)
            .center_y()
            .child(
                text(item.label.clone())
                    .font(TextStyle::new(10.5, 540.0))
                    .color(TEXT)
                    .grow(1.0),
            )
            .child(text(status).font(TextStyle::new(9.5, 560.0)).color(color));
        if item.status == QueueStatus::Failed {
            let id = item.id;
            row = row.child(action("Retry", false, true, move |s| {
                s.retry_queue_item(id)
            }));
        }
        queue_list = queue_list.child(row);
    }
    if queue_snapshot.is_empty() {
        queue_list = queue_list.child(
            text("Queue is empty")
                .font(TextStyle::new(10.0, 450.0))
                .color(MUTED),
        );
    }

    let validation_snapshot = state
        .validation
        .lock()
        .map(|issues| issues.clone())
        .unwrap_or_default();
    let mut validation_list = col().gap(4.0);
    for issue in validation_snapshot.iter().take(8) {
        let color = if issue.severity == "error" {
            ERROR
        } else {
            WARNING
        };
        let mut issue_row = col()
            .w_full()
            .gap(1.0)
            .padding(6.0)
            .radius(6.0)
            .fill(PANEL_2)
            .child(
                text(format!("{} · {}", issue.severity, issue.code))
                    .font(TextStyle::new(9.0, 650.0))
                    .color(color),
            )
            .child(
                text(issue.message.clone())
                    .font(TextStyle::new(10.0, 480.0))
                    .color(TEXT)
                    .max_lines(3),
            );
        if let Some(slide) = &issue.slide {
            let slide = slide.clone();
            issue_row = issue_row.on_press(move |s: &mut EditorState| s.select_slide_id(&slide));
        }
        validation_list = validation_list.child(issue_row);
    }
    if validation_snapshot.is_empty() {
        validation_list = validation_list.child(
            text("Run Validate to see store constraints")
                .font(TextStyle::new(10.0, 450.0))
                .color(MUTED),
        );
    }

    let slide = inner
        .deck
        .get(inner.selected)
        .and_then(|job| inner.project.config.slide(&job.slide.id));
    let screenshot_spec = slide
        .and_then(|slide| {
            slide
                .screenshot
                .as_deref()
                .or_else(|| slide.screenshots.first().map(String::as_str))
        })
        .unwrap_or("No screenshot path")
        .to_string();
    let has_screenshot =
        slide.is_some_and(|slide| slide.screenshot.is_some() || !slide.screenshots.is_empty());
    let can_reveal = slide.is_some_and(|slide| {
        inner
            .project
            .resolved_screenshot_path(slide, inner.platform, &inner.device, &inner.locale)
            .ok()
            .flatten()
            .is_some()
    });

    let slide_actions = row()
        .gap(5.0)
        .flex_wrap()
        .child(action("Move up", false, true, |s| s.move_selected(-1)))
        .child(action("Move down", false, true, |s| s.move_selected(1)))
        .child(action("Duplicate", false, true, |s| s.duplicate_slide()))
        .child(action("Delete", false, true, |s| s.delete_slide()));

    col()
        .key("inspector")
        .w(304.0)
        .h_full()
        .min_h(0.0)
        .px(14.0)
        .py(14.0)
        .gap(12.0)
        .fill(PANEL)
        .border(1.0, LINE)
        .scroll(ScrollSpec::default())
        .child(section("TEMPLATE"))
        .child(templates)
        .child(section("COPY"))
        .child(copy)
        .child(section("STYLE"))
        .child(backgrounds)
        .child(action(
            if inner.dark {
                "Switch to light"
            } else {
                "Switch to dark"
            },
            false,
            true,
            |s| s.toggle_theme(),
        ))
        .child(action(
            if inner.show_safe_area {
                "Hide safe area"
            } else {
                "Show safe area"
            },
            false,
            true,
            |s| s.toggle_safe_area(),
        ))
        .child(section("SCREENSHOT"))
        .child(
            text(screenshot_spec)
                .font(TextStyle::new(9.5, 460.0))
                .color(MUTED)
                .max_lines(2),
        )
        .child(
            row()
                .gap(5.0)
                .child(action("Reveal", false, can_reveal, |s| {
                    s.reveal_screenshot()
                }))
                .child(action_tx("Replace…", false, true, |_s, tx| {
                    tx.open_file(
                        FileDialogOptions {
                            title: "Replace screenshot".to_string(),
                            ..Default::default()
                        }
                        .filter("Images", &["png", "jpg", "jpeg"]),
                        |s: &mut EditorState, result, _| match result {
                            Ok(Some(path)) => s.handle_dropped_screenshot(&[path]),
                            Ok(None) => {}
                            Err(error) => {
                                if let Some(inner) = &mut s.inner {
                                    inner.status = format!("File picker failed: {error}");
                                }
                            }
                        },
                    );
                }))
                .child(action("Clear", false, has_screenshot, |s| {
                    s.clear_screenshot()
                })),
        )
        .child(section("CANVAS"))
        .child(canvas_chips)
        .child(drop_chips)
        .child(section("QUEUE"))
        .child(queue_list)
        .child(action("Render selected", false, true, |s| {
            s.enqueue_render_selected()
        }))
        .child(action("Clear finished", false, true, |s| {
            s.clear_finished_queue()
        }))
        .child(section("VALIDATION"))
        .child(validation_list)
        .child(section("SLIDE"))
        .child(slide_actions)
        .child(action("Open output folder", false, true, |s| {
            s.open_output()
        }))
}

fn chip(label: &str, active: bool, on: impl Fn(&mut EditorState) + 'static) -> El {
    let button = el()
        .key(format!("chip-{label}"))
        .min_h(26.0)
        .px(8.0)
        .center()
        .radius(999.0)
        .border(1.0, if active { ACCENT.alpha(0.55) } else { LINE })
        .fill(if active {
            ACCENT.alpha(0.14)
        } else {
            Color::TRANSPARENT
        })
        .child(
            text(label.to_string())
                .font(TextStyle::new(10.5, 560.0))
                .color(if active { ACCENT } else { MUTED }),
        );
    if active { button } else { button.on_press(on) }
}

fn action(
    label: &str,
    primary: bool,
    enabled: bool,
    on: impl Fn(&mut EditorState) + 'static,
) -> El {
    action_tx(label, primary, enabled, move |s, _| on(s))
}

fn action_tx(
    label: &str,
    primary: bool,
    enabled: bool,
    on: impl Fn(&mut EditorState, &mut Tx) + 'static,
) -> El {
    let button = el()
        .key(format!("action-{label}"))
        .h(30.0)
        .px(11.0)
        .center()
        .radius(7.0)
        .border(1.0, if primary { ACCENT.alpha(0.55) } else { LINE })
        .fill(if primary {
            ACCENT.alpha(0.16)
        } else {
            Color::TRANSPARENT
        })
        .opacity(if enabled { 1.0 } else { 0.4 })
        .child(
            text(label.to_string())
                .font(TextStyle::new(11.0, 570.0))
                .color(if primary { ACCENT } else { TEXT }),
        );
    if enabled {
        button.on_press_tx(on)
    } else {
        button
    }
}

fn section(label: &str) -> El {
    text(label.to_string())
        .font(TextStyle::new(10.0, 700.0))
        .color(MUTED)
}

fn field_label(label: &str) -> El {
    text(label.to_string())
        .font(TextStyle::new(9.5, 650.0))
        .color(MUTED)
}

/// Open the native editor for `project_path`.
pub fn run_editor(project_path: Option<&Path>, rune_args: &[String]) -> Result<()> {
    let state = match project_path {
        Some(path) => EditorState::load(path)?,
        None => match discover_cwd_project() {
            Some(path) => EditorState::load(&path)?,
            None => EditorState::launcher(),
        },
    };
    let spec = AppSpec::<EditorState> {
        min_size: Some((1280.0, 760.0)),
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        scenes: &[
            ("safe-area", |state: &mut EditorState| {
                if let Some(inner) = &mut state.inner {
                    inner.show_safe_area = true;
                }
            }),
            ("connected", |state: &mut EditorState| {
                state.set_canvas_mode(CanvasMode::Connected);
            }),
            ("compare", |state: &mut EditorState| {
                state.set_compare_mode(CompareMode::Split);
            }),
        ],
        ..AppSpec::new("Storegen Studio", (1280.0, 820.0), EditorState::empty, view)
    };
    state.persist_recent();
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        App::new(spec)
            .args(rune_args.iter().cloned())
            .init(move || state)
            .on_close(close)
            .try_run()
    }))
    .map_err(|payload| Error::Render(format!("editor window failed: {payload:?}")))?
    .map_err(|error| Error::Render(format!("editor window failed: {error}")))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    fn fixture() -> (tempfile::TempDir, EditorState) {
        let dir = tempfile::tempdir().unwrap();
        let project =
            storegen_core::project::init(dir.path(), "Editor Test", "dev.storegen.editor", false)
                .unwrap();
        let state = EditorState::load(&project.root).unwrap();
        (dir, state)
    }

    #[test]
    fn loads_a_deck_and_first_slide() {
        let (_dir, state) = fixture();
        let inner = state.inner.as_ref().unwrap();
        assert!(!inner.deck.is_empty());
        assert!(inner.preview.is_some());
        assert_eq!(state.fields.headline.text, "See every detail.");
    }

    #[test]
    fn edits_copy_and_autosaves() {
        let (dir, mut state) = fixture();
        state.fields.headline = TextEdit::new("Changed headline");
        assert!(state.apply_field_edits(1.0));
        assert!(state.inner.as_ref().unwrap().dirty);
        state.save_now();
        let project = Project::load(dir.path()).unwrap();
        let locale = Locale::new("en-US").unwrap();
        assert_eq!(
            project.copy.resolve(&locale, "home.headline"),
            "Changed headline"
        );
    }

    #[test]
    fn undo_and_redo_restore_copy() {
        let (_dir, mut state) = fixture();
        state.fields.headline = TextEdit::new("First change");
        state.apply_field_edits(1.0);
        state.fields.headline = TextEdit::new("Second change");
        state.apply_field_edits(2.0);
        state.undo();
        assert_eq!(state.fields.headline.text, "First change");
        state.redo();
        assert_eq!(state.fields.headline.text, "Second change");
    }

    #[test]
    fn changes_template_and_reorders_slides() {
        let (_dir, mut state) = fixture();
        state.set_template(TemplateKind::Split);
        assert_eq!(state.inner.as_ref().unwrap().template, TemplateKind::Split);
        let first = state.inner.as_ref().unwrap().deck[0].slide.id.clone();
        state.move_selected(1);
        assert_ne!(state.inner.as_ref().unwrap().deck[0].slide.id, first);
        state.select(0);
        assert!(state.inner.as_ref().unwrap().preview.is_some());
    }

    #[test]
    fn duplicate_and_delete_keep_the_deck_valid() {
        let (_dir, mut state) = fixture();
        let before = state.inner.as_ref().unwrap().project.config.slides.len();
        state.duplicate_slide();
        assert_eq!(
            state.inner.as_ref().unwrap().project.config.slides.len(),
            before + 1
        );
        state.delete_slide();
        assert_eq!(
            state.inner.as_ref().unwrap().project.config.slides.len(),
            before
        );
    }

    #[test]
    fn dropped_screenshot_replaces_the_slide_asset() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("replacement.png");
        std::fs::write(&source, storegen_core::imageinfo::tiny_png(16, 16, false)).unwrap();
        let (_project_dir, mut state) = fixture();
        state.handle_dropped_screenshot(&[source]);
        let inner = state.inner.as_ref().unwrap();
        let slide = inner.project.config.slides.first().unwrap();
        assert_eq!(
            slide.screenshot.as_deref(),
            Some("screenshots/{platform}/{device}/{locale}/home.png")
        );
        assert!(
            inner
                .project
                .root
                .join("screenshots/android/phone/en-US/home.png")
                .is_file()
        );
        assert!(inner.dirty);
        assert!(inner.preview.is_some());
    }

    #[test]
    fn non_image_drops_are_reported_without_panicking() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("notes.txt");
        std::fs::write(&source, b"not an image").unwrap();
        let (_project_dir, mut state) = fixture();
        state.handle_dropped_screenshot(&[source]);
        assert!(state.inner.as_ref().unwrap().status.contains("PNG or JPEG"));
    }

    #[test]
    fn parses_validation_issues_for_the_panel() {
        let issues = parse_validation(
            r#"{"ok":false,"report":{"issues":[{"severity":"error","code":"output.missing","message":"missing file","path":"a.png","slide":"home"}]}}"#,
        );
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].severity, "error");
        assert_eq!(issues[0].slide.as_deref(), Some("home"));
    }

    #[test]
    fn queue_file_round_trips_and_resets_running() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("queue.json");
        let mut queue = QueueState::default();
        queue.items.push(QueueItem {
            id: 7,
            kind: TaskKind::Render,
            slide_id: Some("home".to_string()),
            platform: Some("android".to_string()),
            device: Some("phone".to_string()),
            locale: Some("en-US".to_string()),
            label: "Render home".to_string(),
            status: QueueStatus::Running,
            message: String::new(),
        });
        queue.next_id = 8;
        std::fs::write(&path, serde_json::to_string(&queue).unwrap()).unwrap();
        let loaded = load_queue(&path);
        assert_eq!(loaded.next_id, 8);
        assert_eq!(loaded.items[0].status, QueueStatus::Pending);
        assert!(!loaded.running);
    }
    #[test]
    fn drag_target_snaps_to_row_boundaries() {
        assert_eq!(drag_target_index(0, 0.0, 5), 0);
        assert_eq!(drag_target_index(0, 20.0, 5), 0);
        assert_eq!(drag_target_index(0, 30.0, 5), 1);
        assert_eq!(drag_target_index(2, -100.0, 5), 0);
        assert_eq!(drag_target_index(1, 500.0, 5), 4);
        assert_eq!(drag_target_index(0, 10.0, 0), 0);
    }

    #[test]
    fn move_slide_to_reorders_and_undoes_as_one_step() {
        let (_dir, mut state) = fixture();
        let ids: Vec<String> = state
            .inner
            .as_ref()
            .unwrap()
            .deck
            .iter()
            .map(|job| job.slide.id.clone())
            .collect();
        let last = ids.len() - 1;
        let first = ids[0].clone();
        state.move_slide_to(0, last);
        let inner = state.inner.as_ref().unwrap();
        assert_eq!(inner.deck.last().unwrap().slide.id, first);
        assert_eq!(inner.deck[inner.selected].slide.id, first);
        state.undo();
        assert_eq!(
            state.inner.as_ref().unwrap().deck[0].slide.id,
            first,
            "one undo restores the whole drag"
        );
    }

    #[test]
    fn clear_screenshot_removes_the_path_and_undo_restores_it() {
        let (_dir, mut state) = fixture();
        let original = state.inner.as_ref().unwrap().project.config.slides[0]
            .screenshot
            .clone();
        assert!(original.is_some());
        state.clear_screenshot();
        assert!(
            state.inner.as_ref().unwrap().project.config.slides[0]
                .screenshot
                .is_none()
        );
        state.undo();
        assert_eq!(
            state.inner.as_ref().unwrap().project.config.slides[0].screenshot,
            original
        );
    }
    #[test]
    fn launcher_opens_a_project_and_remembers_it() {
        let (_dir, state) = fixture();
        let root = state
            .inner
            .as_ref()
            .unwrap()
            .project
            .root
            .canonicalize()
            .unwrap();
        let mut launcher = EditorState::launcher();
        launcher.recent_path = None;
        assert!(launcher.inner.is_none());
        launcher.open_project(&root).unwrap();
        assert!(launcher.inner.is_some());
        assert!(launcher.inner.as_ref().unwrap().preview.is_some());
        assert_eq!(launcher.recent.projects[0].path, root);
    }

    #[test]
    fn opening_a_missing_project_keeps_the_launcher() {
        let dir = tempfile::tempdir().unwrap();
        let mut launcher = EditorState::launcher();
        launcher.recent_path = None;
        let missing = dir.path().join("missing");
        assert!(launcher.open_project(&missing).is_err());
        assert!(launcher.inner.is_none());
    }
    #[test]
    fn launcher_creates_a_project() {
        let dir = tempfile::tempdir().unwrap();
        let mut launcher = EditorState::launcher();
        launcher.recent_path = None;
        launcher.create_project("Brand New", dir.path()).unwrap();
        assert!(dir.path().join("brand-new/project.toml").is_file());
        let inner = launcher.inner.as_ref().unwrap();
        assert_eq!(inner.project.config.project.name, "Brand New");
        assert_eq!(launcher.recent.projects[0].name, "Brand New");
    }

    #[test]
    fn creating_a_project_requires_a_name() {
        let dir = tempfile::tempdir().unwrap();
        let mut launcher = EditorState::launcher();
        launcher.recent_path = None;
        assert!(launcher.create_project("   ", dir.path()).is_err());
        assert!(launcher.inner.is_none());
    }
    #[test]
    fn launcher_imports_a_legacy_deck() {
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
            "locales": ["en"],
            "locale": "en",
            "device": "android",
            "slidesByDevice": {
                "android": [{
                    "id": "home",
                    "layout": "hero",
                    "headline": {"en": "Hello"},
                    "screenshot": "/screenshots/home.png"
                }]
            }
        });
        let legacy = source.join("app-store-screenshots.json");
        std::fs::write(&legacy, serde_json::to_string_pretty(&deck).unwrap()).unwrap();
        let out = dir.path().join("store-assets");
        let mut launcher = EditorState::launcher();
        launcher.recent_path = None;
        let report = launcher.import_project(&legacy, &out).unwrap();
        assert!(report.slides >= 1);
        assert!(out.join("project.toml").is_file());
        assert!(launcher.inner.is_some());
        assert_eq!(
            launcher.inner.as_ref().unwrap().project.config.project.name,
            "Legacy Demo"
        );
    }
}
