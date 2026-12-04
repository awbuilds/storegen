// SPDX-License-Identifier: MIT
//! A small recent-project list shared by the CLI and Storegen Studio.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::fsutil;

/// Keep the launcher short enough to scan without scrolling far.
pub const MAX_RECENT_PROJECTS: usize = 12;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecentProject {
    pub path: PathBuf,
    pub name: String,
    /// Unix seconds, newest first.
    #[serde(default)]
    pub opened_at: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RecentProjects {
    #[serde(default)]
    pub projects: Vec<RecentProject>,
}

impl RecentProjects {
    /// Load the list, dropping entries whose project.toml no longer exists.
    /// A missing or malformed file is an empty list, never an error.
    pub fn load(path: &Path) -> Self {
        let mut recent: Self = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        recent.prune_missing();
        recent.projects.truncate(MAX_RECENT_PROJECTS);
        recent
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(|source| {
            Error::Message(format!("could not serialise recent projects: {source}"))
        })?;
        fsutil::atomic_write(path, format!("{text}\n").as_bytes())
    }

    /// Move a project to the front of the list.
    pub fn remember(&mut self, root: &Path, name: &str) {
        let path = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        self.projects.retain(|entry| entry.path != path);
        self.projects.insert(
            0,
            RecentProject {
                path,
                name: name.to_string(),
                opened_at: time::OffsetDateTime::now_utc().unix_timestamp(),
            },
        );
        self.projects.truncate(MAX_RECENT_PROJECTS);
    }

    /// Remove one project from the list, returning whether it was present.
    pub fn forget(&mut self, root: &Path) -> bool {
        let path = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let before = self.projects.len();
        self.projects.retain(|entry| entry.path != path);
        before != self.projects.len()
    }

    pub fn clear(&mut self) {
        self.projects.clear();
    }

    /// Remove entries that no longer point at a project directory.
    pub fn prune_missing(&mut self) {
        self.projects
            .retain(|entry| entry.path.join("project.toml").is_file());
    }
}

impl RecentProject {
    /// A compact local timestamp for the CLI, or `None` for an old entry.
    pub fn opened_label(&self) -> Option<String> {
        let opened = time::OffsetDateTime::from_unix_timestamp(self.opened_at).ok()?;
        Some(format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            opened.year(),
            opened.month() as u8,
            opened.day(),
            opened.hour(),
            opened.minute()
        ))
    }
}

/// The per-user recent-project file:
/// `STOREGEN_CONFIG_DIR/recent.json` when set, else the platform config directory.
pub fn default_path() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("STOREGEN_CONFIG_DIR") {
        return Some(PathBuf::from(dir).join("recent.json"));
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))?;
    let base = if cfg!(target_os = "macos") {
        home.join("Library").join("Application Support")
    } else if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData").join("Roaming"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
    };
    Some(base.join("storegen").join("recent.json"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    fn project(dir: &Path, name: &str) -> PathBuf {
        let root = dir.join(name);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("project.toml"), b"schema = 1\n").unwrap();
        root
    }

    #[test]
    fn remember_dedupes_and_moves_to_the_front() {
        let dir = tempfile::tempdir().unwrap();
        let first = project(dir.path(), "first");
        let second = project(dir.path(), "second");
        let mut recent = RecentProjects::default();
        recent.remember(&first, "First");
        recent.remember(&second, "Second");
        recent.remember(&first, "First again");
        assert_eq!(recent.projects.len(), 2);
        assert_eq!(recent.projects[0].name, "First again");
        assert_eq!(recent.projects[1].name, "Second");
    }

    #[test]
    fn prune_removes_deleted_projects() {
        let dir = tempfile::tempdir().unwrap();
        let first = project(dir.path(), "first");
        let second = project(dir.path(), "second");
        let mut recent = RecentProjects::default();
        recent.remember(&first, "First");
        recent.remember(&second, "Second");
        std::fs::remove_dir_all(&first).unwrap();
        recent.prune_missing();
        assert_eq!(recent.projects.len(), 1);
        assert_eq!(recent.projects[0].name, "Second");
    }

    #[test]
    fn forget_and_clear_manage_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let first = project(dir.path(), "first");
        let second = project(dir.path(), "second");
        let mut recent = RecentProjects::default();
        recent.remember(&first, "First");
        recent.remember(&second, "Second");
        assert!(recent.forget(&first));
        assert!(!recent.forget(&first));
        assert_eq!(recent.projects.len(), 1);
        recent.clear();
        assert!(recent.projects.is_empty());
    }

    #[test]
    fn opened_label_is_stable_for_a_known_timestamp() {
        let entry = RecentProject {
            path: PathBuf::from("/tmp/example"),
            name: "Example".to_string(),
            opened_at: 1_800_000_000,
        };
        assert_eq!(entry.opened_label().as_deref(), Some("2027-01-15 08:00"));
    }

    #[test]
    fn load_save_round_trips_and_ignores_a_corrupt_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/recent.json");
        let root = project(dir.path(), "app");
        let mut recent = RecentProjects::default();
        recent.remember(&root, "App");
        recent.save(&path).unwrap();
        let loaded = RecentProjects::load(&path);
        assert_eq!(loaded.projects.len(), 1);
        assert_eq!(loaded.projects[0].name, "App");

        std::fs::write(&path, b"not json").unwrap();
        assert!(RecentProjects::load(&path).projects.is_empty());
    }
}
