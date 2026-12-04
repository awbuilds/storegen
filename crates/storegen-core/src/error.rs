// SPDX-License-Identifier: MIT
//! Error and result types shared by every Storegen crate.

use std::path::PathBuf;

/// Every fallible Storegen operation returns this error. Callers are expected to
/// recover or report it; library code never panics for user input or IO failures.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("could not write {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("could not parse {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: Box<toml::de::Error>,
    },

    #[error("could not parse {path}: {source}")]
    ParseJson {
        path: PathBuf,
        #[source]
        source: Box<serde_json::Error>,
    },

    #[error("could not serialise {what}: {source}")]
    Serialize {
        what: String,
        #[source]
        source: Box<toml::ser::Error>,
    },

    #[error("invalid project: {0}")]
    Config(String),

    #[error("invalid value: {0}")]
    Invalid(String),

    #[error("asset not found: {path}")]
    MissingAsset { path: PathBuf },

    #[error("unsupported image {path}: {message}")]
    Image { path: PathBuf, message: String },

    #[error("render failed: {0}")]
    Render(String),

    #[error("capture failed: {0}")]
    Capture(String),

    #[error("store preset {preset} failed validation: {message}")]
    Preset { preset: String, message: String },

    #[error("this build of Storegen does not support {0}")]
    Unsupported(String),

    #[error("refusing to overwrite {path}; pass --force to replace it")]
    Exists { path: PathBuf },

    #[error("{0}")]
    Message(String),

    /// A command has already emitted its machine-readable result. The CLI must
    /// exit nonzero without printing a second JSON object.
    #[error("reported")]
    Reported,
}

impl Error {
    pub fn io_read(path: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.into();
        move |source| Self::Read { path, source }
    }

    pub fn io_write(path: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.into();
        move |source| Self::Write { path, source }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_type_stays_small() {
        let size = std::mem::size_of::<Error>();
        println!("storegen_core::Error is {size} bytes");
        assert!(
            size <= 128,
            "Error grew to {size} bytes; box a large source"
        );
    }
}
