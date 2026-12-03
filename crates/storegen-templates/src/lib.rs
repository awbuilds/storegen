// SPDX-License-Identifier: MIT
//! Storegen's built-in templates and Rune rendering backend.

#![forbid(unsafe_code)]

pub mod renderer;
pub mod scene;
pub mod templates;

pub const RUNE_REV: &str = "c56b9816d8d158be506981168018cf5421a5a4db";

pub use renderer::RuneRenderer;
pub use scene::Scene;
