// SPDX-License-Identifier: MIT
//! The Rune headless rendering backend.

use std::collections::HashMap;
use std::panic::AssertUnwindSafe;

use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer};
use rune::text::TextSystem;
use rune::{Env, Runtime};
use storegen_core::error::{Error, Result};
use storegen_core::model::{RenderJob, RenderOutcome};
use storegen_core::project::Project;
use storegen_core::render::Renderer as StoregenRenderer;

use crate::scene::Scene;

pub struct RuneRenderer {
    gpu: Gpu,
    renderer: Renderer,
    targets: HashMap<(u32, u32), Offscreen>,
}

impl RuneRenderer {
    pub fn new() -> Result<Self> {
        let gpu = std::panic::catch_unwind(AssertUnwindSafe(Gpu::headless)).map_err(|payload| {
            Error::Render(format!(
                "Rune could not initialise a headless GPU: {}",
                panic_message(payload)
            ))
        })?;
        let renderer = std::panic::catch_unwind(AssertUnwindSafe(|| {
            Renderer::new(&gpu.device, OFFSCREEN_FORMAT)
        }))
        .map_err(|payload| {
            Error::Render(format!(
                "Rune could not create a renderer: {}",
                panic_message(payload)
            ))
        })?;
        Ok(Self {
            gpu,
            renderer,
            targets: HashMap::new(),
        })
    }

    fn render_inner(&mut self, project: &Project, job: &RenderJob) -> Result<RenderOutcome> {
        let scene = Scene::build(project, job)?;
        let warnings = scene.warnings.clone();
        let width = job.preset.width;
        let height = job.preset.height;
        let mut runtime = Runtime::with_text(
            scene,
            crate::templates::view,
            (width as f32, height as f32),
            Env::new(job.slide.dark, 1.0),
            TextSystem::default(),
        );
        runtime.frame(0.0);
        // One settled frame: templates are static, but this lets Rune finish its
        // first-frame mask/atlas work before readback.
        runtime.frame(1.0 / 60.0);

        let Self {
            gpu,
            renderer,
            targets,
        } = self;
        if let std::collections::hash_map::Entry::Vacant(entry) = targets.entry((width, height)) {
            entry.insert(Offscreen::new(&gpu.device, width, height));
        }
        let target = targets
            .get(&(width, height))
            .ok_or_else(|| Error::Render("render target disappeared".to_string()))?;
        renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, target, &mut runtime);
        let rgba = target.read(&gpu.device);
        if rgba.len() != width as usize * height as usize * 4 {
            return Err(Error::Render(format!(
                "Rune returned {} bytes for {}x{}",
                rgba.len(),
                width,
                height
            )));
        }
        Ok(RenderOutcome {
            width,
            height,
            rgba,
            warnings,
        })
    }
}

impl StoregenRenderer for RuneRenderer {
    fn render(&mut self, project: &Project, job: &RenderJob) -> Result<RenderOutcome> {
        std::panic::catch_unwind(AssertUnwindSafe(|| self.render_inner(project, job))).map_err(
            |payload| {
                Error::Render(format!(
                    "template {:?} for slide {:?} failed: {}",
                    job.slide.template.as_str(),
                    job.slide.id,
                    panic_message(payload)
                ))
            },
        )?
    }
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "unknown panic payload".to_string()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn renders_the_init_project_headlessly() {
        let dir = tempfile::tempdir().unwrap();
        let project =
            storegen_core::project::init(dir.path(), "Renderer Test", "dev.storegen.test", false)
                .unwrap();
        let plan = project.plan().unwrap();
        let job = plan.jobs.first().expect("init creates jobs");
        let mut renderer = RuneRenderer::new().unwrap();
        let outcome = renderer.render(&project, job).unwrap();
        assert_eq!((outcome.width, outcome.height), (1080, 1920));
        assert_eq!(outcome.rgba.len(), 1080 * 1920 * 4);
        assert!(
            outcome
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] == 255)
        );
    }
}
