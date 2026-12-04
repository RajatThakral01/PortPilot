//! Project detection port.

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use lpm_domain::command::CommandSpec;
use lpm_domain::path::RelativePath;
use lpm_domain::service::{Framework, HealthCheck, PackageManager, PortStrategy, ServiceKind};
use serde::{Deserialize, Serialize};

use crate::error::AppResult;

/// A service found on disk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetectedService {
    /// Proposed slug name.
    pub name: String,
    /// Role.
    pub kind: ServiceKind,
    /// Framework.
    pub framework: Framework,
    /// Directory relative to the project root.
    pub working_dir: RelativePath,
    /// Start command (without port flags).
    pub command: CommandSpec,
    /// Dependency install command.
    pub install_command: Option<CommandSpec>,
    /// Package manager.
    pub package_manager: Option<PackageManager>,
    /// Port strategy.
    pub port_strategy: PortStrategy,
    /// Framework default port.
    pub default_port: Option<u16>,
    /// Probe override (None = settings default).
    pub health_check: Option<HealthCheck>,
    /// Confidence 0..1.
    pub confidence: f32,
}

/// A link inferred from env files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedLink {
    /// Consumer service name.
    pub consumer: String,
    /// Provider service name.
    pub provider: String,
    /// Env var name.
    pub env_var: String,
    /// URL template with `{port}`.
    pub url_template: String,
}

/// A project found on disk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetectedProject {
    /// Canonical root path.
    pub root_path: PathBuf,
    /// Display name (folder name).
    pub name: String,
    /// Services.
    pub services: Vec<DetectedService>,
    /// Inferred links.
    pub links: Vec<DetectedLink>,
}

/// Filesystem project detection.
#[async_trait]
pub trait ProjectDetector: Send + Sync {
    /// Scans a workspace root up to `depth` levels.
    async fn scan(&self, root: &Path, depth: u8) -> AppResult<Vec<DetectedProject>>;
    /// Detects a single project rooted exactly at `path`.
    async fn detect_at(&self, path: &Path) -> AppResult<Option<DetectedProject>>;
    /// Canonicalizes an existing directory (`NOT_FOUND`/`VALIDATION_ERROR` otherwise).
    async fn canonicalize_dir(&self, path: &Path) -> AppResult<PathBuf>;
}
