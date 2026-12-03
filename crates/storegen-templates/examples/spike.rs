// SPDX-License-Identifier: MIT
//! Development-only spike that proves Rune can render offscreen without a display.

use std::error::Error;

use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer, write_png};
use rune::text::TextSystem;
use rune::{Color, Cx, El, Env, Runtime, TextStyle, col, el, text};

fn view(_: &(), _: &mut Cx<()>) -> El {
    let bg = rune::color::hex("#070b14").unwrap_or(Color::BLACK);
    let accent = rune::color::hex("#39d0ff").unwrap_or(Color::WHITE);
    col()
        .w_full()
        .h_full()
        .padding(88.0)
        .gap(28.0)
        .fill(bg)
        .linear_gradient(
            std::f32::consts::PI,
            [
                (0.0, rune::color::hex("#0b1220").unwrap_or(Color::BLACK)),
                (1.0, rune::color::hex("#05070b").unwrap_or(Color::BLACK)),
            ],
        )
        .child(
            text("STOREGEN")
                .font(TextStyle::new(34.0, 700.0))
                .color(accent),
        )
        .child(
            text("Store assets,\nwithout the browser.")
                .font(TextStyle::new(92.0, 800.0))
                .color(Color::WHITE),
        )
        .child(el().h(2.0).w(220.0).fill(accent))
        .child(
            text("One native renderer for Google Play and the App Store.")
                .font(TextStyle::new(32.0, 400.0))
                .color(Color::WHITE.alpha(0.72)),
        )
}

fn main() -> Result<(), Box<dyn Error>> {
    let width = 1080u32;
    let height = 1920u32;
    let gpu = Gpu::headless();
    let mut runtime = Runtime::with_text(
        (),
        view,
        (width as f32, height as f32),
        Env::new(true, 1.0),
        TextSystem::default(),
    );
    runtime.frame(0.0);
    let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    let target = Offscreen::new(&gpu.device, width, height);
    renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, &mut runtime);
    let rgba = target.read(&gpu.device);
    write_png(
        std::path::Path::new("target/spike.png"),
        width,
        height,
        &rgba,
    )?;
    println!("wrote target/spike.png ({} bytes)", rgba.len());
    Ok(())
}
