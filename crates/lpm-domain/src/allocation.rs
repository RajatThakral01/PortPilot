//! Port allocation records and candidate ordering.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::ids::ServiceId;
use crate::port::{PortRange, MIN_PORT};

/// A port reserved for a service (sticky across restarts).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortAllocation {
    /// The port.
    pub port: u16,
    /// Owning service.
    pub service_id: ServiceId,
    /// Pinned by the user (never moved automatically).
    pub pinned: bool,
    /// Allocation time.
    #[serde(with = "time::serde::rfc3339")]
    pub allocated_at: OffsetDateTime,
    /// Last time a run used it.
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_used_at: Option<OffsetDateTime>,
}

/// A blocklisted port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockedPort {
    /// The port.
    pub port: u16,
    /// Why ("user", "bind_conflict", ...).
    pub reason: String,
    /// Expiry (None = permanent).
    #[serde(with = "time::serde::rfc3339::option")]
    pub expires_at: Option<OffsetDateTime>,
}

/// Ordered candidate ports for a service.
///
/// * A pinned port is the **only** candidate (a pin is a hard requirement;
///   if it is taken the start fails with `PORT_IN_USE`).
/// * Otherwise: sticky (previous) port, then the framework default if it
///   lies inside the range, then the range in ascending order. Deduplicated.
pub fn candidate_order(
    sticky: Option<u16>,
    pinned: Option<u16>,
    default: Option<u16>,
    range: PortRange,
) -> Vec<u16> {
    if let Some(p) = pinned {
        return if p >= MIN_PORT { vec![p] } else { vec![] };
    }
    let mut out: Vec<u16> = Vec::with_capacity((range.end - range.start) as usize + 2);
    let push = |p: u16, out: &mut Vec<u16>| {
        if p >= MIN_PORT && !out.contains(&p) {
            out.push(p);
        }
    };
    if let Some(s) = sticky {
        push(s, &mut out);
    }
    if let Some(d) = default.filter(|d| range.contains(*d)) {
        push(d, &mut out);
    }
    let head = out.clone();
    out.extend(range.iter().filter(|p| !head.contains(p)));
    out
}
