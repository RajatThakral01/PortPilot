//! Run records (one start→stop lifetime of a service).

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::command::CommandSpec;
use crate::ids::{RunId, ServiceId};

/// Why a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    /// Stopped on request.
    Stopped,
    /// Exited unexpectedly.
    Crashed,
    /// LPM restarted and could not adopt the process.
    LpmRestart,
    /// The process never started.
    StartFailed,
}

impl EndReason {
    /// Stable string form (DB / API).
    pub fn as_str(self) -> &'static str {
        match self {
            EndReason::Stopped => "stopped",
            EndReason::Crashed => "crashed",
            EndReason::LpmRestart => "lpm_restart",
            EndReason::StartFailed => "start_failed",
        }
    }

    /// Parses the string form.
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "stopped" => EndReason::Stopped,
            "crashed" => EndReason::Crashed,
            "lpm_restart" => EndReason::LpmRestart,
            "start_failed" => EndReason::StartFailed,
            _ => return None,
        })
    }
}

/// Persistent record of a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunRecord {
    /// Identifier.
    pub id: RunId,
    /// Service.
    pub service_id: ServiceId,
    /// `native` or `docker`.
    pub runtime: String,
    /// Port used.
    pub port: u16,
    /// OS pid (native).
    pub pid: Option<u32>,
    /// Process start time in unix seconds (pid-reuse-safe adoption).
    pub process_start_time: Option<u64>,
    /// Container id (docker).
    pub container_id: Option<String>,
    /// Command actually executed.
    pub command: CommandSpec,
    /// Log file of the run.
    pub log_path: Option<String>,
    /// Start time.
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: OffsetDateTime,
    /// End time.
    #[serde(with = "time::serde::rfc3339::option")]
    pub ended_at: Option<OffsetDateTime>,
    /// Exit code if known.
    pub exit_code: Option<i32>,
    /// End reason.
    pub end_reason: Option<EndReason>,
}
