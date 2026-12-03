// SPDX-License-Identifier: MIT
//! Native Storegen preview shell built with Rune.

#![forbid(unsafe_code)]

use std::panic::AssertUnwindSafe;
use std::path::Path;

use rune::{AppSpec, Color, Cx, El, Pixels, SurfaceFit, TextStyle, col, el, text};
use storegen_core::error::{Error, Result};
use storegen_core::model::RenderJob;
use storegen_core::project::Project;
use storegen_core::render::Renderer as StoregenRenderer;
use storegen_templates::RuneRenderer;

struct PreviewState {
    image: Pixels,
    title: String,
    subtitle: String,
    width: u32,
    height: u32,
}

impl PreviewState {
    fn empty() -> Self {
        Self {
            image: Pixels::new(),
            title: String::new(),
            subtitle: String::new(),
            width: 1,
            height: 1,
        }
    }
}

pub fn run_preview(project_path: &Path, only: Option<&str>) -> Result<()> {
    let project = Project::load(project_path)?;
    let plan = project.plan()?;
    let job = plan
        .jobs
        .iter()
        .find(|job| only.is_none_or(|id| job.slide.id == id))
        .or_else(|| plan.jobs.first())
        .ok_or_else(|| Error::Message("no render jobs to preview".to_string()))?;

    let image = render_preview(&project, job)?;
    let title = project.config.project.name.clone();
    let subtitle = format!(
        "{} · {} · {} · {}",
        job.platform.as_str(),
        job.device,
        job.locale.as_str(),
        job.slide.id
    );
    let width = job.preset.width;
    let height = job.preset.height;
    let state = PreviewState {
        image,
        title,
        subtitle,
        width,
        height,
    };

    let spec = AppSpec::<PreviewState> {
        min_size: Some((420.0, 640.0)),
        ..AppSpec::new(
            "Storegen Preview",
            (540.0, 960.0),
            PreviewState::empty,
            view,
        )
    };

    std::panic::catch_unwind(AssertUnwindSafe(|| {
        rune::App::new(spec).init(move || state).try_run()
    }))
    .map_err(|payload| Error::Render(format!("preview window failed: {payload:?}")))?
    .map_err(|error| Error::Render(format!("preview window failed: {error}")))
}

fn render_preview(project: &Project, job: &RenderJob) -> Result<Pixels> {
    let mut renderer = RuneRenderer::new()?;
    let outcome = renderer.render(project, job)?;
    Ok(Pixels::from_rgba(
        outcome.width,
        outcome.height,
        outcome.rgba,
    ))
}

fn view(state: &PreviewState, _: &mut Cx<PreviewState>) -> El {
    let bg = rune::color::hex("#080b11").unwrap_or(Color::BLACK);
    let card = rune::color::hex("#101722").unwrap_or(Color::BLACK);
    let text_colour = rune::color::hex("#f7faff").unwrap_or(Color::WHITE);
    let muted = rune::color::hex("#9aa8bc").unwrap_or(Color::WHITE);
    let accent = rune::color::hex("#39d0ff").unwrap_or(Color::WHITE);
    let aspect = state.width as f32 / state.height.max(1) as f32;
    let _ = aspect;
    col()
        .w_full()
        .h_full()
        .fill(bg)
        .padding(18.0)
        .gap(12.0)
        .child(
            col()
                .w_full()
                .gap(2.0)
                .child(
                    text(&state.title)
                        .font(TextStyle::new(22.0, 750.0))
                        .color(text_colour),
                )
                .child(
                    text(&state.subtitle)
                        .font(TextStyle::new(13.0, 450.0))
                        .color(muted),
                ),
        )
        .child(
            el().w_full()
                .grow(1.0)
                .radius(16.0)
                .clip_rounded(16.0)
                .fill(card)
                .child(
                    el().w_full()
                        .h_full()
                        .pixels_fit(&state.image, SurfaceFit::Fit),
                ),
        )
        .child(
            col()
                .w_full()
                .gap(2.0)
                .child(
                    text("Read-only preview · run `storegen render` to write assets")
                        .font(TextStyle::new(12.0, 450.0))
                        .color(muted),
                )
                .child(
                    text("Rune native renderer · no browser")
                        .font(TextStyle::new(12.0, 550.0))
                        .color(accent),
                ),
        )
}
