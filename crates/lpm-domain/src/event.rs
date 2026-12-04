//! Domain events published to subscribers (WebSocket clients).

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::ids::{ProjectId, ServiceId};
use crate::state::RuntimeState;

/// One captured output line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLine {
    /// Monotonic sequence per service.
    pub seq: u64,
    /// Capture time.
    #[serde(with = "time::serde::rfc3339")]
    pub ts: OffsetDateTime,
    /// Source stream.
    pub stream: LogStream,
    /// Line text (without newline).
    pub text: String,
}

/// Output stream of a log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogStream {
    /// Standard output.
    Stdout,
    /// Standard error.
    Stderr,
    /// Message emitted by LPM itself.
    System,
}

/// Events emitted by the application core.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum DomainEvent {
    /// Service state changed.
    #[serde(rename = "service.state_changed")]
    StateChanged {
        /// Service.
        service_id: ServiceId,
        /// Project.
        project_id: ProjectId,
        /// Previous state.
        from: RuntimeState,
        /// New state.
        to: RuntimeState,
        /// Port in use.
        port: Option<u16>,
        /// Exit code (crash).
        exit_code: Option<i32>,
        /// Extra info.
        message: Option<String>,
    },
    /// Output line.
    #[serde(rename = "service.log")]
    Log {
        /// Service.
        service_id: ServiceId,
        /// The line.
        line: LogLine,
    },
    /// Resource usage sample.
    #[serde(rename = "service.metrics")]
    Metrics {
        /// Service.
        service_id: ServiceId,
        /// CPU % (sum over the tree, may exceed 100).
        cpu_percent: f32,
        /// Resident memory in bytes.
        memory_bytes: u64,
    },
    /// Health result changed.
    #[serde(rename = "service.health")]
    Health {
        /// Service.
        service_id: ServiceId,
        /// Probe ok.
        ok: bool,
        /// Latency.
        latency_ms: u64,
        /// Error text.
        error: Option<String>,
    },
    /// Port allocated.
    #[serde(rename = "port.allocated")]
    PortAllocated {
        /// Port.
        port: u16,
        /// Service.
        service_id: ServiceId,
    },
    /// Port released.
    #[serde(rename = "port.released")]
    PortReleased {
        /// Port.
        port: u16,
        /// Service.
        service_id: ServiceId,
    },
    /// Project or its services changed (refetch hint).
    #[serde(rename = "project.updated")]
    ProjectUpdated {
        /// Project.
        project_id: ProjectId,
    },
    /// A project-level operation failed (e.g. start of a dependency).
    #[serde(rename = "project.operation_failed")]
    ProjectOperationFailed {
        /// Project.
        project_id: ProjectId,
        /// Description.
        message: String,
    },
    /// Scan progress.
    #[serde(rename = "scan.progress")]
    ScanProgress {
        /// Scan id.
        scan_id: String,
        /// Workspace roots done.
        scanned_roots: u32,
        /// Projects found so far.
        found_projects: u32,
    },
    /// Scan finished.
    #[serde(rename = "scan.completed")]
    ScanCompleted {
        /// Scan id.
        scan_id: String,
    },
}

impl DomainEvent {
    /// Service the event concerns, if any.
    pub fn service_id(&self) -> Option<ServiceId> {
        match self {
            DomainEvent::StateChanged { service_id, .. }
            | DomainEvent::Log { service_id, .. }
            | DomainEvent::Metrics { service_id, .. }
            | DomainEvent::Health { service_id, .. }
            | DomainEvent::PortAllocated { service_id, .. }
            | DomainEvent::PortReleased { service_id, .. } => Some(*service_id),
            _ => None,
        }
    }

    /// Timestamp helper for envelopes.
    pub fn now() -> OffsetDateTime {
        crate::now()
    }
}
