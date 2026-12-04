//! Read models returned by use cases (serialized as API responses).

use std::path::PathBuf;

use lpm_domain::allocation::BlockedPort;
use lpm_domain::ids::{LinkId, ProjectId, ServiceId, WorkspaceRootId};
use lpm_domain::link::ServiceLink;
use lpm_domain::port::PortRange;
use lpm_domain::project::{Project, WorkspaceRoot};
use lpm_domain::service::Service;
use lpm_domain::state::RuntimeState;
use serde::Serialize;
use time::OffsetDateTime;

use crate::ports::ProbeResult;
use crate::settings::Settings;
use crate::supervisor::RuntimeInfo;

/// Service + live runtime fields.
#[derive(Debug, Clone, Serialize)]
pub struct ServiceView {
    /// Persisted service.
    #[serde(flatten)]
    pub service: Service,
    /// Live state.
    pub state: RuntimeState,
    /// Running port, else the sticky allocation.
    pub port: Option<u16>,
    /// `http://localhost:{port}`.
    pub url: Option<String>,
    /// Pid.
    pub pid: Option<u32>,
    /// Container.
    pub container_id: Option<String>,
    /// Run start.
    #[serde(with = "time::serde::rfc3339::option")]
    pub started_at: Option<OffsetDateTime>,
    /// Last exit code.
    pub last_exit_code: Option<i32>,
    /// Adopted after LPM restart.
    pub adopted: bool,
    /// Automatic restarts.
    pub restarts: u32,
    /// Status message.
    pub message: Option<String>,
    /// Framework needs a manual API URL step.
    pub manual_url_hint: bool,
}

impl ServiceView {
    /// Combines a service with runtime info and its allocation.
    pub fn new(service: Service, info: RuntimeInfo, allocated: Option<u16>) -> Self {
        let port = if info.state.is_active() {
            info.port.or(allocated)
        } else {
            allocated
        };
        let port = if service.port_strategy.uses_port() {
            port
        } else {
            None
        };
        Self {
            manual_url_hint: service.framework.needs_manual_url_config(),
            url: port.map(|p| format!("http://localhost:{p}")),
            service,
            state: info.state,
            port,
            pid: info.pid,
            container_id: info.container_id,
            started_at: if info.state.is_active() {
                info.started_at
            } else {
                None
            },
            last_exit_code: info.last_exit_code,
            adopted: info.adopted,
            restarts: info.restarts,
            message: info.message,
        }
    }
}

/// Aggregate project status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    /// Nothing running.
    Stopped,
    /// Some services running.
    Partial,
    /// All services running.
    Running,
    /// A service crashed or is unhealthy.
    Degraded,
}

/// Project + service views.
#[derive(Debug, Clone, Serialize)]
pub struct ProjectView {
    /// Id.
    pub id: ProjectId,
    /// Name.
    pub name: String,
    /// Root.
    pub root_path: PathBuf,
    /// Workspace root.
    pub workspace_root_id: Option<WorkspaceRootId>,
    /// Tags.
    pub tags: Vec<String>,
    /// Detected by scan.
    pub auto_detected: bool,
    /// Missing on disk.
    pub missing: bool,
    /// Aggregate status.
    pub status: ProjectStatus,
    /// Services.
    pub services: Vec<ServiceView>,
    /// Created.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// Updated.
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    /// Last scan.
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_scanned_at: Option<OffsetDateTime>,
}

impl ProjectView {
    /// Builds the view and derives the status.
    pub fn new(p: Project, services: Vec<ServiceView>) -> Self {
        let considered: Vec<&ServiceView> = services.iter().filter(|s| !s.service.missing).collect();
        let active = considered.iter().filter(|s| s.state.is_active()).count();
        let bad = considered
            .iter()
            .any(|s| matches!(s.state, RuntimeState::Crashed | RuntimeState::Unhealthy));
        let running = considered
            .iter()
            .filter(|s| s.state == RuntimeState::Running)
            .count();
        let status = if bad {
            ProjectStatus::Degraded
        } else if active == 0 {
            ProjectStatus::Stopped
        } else if running == considered.len() {
            ProjectStatus::Running
        } else {
            ProjectStatus::Partial
        };
        Self {
            id: p.id,
            name: p.name,
            root_path: p.root_path,
            workspace_root_id: p.workspace_root_id,
            tags: p.tags,
            auto_detected: p.auto_detected,
            missing: p.missing,
            status,
            services,
            created_at: p.created_at,
            updated_at: p.updated_at,
            last_scanned_at: p.last_scanned_at,
        }
    }
}

/// Allocation joined with names and state.
#[derive(Debug, Clone, Serialize)]
pub struct PortAllocationView {
    /// Port.
    pub port: u16,
    /// Service.
    pub service_id: ServiceId,
    /// Service name.
    pub service_name: String,
    /// Project.
    pub project_id: ProjectId,
    /// Project name.
    pub project_name: String,
    /// Pinned.
    pub pinned: bool,
    /// Live state.
    pub state: RuntimeState,
    /// Allocated at.
    #[serde(with = "time::serde::rfc3339")]
    pub allocated_at: OffsetDateTime,
    /// Last used.
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_used_at: Option<OffsetDateTime>,
}

/// `GET /ports` body.
#[derive(Debug, Clone, Serialize)]
pub struct PortsOverview {
    /// Allocations.
    pub items: Vec<PortAllocationView>,
    /// Blocklist.
    pub blocklist: Vec<BlockedPort>,
    /// Range.
    pub range: PortRange,
}

/// `GET /ports/check` body.
#[derive(Debug, Clone, Serialize)]
pub struct PortCheck {
    /// Port.
    pub port: u16,
    /// Service holding it.
    pub allocated_to: Option<ServiceId>,
    /// Blocklisted.
    pub blocked: bool,
    /// Host probe.
    pub probe: ProbeResult,
    /// The PortPilot service this port is allocated to.
    pub allocation: Option<PortOwner>,
    /// The process currently listening on the port, if any.
    pub holder: Option<crate::usecases::listeners::ListenerView>,
    /// One-line human answer ("In use by node.exe (pid 42) …").
    pub summary: String,
}

/// LPM service a port is allocated to.
#[derive(Debug, Clone, Serialize)]
pub struct PortOwner {
    /// Project.
    pub project_id: ProjectId,
    /// Project name.
    pub project_name: String,
    /// Service.
    pub service_id: ServiceId,
    /// Service name.
    pub service_name: String,
    /// Port pinned by the user.
    pub pinned: bool,
}

/// Link + its current value.
#[derive(Debug, Clone, Serialize)]
pub struct LinkView {
    /// Link.
    #[serde(flatten)]
    pub link: ServiceLink,
    /// Current computed value (provider allocated), if known.
    pub resolved_value: Option<String>,
}

/// Status of a scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanStatus {
    /// In progress.
    Running,
    /// Done.
    Completed,
    /// Failed.
    Failed,
}

/// Per-project scan changes.
#[derive(Debug, Clone, Serialize)]
pub struct UpdatedProject {
    /// Project.
    pub project_id: ProjectId,
    /// New service ids.
    pub added_services: Vec<ServiceId>,
    /// Changed service ids.
    pub changed_services: Vec<ServiceId>,
}

/// Scan error.
#[derive(Debug, Clone, Serialize)]
pub struct ScanError {
    /// Path.
    pub path: String,
    /// Message.
    pub message: String,
}

/// Scan result.
#[derive(Debug, Clone, Serialize)]
pub struct ScanResult {
    /// Id.
    pub scan_id: String,
    /// Status.
    pub status: ScanStatus,
    /// Start.
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: OffsetDateTime,
    /// End.
    #[serde(with = "time::serde::rfc3339::option")]
    pub finished_at: Option<OffsetDateTime>,
    /// New projects.
    pub new_projects: Vec<ProjectId>,
    /// Updated projects.
    pub updated_projects: Vec<UpdatedProject>,
    /// Projects not found any more.
    pub missing_projects: Vec<ProjectId>,
    /// Links proposed by this scan.
    pub proposed_links: Vec<LinkId>,
    /// Errors.
    pub errors: Vec<ScanError>,
}

/// Settings + roots + runtime.
#[derive(Debug, Clone, Serialize)]
pub struct SettingsView {
    /// Persisted settings.
    #[serde(flatten)]
    pub settings: Settings,
    /// Roots.
    pub workspace_roots: Vec<WorkspaceRoot>,
    /// Runtime kind (read-only).
    pub runtime: &'static str,
}

/// Where an env value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvSource {
    /// Computed by LPM (PORT, HOST, …).
    Lpm,
    /// From a service link.
    Link,
    /// From user overrides.
    Override,
}

/// One computed env entry.
#[derive(Debug, Clone, Serialize)]
pub struct EnvEntry {
    /// Key.
    pub key: String,
    /// Value (masked for secret-looking keys).
    pub value: String,
    /// Source.
    pub source: EnvSource,
}

/// Env preview of a service.
#[derive(Debug, Clone, Serialize)]
pub struct EnvView {
    /// Entries.
    pub computed: Vec<EnvEntry>,
}

/// Config sync preview.
#[derive(Debug, Clone, Serialize)]
pub struct ConfigPreview {
    /// Absolute file path.
    pub file: String,
    /// Unified diff.
    pub diff: String,
    /// Whether applying changes anything.
    pub changed: bool,
}
