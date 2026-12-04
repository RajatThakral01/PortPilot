//! Persistence ports.

use std::path::Path;

use async_trait::async_trait;
use lpm_domain::ids::{ConfigChangeId, LinkId, ProjectId, RunId, ServiceId, WorkspaceRootId};
use lpm_domain::link::ServiceLink;
use lpm_domain::project::{Project, WorkspaceRoot};
use lpm_domain::run::{EndReason, RunRecord};
use lpm_domain::service::Service;
use time::OffsetDateTime;

use crate::error::AppResult;
use crate::ports::config_writer::ConfigChange;
use crate::settings::Settings;

/// Projects (rows only; services are stored via [`ServiceRepository`], but
/// `list`/`get` return projects with their services loaded).
#[async_trait]
pub trait ProjectRepository: Send + Sync {
    /// All projects with services, ordered by name.
    async fn list(&self) -> AppResult<Vec<Project>>;
    /// One project with services.
    async fn get(&self, id: ProjectId) -> AppResult<Option<Project>>;
    /// Lookup by canonical root path (compared by path key).
    async fn find_by_path(&self, root: &Path) -> AppResult<Option<Project>>;
    /// Insert or update the project row (not its services).
    async fn save(&self, project: &Project) -> AppResult<()>;
    /// Delete (cascades services, links, allocations, runs).
    async fn delete(&self, id: ProjectId) -> AppResult<()>;
}

/// Services including their dependency edges.
#[async_trait]
pub trait ServiceRepository: Send + Sync {
    /// Services of a project ordered by `sort_order`, name.
    async fn list_by_project(&self, project_id: ProjectId) -> AppResult<Vec<Service>>;
    /// One service.
    async fn get(&self, id: ServiceId) -> AppResult<Option<Service>>;
    /// Insert or update, replacing dependency edges.
    async fn save(&self, service: &Service) -> AppResult<()>;
    /// Delete.
    async fn delete(&self, id: ServiceId) -> AppResult<()>;
}

/// Service links.
#[async_trait]
pub trait LinkRepository: Send + Sync {
    /// Links of a project.
    async fn list_by_project(&self, project_id: ProjectId) -> AppResult<Vec<ServiceLink>>;
    /// One link.
    async fn get(&self, id: LinkId) -> AppResult<Option<ServiceLink>>;
    /// Insert or update. Conflicts on `(consumer, env_var)` return `CONFLICT`.
    async fn save(&self, link: &ServiceLink) -> AppResult<()>;
    /// Delete.
    async fn delete(&self, id: LinkId) -> AppResult<()>;
}

/// Run history.
#[async_trait]
pub trait RunRepository: Send + Sync {
    /// Insert a run.
    async fn create(&self, run: &RunRecord) -> AppResult<()>;
    /// Close a run.
    async fn finish(
        &self,
        id: RunId,
        ended_at: OffsetDateTime,
        exit_code: Option<i32>,
        reason: EndReason,
    ) -> AppResult<()>;
    /// Runs without an end time.
    async fn open_runs(&self) -> AppResult<Vec<RunRecord>>;
    /// Latest runs of a service (newest first).
    async fn list_by_service(&self, service_id: ServiceId, limit: u32) -> AppResult<Vec<RunRecord>>;
    /// One run.
    async fn get(&self, id: RunId) -> AppResult<Option<RunRecord>>;
}

/// Settings and workspace roots.
#[async_trait]
pub trait SettingsRepository: Send + Sync {
    /// Stored settings, if any were saved.
    async fn load(&self) -> AppResult<Option<Settings>>;
    /// Persist settings.
    async fn store(&self, settings: &Settings) -> AppResult<()>;
    /// Workspace roots.
    async fn list_roots(&self) -> AppResult<Vec<WorkspaceRoot>>;
    /// Add a root (CONFLICT if the path exists).
    async fn add_root(&self, root: &WorkspaceRoot) -> AppResult<()>;
    /// Remove a root (projects keep existing).
    async fn remove_root(&self, id: WorkspaceRootId) -> AppResult<bool>;
}

/// Applied env-file changes.
#[async_trait]
pub trait ConfigChangeRepository: Send + Sync {
    /// Record a change.
    async fn create(&self, change: &ConfigChange) -> AppResult<()>;
    /// One change.
    async fn get(&self, id: ConfigChangeId) -> AppResult<Option<ConfigChange>>;
    /// Changes of a service (newest first).
    async fn list_by_service(&self, service_id: ServiceId) -> AppResult<Vec<ConfigChange>>;
    /// Mark reverted.
    async fn mark_reverted(&self, id: ConfigChangeId, at: OffsetDateTime) -> AppResult<()>;
}
