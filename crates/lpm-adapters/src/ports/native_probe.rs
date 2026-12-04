//! Native port probe: a port is free only if it can be bound on
//! 127.0.0.1 and 0.0.0.0 (and ::1 when IPv6 exists) and nothing accepts a
//! connection on loopback.

use std::io::ErrorKind;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

use async_trait::async_trait;
use lpm_application::ports::{PortProbe, ProbeResult};

/// Probes host ports by binding and connecting.
#[derive(Debug, Default, Clone)]
pub struct NativePortProbe;

/// Windows `WSAEACCES` (excluded port range).
const WSAEACCES: i32 = 10013;

fn bind_result(addr: SocketAddr) -> Option<ProbeResult> {
    match TcpListener::bind(addr) {
        Ok(_) => None,
        Err(e) if e.kind() == ErrorKind::AddrInUse => Some(ProbeResult::InUse),
        Err(e) if e.kind() == ErrorKind::PermissionDenied || e.raw_os_error() == Some(WSAEACCES) => {
            Some(ProbeResult::Forbidden)
        }
        // IPv6 unavailable etc. → not conclusive for this address family.
        Err(e) if e.kind() == ErrorKind::AddrNotAvailable => None,
        Err(_) => Some(ProbeResult::InUse),
    }
}

/// Synchronous probe (also used by tests).
pub fn probe_sync(port: u16) -> ProbeResult {
    let v4_loop = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let v4_any = SocketAddr::from((Ipv4Addr::UNSPECIFIED, port));
    let v6_loop = SocketAddr::from((Ipv6Addr::LOCALHOST, port));
    for addr in [v4_loop, v4_any, v6_loop] {
        if let Some(r) = bind_result(addr) {
            return r;
        }
    }
    for addr in [v4_loop, v6_loop] {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok() {
            return ProbeResult::InUse;
        }
    }
    ProbeResult::Free
}

#[async_trait]
impl PortProbe for NativePortProbe {
    async fn probe(&self, port: u16) -> ProbeResult {
        tokio::task::spawn_blocking(move || probe_sync(port))
            .await
            .unwrap_or(ProbeResult::InUse)
    }
}
