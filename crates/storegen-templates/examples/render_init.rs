// SPDX-License-Identifier: MIT
//! Render the synthetic init project to target/init-render for visual QA.

use std::path::Path;

use storegen_core::project::{Project, init};
use storegen_core::render::{RenderOptions, render_all};
use storegen_templates::RuneRenderer;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = Path::new("target/init-render");
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir)?;
    let project = init(dir, "Storegen Demo", "dev.storegen.demo", true)?;
    let project = Project::load(&project.root)?;
    let plan = project.plan()?;
    let mut renderer = RuneRenderer::new()?;
    let summary = render_all(
        &project,
        &mut renderer,
        &plan.jobs,
        &RenderOptions {
            force: true,
            update_cache: true,
            output_root: project.output_root(),
            merge_manifest: false,
            cache_prefix: "",
        },
    )?;
    println!(
        "rendered {} skipped {} at {}",
        summary.rendered,
        summary.skipped,
        project.output_root().display()
    );
    Ok(())
}
