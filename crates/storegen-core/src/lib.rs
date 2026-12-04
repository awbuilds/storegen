// SPDX-License-Identifier: MIT
//! Core data model, presets, validation, and output layouts for Storegen.

#![forbid(unsafe_code)]

pub mod capture;
pub mod color;
pub mod config;
pub mod copy;
pub mod error;
pub mod fsutil;
pub mod imageinfo;
pub mod locale;
pub mod manifest;
pub mod model;
pub mod output;
pub mod preset;
pub mod project;
pub mod recent;
pub mod render;
pub mod validation;

pub use error::{Error, Result};
