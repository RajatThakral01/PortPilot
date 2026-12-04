//! Relative path value object and path-key normalization.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::DomainError;

/// A normalized relative path (forward slashes, no `..`, no leading `/`).
/// The empty string means "the base directory itself".
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RelativePath(String);

impl RelativePath {
    /// Validates and normalizes a relative path.
    pub fn new(raw: &str) -> Result<Self, DomainError> {
        if raw.contains('\0') {
            return Err(DomainError::InvalidPath(raw.into(), "contains NUL"));
        }
        let unified = raw.replace('\\', "/");
        if unified.starts_with('/') || has_drive_prefix(&unified) {
            return Err(DomainError::InvalidPath(raw.into(), "must be relative"));
        }
        let mut parts = Vec::new();
        for part in unified.split('/') {
            match part {
                "" | "." => {}
                ".." => return Err(DomainError::InvalidPath(raw.into(), "must not contain '..'")),
                p => parts.push(p),
            }
        }
        Ok(Self(parts.join("/")))
    }

    /// The empty relative path (base dir).
    pub fn root() -> Self {
        Self(String::new())
    }

    /// Normalized string form.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// True for the base directory.
    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    /// Joins onto a base directory.
    pub fn join_to(&self, base: &Path) -> std::path::PathBuf {
        if self.0.is_empty() {
            return base.to_path_buf();
        }
        self.0.split('/').fold(base.to_path_buf(), |acc, p| acc.join(p))
    }
}

fn has_drive_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

impl TryFrom<String> for RelativePath {
    type Error = DomainError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(&value)
    }
}

impl From<RelativePath> for String {
    fn from(p: RelativePath) -> Self {
        p.0
    }
}

impl std::fmt::Display for RelativePath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Comparison key for an absolute path: forward slashes, no trailing slash,
/// lowercased on case-insensitive platforms (Windows, macOS).
pub fn path_key(path: &Path) -> String {
    let mut s = path.to_string_lossy().replace('\\', "/");
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    if cfg!(any(windows, target_os = "macos")) {
        s = s.to_lowercase();
    }
    s
}

/// True if `child` equals `parent` or lies below it (by path key).
pub fn is_within(parent: &Path, child: &Path) -> bool {
    let p = path_key(parent);
    let c = path_key(child);
    c == p || c.starts_with(&format!("{}/", p.trim_end_matches('/')))
}
