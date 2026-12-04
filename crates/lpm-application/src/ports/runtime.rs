//! Service runtime port (native processes or Docker containers).

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use lpm_domain::command::CommandSpec;
use lpm_domain::env::EnvMap;
use lpm_domain::event::LogStream;
use lpm_domain::ids::{ProjectId, RunId, ServiceId};
use lpm_domain::run::RunRecord;
use lpm_domain::service::Ecosystem;
use tokio::sync::{mpsc, oneshot};

/// Everything a runtime needs to start one run of a service.
#[derive(Debug, Clone)]
pub struct ServiceLaunch {
    /// Service.
    pub service_id: ServiceId,
    /// Project.
    pub project_id: ProjectId,
    /// Run being started.
    pub run_id: RunId,
    /// Service slug (container naming).
    pub service_name: String,
    /// Absolute project root (as LPM sees it).
    pub project_root: PathBuf,
    /// Absolute working directory.
    pub working_dir: PathBuf,
    /// Command with port flags rendered.
    pub command: CommandSpec,
    /// Dependency install command (Docker mode).
    pub install_command: Option<CommandSpec>,
    /// Full environment for the process.
    pub env: EnvMap,
    /// Allocated port (None for portless services).
    pub port: Option<u16>,
    /// Ecosystem (image selection / program resolution).
    pub ecosystem: Ecosystem,
    /// Image override (Docker mode).
    pub docker_image: Option<String>,
}

/// Identifies a live process/container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunHandle {
    /// Run.
    pub run_id: RunId,
    /// Service.
    pub service_id: ServiceId,
    /// OS pid (native).
    pub pid: Option<u32>,
    /// Process start time (unix secs) for pid-reuse checks.
    pub process_start_time: Option<u64>,
    /// Container id (docker).
    pub container_id: Option<String>,
}

/// One output line from the process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputLine {
    /// Stream.
    pub stream: LogStream,
    /// Text without newline.
    pub text: String,
}

/// Process termination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessExit {
    /// Exit code (None if killed by signal / unknown).
    pub code: Option<i32>,
}

/// A started process with its output and exit channels.
#[derive(Debug)]
pub struct StartedProcess {
    /// Handle.
    pub handle: RunHandle,
    /// Command as actually executed (resolved program).
    pub resolved_command: CommandSpec,
    /// Output lines; closes when the process's pipes close.
    pub output: mpsc::Receiver<OutputLine>,
    /// Fires once when the process exits.
    pub exit: oneshot::Receiver<ProcessExit>,
}

/// CPU / memory sample.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResourceUsage {
    /// CPU percent over the process tree.
    pub cpu_percent: f32,
    /// Resident memory in bytes.
    pub memory_bytes: u64,
}

/// Runtime failures.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RuntimeError {
    /// The port could not be bound/published.
    #[error("port {0} is already in use")]
    PortConflict(u16),
    /// Program could not be resolved.
    #[error("program not found: {0}")]
    ProgramNotFound(String),
    /// Working directory missing.
    #[error("working directory not found: {0}")]
    WorkingDirMissing(String),
    /// Anything else.
    #[error("{0}")]
    Failed(String),
}

/// Runs services.
#[async_trait]
pub trait ServiceRuntime: Send + Sync {
    /// `native` or `docker`.
    fn kind(&self) -> &'static str;
    /// Address services should bind to (`127.0.0.1` / `0.0.0.0`).
    fn bind_host(&self) -> &'static str;
    /// Host LPM connects to for health checks of this run.
    fn probe_host(&self, handle: &RunHandle) -> String;
    /// Starts a run.
    async fn start(&self, launch: ServiceLaunch) -> Result<StartedProcess, RuntimeError>;
    /// Graceful stop, then force kill of the whole tree after `grace`.
    async fn stop(&self, handle: &RunHandle, grace: Duration) -> Result<(), RuntimeError>;
    /// Whether the process/container is still alive.
    async fn is_alive(&self, handle: &RunHandle) -> bool;
    /// Re-attaches to a run left by a previous LPM instance, if still alive and matching.
    async fn adopt(&self, run: &RunRecord) -> Option<RunHandle>;
    /// Resource usage sample.
    async fn usage(&self, handle: &RunHandle) -> Option<ResourceUsage>;
}
