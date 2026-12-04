//! Env file writer port.

use std::path::Path;

use async_trait::async_trait;
use lpm_domain::ids::{ConfigChangeId, ServiceId};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::error::AppResult;

/// A recorded env-file change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigChange {
    /// Identifier.
    pub id: ConfigChangeId,
    /// Service.
    pub service_id: ServiceId,
    /// Absolute file path.
    pub file_path: String,
    /// Backup of the original (None = file did not exist).
    #[serde(skip_serializing)]
    pub backup_path: Option<String>,
    /// sha256 of the file right after apply.
    #[serde(skip_serializing)]
    pub content_hash_after: String,
    /// Unified diff.
    pub diff: String,
    /// When applied.
    #[serde(with = "time::serde::rfc3339")]
    pub applied_at: OffsetDateTime,
    /// When reverted.
    #[serde(with = "time::serde::rfc3339::option")]
    pub reverted_at: Option<OffsetDateTime>,
}

/// Result of a write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedWrite {
    /// Backup path (None = file was created).
    pub backup_path: Option<String>,
    /// sha256 of the new content.
    pub hash_after: String,
}

/// Reads/writes env files with backups.
#[async_trait]
pub trait ConfigFileWriter: Send + Sync {
    /// Reads a file; `None` if it does not exist.
    async fn read(&self, path: &Path) -> AppResult<Option<String>>;
    /// Unified diff of two contents.
    fn diff(&self, old: &str, new: &str, label: &str) -> String;
    /// Backs the current file up into `backup_dir` then writes atomically.
    async fn write(&self, path: &Path, content: &str, backup_dir: &Path) -> AppResult<AppliedWrite>;
    /// Restores a backup (or deletes the file when there was none).
    async fn restore(&self, path: &Path, backup_path: Option<&Path>) -> AppResult<()>;
    /// sha256 of the current file, `None` if missing.
    async fn hash(&self, path: &Path) -> AppResult<Option<String>>;
}
