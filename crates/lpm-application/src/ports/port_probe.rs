//! Host port probe port.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

/// Probe outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeResult {
    /// Nothing listens and binding is allowed.
    Free,
    /// Bound by some process/container.
    InUse,
    /// Binding not permitted (e.g. Windows excluded port range).
    Forbidden,
}

/// Checks whether a host port is usable.
#[async_trait]
pub trait PortProbe: Send + Sync {
    /// Probes one port.
    async fn probe(&self, port: u16) -> ProbeResult;
}
