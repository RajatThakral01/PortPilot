//! Port for terminating host processes (the kill switch).

use async_trait::async_trait;
use serde::Serialize;

use crate::error::AppResult;

/// Result of killing a process tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KilledProcess {
    /// Root pid.
    pub pid: u32,
    /// All pids that were signalled (root + descendants).
    pub killed_pids: Vec<u32>,
}

/// Terminates arbitrary host processes (kill switch).
#[async_trait]
pub trait ProcessKiller: Send + Sync {
    /// Kills `pid` and all its descendants (graceful first unless `force`).
    async fn kill_tree(&self, pid: u32, force: bool) -> AppResult<KilledProcess>;
}
