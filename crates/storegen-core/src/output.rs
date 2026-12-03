// SPDX-License-Identifier: MIT
//! Output-root path safety and store output descriptions.

use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};

/// Join a manifest-relative path onto an output root, rejecting absolute paths
/// and any parent-directory component.
pub fn safe_join(root: &Path, relative: &Path) -> Result<PathBuf> {
    if relative.is_absolute() {
        return Err(Error::Invalid(format!(
            "output path {} must be relative",
            relative.display()
        )));
    }
    for component in relative.components() {
        match component {
            Component::Normal(_) => {}
            Component::CurDir => {}
            _ => {
                return Err(Error::Invalid(format!(
                    "output path {} may not contain parent, root, or prefix components",
                    relative.display()
                )));
            }
        }
    }
    Ok(root.join(relative))
}

pub fn manifest_relative(root: &Path, path: &Path) -> Result<PathBuf> {
    path.strip_prefix(root).map(Path::to_path_buf).map_err(|_| {
        Error::Invalid(format!(
            "{} is outside the output root {}",
            path.display(),
            root.display()
        ))
    })
}
