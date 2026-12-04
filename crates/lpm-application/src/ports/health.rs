//! Health checker port.

use async_trait::async_trait;
use lpm_domain::service::HealthCheck;

/// Probe outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthResult {
    /// Probe succeeded.
    pub ok: bool,
    /// Round-trip time.
    pub latency_ms: u64,
    /// Failure description.
    pub error: Option<String>,
}

/// TCP/HTTP probes.
#[async_trait]
pub trait HealthChecker: Send + Sync {
    /// Probes `host:port` according to `check`.
    async fn check(&self, host: &str, port: u16, check: &HealthCheck) -> HealthResult;
}
