//! Host listener discovery port: every TCP port something listens on.

use std::path::PathBuf;

use async_trait::async_trait;
use serde::Serialize;

use crate::error::AppResult;

/// One listening socket found on the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HostListener {
    /// Port.
    pub port: u16,
    /// Bound addresses (e.g. `0.0.0.0`, `127.0.0.1`, `::`).
    pub addresses: Vec<String>,
    /// Owning process id (if the OS reports it).
    pub pid: Option<u32>,
    /// Process name (`node.exe`, `python`, …).
    pub process_name: Option<String>,
    /// Full command line.
    pub command: Option<String>,
    /// Process working directory.
    pub cwd: Option<PathBuf>,
    /// Nearest folder that looks like a project root (`.git` or a manifest).
    pub project_root: Option<PathBuf>,
    /// Docker container name (Docker mode).
    pub container: Option<String>,
}

/// Lists listening TCP ports on the host.
#[async_trait]
pub trait ListenerScanner: Send + Sync {
    /// Scans now (one entry per port, sorted by port).
    async fn scan(&self) -> AppResult<Vec<HostListener>>;
}
