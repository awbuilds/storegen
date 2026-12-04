// SPDX-License-Identifier: MIT
//! Native Storegen Studio editor built with Rune.
//!
//! The editor owns an in-memory project, a live preview built from the same
//! template views as the CLI renderer, and an autosave boundary. Rendering and
//! validation are delegated to the CLI in a background thread so the window
//! stays responsive.

use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};

use rune::{
    App, AppSpec, Color, Cx, El, ScrollSpec, TextEdit, TextStyle, Tx, Waker, col, el, row, spacer,
    text, text_input,
};
use storegen_core::config::{ProjectConfig, SlideConfig};
use storegen_core::copy::{CopyCatalog, is_key};
use storegen_core::error::{Error, Result};
use storegen_core::locale::Locale;
use storegen_core::model::{Platform, RenderJob, TemplateKind};
use storegen_core::project::Project;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TaskKind {
    Render,
    Validate,
}

#[derive(Clone, Debug, Default)]
struct TaskState {
    running: bool,
    result: String,
    reported: bool,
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
    task: Arc<Mutex<TaskState>>,
    waker: Option<Waker>,
}

impl EditorState {
    fn empty() -> Self {
        Self {
            inner: None,
            fields: Fields::default(),
            task: Arc::new(Mutex::new(TaskState::default())),
            waker: None,
        }
    }

    fn load(path: &Path) -> Result<Self> {
        let project = Project::load(path)?;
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
            dirty: false,
            last_edit: 0.0,
            preview_dirty: true,
            status: "Ready".to_string(),
            history: Vec::new(),
            future: Vec::new(),
        };
        inner.refresh_deck()?;
        let mut state = Self {
            inner: Some(inner),
            fields: Fields::default(),
            task: Arc::new(Mutex::new(TaskState::default())),
            waker: None,
        };
        state.sync_from_selection();
        state.rebuild_preview();
        Ok(state)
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

    fn begin_task(&mut self, kind: TaskKind) {
        self.apply_field_edits(0.0);
        if self.inner.as_ref().is_some_and(|inner| inner.dirty)
            && let Some(inner) = &mut self.inner
            && let Err(error) = inner.save()
        {
            inner.status = format!("Save before run failed: {error}");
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
        if self.task.lock().map(|task| task.running).unwrap_or(false) {
            return;
        }
        let root = inner.project.root.clone();
        if let Ok(mut task) = self.task.lock() {
            task.running = true;
            task.result.clear();
            task.reported = true;
        }
        if let Some(inner) = &mut self.inner {
            inner.status = match kind {
                TaskKind::Render => "Rendering every asset…".to_string(),
                TaskKind::Validate => "Validating…".to_string(),
            };
        }
        let task = self.task.clone();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_cli(&exe, kind, &root)
            }))
            .unwrap_or_else(|_| "Command failed: internal error".to_string());
            if let Ok(mut state) = task.lock() {
                state.running = false;
                state.result = result;
                state.reported = false;
            }
            if let Some(waker) = waker {
                waker();
            }
        });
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
        let locales = inner
            .project
            .config
            .platform
            .get(inner.platform)
            .map(|config| config.locales.clone())
            .filter(|locales| !locales.is_empty())
            .unwrap_or_else(|| vec![inner.locale.as_str().to_string()]);
        let file_name = format!("{}.{}", storegen_core::fsutil::slug(&slide_id), extension);
        let template = format!("screenshots/{platform}/{device}/{{locale}}/{file_name}");
        inner.push_history();
        for locale in locales {
            let destination = inner
                .project
                .root
                .join("screenshots")
                .join(&platform)
                .join(&device)
                .join(&locale)
                .join(&file_name);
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
        let command = if cfg!(target_os = "macos") {
            "open"
        } else if cfg!(target_os = "windows") {
            "explorer"
        } else {
            "xdg-open"
        };
        let result = Command::new(command).arg(&output).spawn();
        if let Some(inner) = &mut self.inner
            && let Err(error) = result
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
        let scale = (380.0 / job.preset.width as f32).min(600.0 / job.preset.height as f32);
        job.preset.width = (job.preset.width as f32 * scale).round().max(1.0) as u32;
        job.preset.height = (job.preset.height as f32 * scale).round().max(1.0) as u32;
        self.preview = Some(storegen_templates::Scene::build(&self.project, &job)?);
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

fn run_cli(exe: &Path, kind: TaskKind, root: &Path) -> String {
    let mut command = Command::new(exe);
    match kind {
        TaskKind::Render => {
            command
                .args(["render", "--project"])
                .arg(root)
                .arg("--force");
        }
        TaskKind::Validate => {
            command
                .args(["validate", "--project"])
                .arg(root)
                .arg("--strict");
        }
    }
    match command.output() {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let mut text = String::new();
            if output.status.success() {
                text.push_str(match kind {
                    TaskKind::Render => "Render complete. ",
                    TaskKind::Validate => "Validation passed. ",
                });
            } else {
                text.push_str("Command failed. ");
            }
            text.push_str(stdout.trim());
            if !stderr.trim().is_empty() {
                text.push('\n');
                text.push_str(stderr.trim());
            }
            if text.len() > 800 {
                text = text
                    .chars()
                    .rev()
                    .take(800)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect();
            }
            text
        }
        Err(error) => format!("Could not run the CLI: {error}"),
    }
}

fn setup(state: &mut EditorState, waker: Waker) {
    state.waker = Some(waker);
}

fn close(state: &mut EditorState, _: &mut Tx) {
    state.apply_field_edits(0.0);
    state.save_now();
}

fn poll(state: &mut EditorState, now: f64, _: &mut Tx) -> bool {
    let mut changed = false;
    let task_update = state.task.lock().ok().and_then(|mut task| {
        if !task.running && !task.result.is_empty() && !task.reported {
            task.reported = true;
            Some(task.result.clone())
        } else {
            None
        }
    });
    if let Some(result) = task_update {
        if let Some(inner) = &mut state.inner {
            inner.status = result;
        }
        changed = true;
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

fn view(state: &EditorState, _: &mut Cx<EditorState>) -> El {
    let Some(inner) = &state.inner else {
        return el().w_full().h_full().fill(BG).center().child(
            text("Storegen Studio could not open a project.")
                .font(TextStyle::new(18.0, 600.0))
                .color(TEXT),
        );
    };

    let running = state.task.lock().map(|task| task.running).unwrap_or(false);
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
        .child(action("Undo", false, !inner.history.is_empty(), |s| {
            s.undo()
        }))
        .child(action("Redo", false, !inner.future.is_empty(), |s| {
            s.redo()
        }))
        .child(action("Render all", true, !running, |s| {
            s.begin_task(TaskKind::Render)
        }))
        .child(action("Validate", false, !running, |s| {
            s.begin_task(TaskKind::Validate)
        }));

    let sidebar = sidebar(inner);
    let inspector = inspector(state, inner);
    let canvas = canvas(state, inner);

    col().w_full().h_full().fill(BG).child(header).child(
        row()
            .w_full()
            .grow(1.0)
            .child(sidebar)
            .child(canvas)
            .child(inspector),
    )
}

fn sidebar(inner: &EditorInner) -> El {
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
        list = list.child(
            row()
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
                .on_press(move |s: &mut EditorState| s.select(index))
                .child(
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
}

fn canvas(state: &EditorState, inner: &EditorInner) -> El {
    let mut center = col().grow(1.0).h_full().padding(18.0).gap(10.0).center();
    if let Some(preview) = &inner.preview {
        let width = preview.width;
        let height = preview.height;
        let mut preview_el = el()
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
            preview_el = preview_el.child(
                el().absolute(width * 0.055, height * 0.055)
                    .w(width * 0.89)
                    .h(height * 0.89)
                    .border(1.0, ACCENT.alpha(0.65)),
            );
        }
        center = center.child(preview_el);
        center = center.child(
            text("Drop a PNG or JPEG on the canvas to replace the screenshot")
                .font(TextStyle::new(10.0, 480.0))
                .color(MUTED),
        );
    } else {
        center = center.child(
            text("No preview")
                .font(TextStyle::new(14.0, 550.0))
                .color(MUTED),
        );
    }
    let running = state.task.lock().map(|task| task.running).unwrap_or(false);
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
                    "Working…"
                } else {
                    inner.status.as_str()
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

    let slide_actions = row()
        .gap(5.0)
        .flex_wrap()
        .child(action("Move up", false, true, |s| s.move_selected(-1)))
        .child(action("Move down", false, true, |s| s.move_selected(1)))
        .child(action("Duplicate", false, true, |s| s.duplicate_slide()))
        .child(action("Delete", false, true, |s| s.delete_slide()));

    col()
        .w(304.0)
        .h_full()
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
    if enabled { button.on_press(on) } else { button }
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
pub fn run_editor(project_path: &Path, rune_args: &[String]) -> Result<()> {
    let state = EditorState::load(project_path)?;
    let spec = AppSpec::<EditorState> {
        min_size: Some((1080.0, 700.0)),
        setup: Some(setup),
        poll: Some(poll),
        scenes: &[("safe-area", |state: &mut EditorState| {
            if let Some(inner) = &mut state.inner {
                inner.show_safe_area = true;
            }
        })],
        ..AppSpec::new("Storegen Studio", (1280.0, 820.0), EditorState::empty, view)
    };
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
            Some("screenshots/android/phone/{locale}/home.png")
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
}
