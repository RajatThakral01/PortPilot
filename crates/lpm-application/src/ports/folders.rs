//! Folder browsing and lookup on the machine LPM runs on (folder picker).

use std::path::{Path, PathBuf};
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::AppResult;

/// A sub-folder shown in the folder browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FolderEntry {
    /// Folder name.
    pub name: String,
    /// Absolute path.
    pub path: PathBuf,
    /// Contains a project marker (`package.json`, `Cargo.toml`, `.git`, …).
    pub is_project: bool,
}

/// A starting point (home folder, drive, workspace folder).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Place {
    /// Label shown in the UI.
    pub label: String,
    /// Absolute path.
    pub path: PathBuf,
}

/// What the browser's own folder dialog tells us about the chosen folder.
/// Browsers never reveal absolute paths, so LPM finds a folder on disk with
/// the same name and the same top-level entries.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct FolderHint {
    /// Folder name.
    pub name: String,
    /// Names of (some of) its direct children.
    #[serde(default)]
    pub entries: Vec<String>,
}

/// File-system access for the folder picker.
#[async_trait]
pub trait FolderBrowser: Send + Sync {
    /// Home folder and drives / filesystem root.
    async fn places(&self) -> Vec<Place>;
    /// Direct sub-folders of `dir`, sorted by name (hidden folders omitted).
    async fn list(&self, dir: &Path) -> AppResult<Vec<FolderEntry>>;
    /// Folders below `roots` matching `hint` (breadth first, bounded by `budget`).
    async fn find(&self, hint: &FolderHint, roots: &[PathBuf], budget: Duration) -> Vec<PathBuf>;
}
