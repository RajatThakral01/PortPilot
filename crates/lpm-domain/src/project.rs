//! Project and workspace root entities.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::ids::{ProjectId, WorkspaceRootId};
use crate::service::Service;
use crate::DomainError;

/// A folder LPM scans for projects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceRoot {
    /// Identifier.
    pub id: WorkspaceRootId,
    /// Canonical absolute path.
    pub path: PathBuf,
}

/// A repo/folder grouping one or more services.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// Identifier.
    pub id: ProjectId,
    /// Display name.
    pub name: String,
    /// Canonical absolute root path.
    pub root_path: PathBuf,
    /// Workspace root it was found under, if any.
    pub workspace_root_id: Option<WorkspaceRootId>,
    /// Free-form tags.
    pub tags: Vec<String>,
    /// Created by a scan (vs. registered manually).
    pub auto_detected: bool,
    /// Last scan did not find the folder.
    pub missing: bool,
    /// Services (loaded with the project).
    pub services: Vec<Service>,
    /// Creation time.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// Last update.
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    /// Last scan time.
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_scanned_at: Option<OffsetDateTime>,
}

impl Project {
    /// Validates name and tags.
    pub fn validate(&self) -> Result<(), DomainError> {
        let n = self.name.trim();
        if n.is_empty() || n.chars().count() > 100 {
            return Err(DomainError::validation("name", "must be 1..100 characters"));
        }
        if self.tags.len() > 20 || self.tags.iter().any(|t| t.is_empty() || t.len() > 30) {
            return Err(DomainError::validation("tags", "max 20 tags of 1..30 characters"));
        }
        Ok(())
    }
}
