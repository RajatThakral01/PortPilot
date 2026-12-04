//! Port allocation registry port.

use async_trait::async_trait;
use lpm_domain::allocation::{BlockedPort, PortAllocation};
use lpm_domain::ids::ServiceId;

use crate::error::AppResult;

/// Persistent, atomic port reservations (unique port, one port per service).
#[async_trait]
pub trait PortRegistry: Send + Sync {
    /// Allocation of a service.
    async fn get_for_service(&self, service_id: ServiceId) -> AppResult<Option<PortAllocation>>;
    /// Allocation holding a port.
    async fn get_by_port(&self, port: u16) -> AppResult<Option<PortAllocation>>;
    /// All allocations ordered by port.
    async fn list(&self) -> AppResult<Vec<PortAllocation>>;
    /// Atomically reserves `port` for `service_id`, replacing the service's
    /// previous allocation. Returns `false` if another service holds `port`.
    async fn try_reserve(&self, port: u16, service_id: ServiceId, pinned: bool) -> AppResult<bool>;
    /// Releases the service's allocation; returns the freed port.
    async fn release(&self, service_id: ServiceId) -> AppResult<Option<u16>>;
    /// Updates `last_used_at`.
    async fn touch(&self, service_id: ServiceId) -> AppResult<()>;
    /// Adds/replaces a blocklist entry.
    async fn block(&self, entry: &BlockedPort) -> AppResult<()>;
    /// Removes a blocklist entry.
    async fn unblock(&self, port: u16) -> AppResult<bool>;
    /// Non-expired blocklist entries.
    async fn blocklist(&self) -> AppResult<Vec<BlockedPort>>;
}
