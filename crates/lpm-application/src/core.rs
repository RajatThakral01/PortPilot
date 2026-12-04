//! The application core: wiring of ports + shared helpers for use cases.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use lpm_domain::env::EnvMap;
use lpm_domain::event::DomainEvent;
use lpm_domain::ids::{ProjectId, ServiceId};
use lpm_domain::path::is_within;
use lpm_domain::project::Project;
use lpm_domain::service::Service;
use tokio::sync::broadcast;

use crate::error::{AppError, AppResult};
use crate::ports::*;
use crate::settings::Settings;
use crate::supervisor::actor::ActorDeps;
use crate::supervisor::Supervisor;
use crate::views::ScanResult;

/// All outbound adapters the core needs.
#[derive(Clone)]
pub struct Ports {
    /// Projects.
    pub projects: Arc<dyn ProjectRepository>,
    /// Services.
    pub services: Arc<dyn ServiceRepository>,
    /// Links.
    pub links: Arc<dyn LinkRepository>,
    /// Runs.
    pub runs: Arc<dyn RunRepository>,
    /// Settings & roots.
    pub settings: Arc<dyn SettingsRepository>,
    /// Config changes.
    pub config_changes: Arc<dyn ConfigChangeRepository>,
    /// Port registry.
    pub registry: Arc<dyn PortRegistry>,
    /// Port probe.
    pub probe: Arc<dyn PortProbe>,
    /// Detector.
    pub detector: Arc<dyn ProjectDetector>,
    /// Runtime.
    pub runtime: Arc<dyn ServiceRuntime>,
    /// Logs.
    pub logs: Arc<dyn LogStore>,
    /// Health checks.
    pub health: Arc<dyn HealthChecker>,
    /// Env file writer.
    pub config_writer: Arc<dyn ConfigFileWriter>,
    /// Event bus.
    pub events: Arc<dyn EventPublisher>,
    /// Host listener discovery.
    pub listeners: Arc<dyn ListenerScanner>,
    /// Kill switch.
    pub killer: Arc<dyn ProcessKiller>,
    /// Folder picker.
    pub folders: Arc<dyn FolderBrowser>,
}

/// Static options from server configuration.
#[derive(Debug, Clone)]
pub struct CoreOptions {
    /// Host env passed to native services (already filtered by allowlist).
    pub base_env: EnvMap,
    /// Graceful stop timeout.
    pub stop_grace: Duration,
    /// Where env-file backups are stored.
    pub backups_dir: PathBuf,
    /// If set, every project/root must lie below one of these paths.
    pub allowed_roots: Option<Vec<PathBuf>>,
    /// Docker mode (adds file-watcher polling env vars).
    pub docker_mode: bool,
    /// Defaults used when no settings are stored yet.
    pub default_settings: Settings,
    /// Port-conflict retries at start.
    pub max_port_attempts: u32,
    /// TTL of transient bind-conflict blocklist entries.
    pub conflict_block_ttl: Duration,
}

impl Default for CoreOptions {
    fn default() -> Self {
        Self {
            base_env: EnvMap::new(),
            stop_grace: Duration::from_secs(10),
            backups_dir: std::env::temp_dir().join("lpm-backups"),
            allowed_roots: None,
            docker_mode: false,
            default_settings: Settings::default(),
            max_port_attempts: 5,
            conflict_block_ttl: Duration::from_secs(600),
        }
    }
}

/// Application core. Cheap to share as `Arc<Core>`.
pub struct Core {
    pub(crate) p: Ports,
    pub(crate) opts: CoreOptions,
    pub(crate) settings: RwLock<Settings>,
    pub(crate) sup: Arc<Supervisor>,
    pub(crate) scans: Mutex<HashMap<String, ScanResult>>,
    pub(crate) alloc_lock: tokio::sync::Mutex<()>,
}

impl Core {
    /// Builds the core, loading persisted settings (or storing defaults).
    pub async fn new(p: Ports, opts: CoreOptions) -> AppResult<Arc<Self>> {
        let settings = match p.settings.load().await? {
            Some(s) => s,
            None => {
                p.settings.store(&opts.default_settings).await?;
                opts.default_settings.clone()
            }
        };
        p.logs.set_capacity(settings.log_buffer_lines as usize);
        let sup = Arc::new(Supervisor::new(p.events.clone()));
        Ok(Arc::new(Self {
            p,
            opts,
            settings: RwLock::new(settings),
            sup,
            scans: Mutex::new(HashMap::new()),
            alloc_lock: tokio::sync::Mutex::new(()),
        }))
    }

    /// Current settings.
    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub(crate) fn set_settings(&self, s: Settings) {
        *self.settings.write().unwrap_or_else(|p| p.into_inner()) = s;
    }

    /// Supervisor (live runtime state).
    pub fn supervisor(&self) -> &Supervisor {
        &self.sup
    }

    /// Subscribes to domain events.
    pub fn subscribe(&self) -> broadcast::Receiver<DomainEvent> {
        self.p.events.subscribe()
    }

    /// `native` or `docker`.
    pub fn runtime_kind(&self) -> &'static str {
        self.p.runtime.kind()
    }

    pub(crate) fn publish(&self, e: DomainEvent) {
        self.p.events.publish(e);
    }

    pub(crate) fn actor_deps(&self) -> ActorDeps {
        ActorDeps {
            runtime: self.p.runtime.clone(),
            logs: self.p.logs.clone(),
            health: self.p.health.clone(),
            events: self.p.events.clone(),
            runs: self.p.runs.clone(),
            probe: self.p.probe.clone(),
            registry: self.p.registry.clone(),
            listeners: self.p.listeners.clone(),
        }
    }

    pub(crate) async fn load_service(&self, id: ServiceId) -> AppResult<Service> {
        self.p
            .services
            .get(id)
            .await?
            .ok_or_else(|| AppError::not_found("service", id))
    }

    pub(crate) async fn load_project(&self, id: ProjectId) -> AppResult<Project> {
        self.p
            .projects
            .get(id)
            .await?
            .ok_or_else(|| AppError::not_found("project", id))
    }

    /// Enforces the allowed-roots policy (Docker mode: under the workspace mount).
    pub(crate) fn check_path_allowed(&self, path: &Path) -> AppResult<()> {
        match &self.opts.allowed_roots {
            Some(roots) if !roots.iter().any(|r| is_within(r, path)) => Err(AppError::path_not_allowed(path)),
            _ => Ok(()),
        }
    }
}
