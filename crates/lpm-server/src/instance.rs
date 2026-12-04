//! One PortPilot service per data folder, on whatever port it could get.
//!
//! The service prefers `LPM_PORT` (default 7878). If that port is taken by
//! another program, it moves to the next free port (up to
//! [`FALLBACK_PORTS`] above it, then any free port) and records the port it
//! got in `<data>/server.json`, so the `lpm` commands and the desktop app find
//! it. A port set explicitly with `LPM_PORT` is used exactly as given or not
//! at all: Docker publishes that port, and a user who chose it expects it.
//!
//! A lock on `<data>/server.lock`, held while the service runs, keeps a
//! second service from starting on the same data on another port.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context};
use lpm_adapters::ports::native_probe::probe_sync;
use lpm_application::ports::ProbeResult;
use serde::{Deserialize, Serialize};

/// How many ports above the preferred one are tried before any free port.
pub const FALLBACK_PORTS: u16 = 20;
/// Where the running service records its address.
pub const SERVER_FILE: &str = "server.json";
const LOCK_FILE: &str = "server.lock";

/// What `<data>/server.json` records about the running service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerInfo {
    /// `http://127.0.0.1:<port>`.
    pub base: String,
    /// Port the service listens on.
    pub port: u16,
    /// Process id of the service.
    pub pid: u32,
    /// Service version.
    pub version: String,
}

/// The address recorded by the running service, if any.
pub fn read(data_dir: &Path) -> Option<ServerInfo> {
    let text = std::fs::read_to_string(data_dir.join(SERVER_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Records the service's address (written to a temporary file, then renamed,
/// so readers never see half a file).
pub fn write(data_dir: &Path, info: &ServerInfo) -> std::io::Result<()> {
    let tmp = data_dir.join(format!("{SERVER_FILE}.tmp"));
    std::fs::write(
        &tmp,
        serde_json::to_vec_pretty(info).map_err(std::io::Error::other)?,
    )?;
    std::fs::rename(&tmp, data_dir.join(SERVER_FILE))
}

/// Removes `server.json` if it still describes process `pid`.
pub fn remove(data_dir: &Path, pid: u32) {
    if read(data_dir).is_some_and(|i| i.pid == pid) {
        let _ = std::fs::remove_file(data_dir.join(SERVER_FILE));
    }
}

/// Exclusive claim on a data folder, held for as long as the service runs.
/// The operating system releases it when the process ends, even on a crash.
#[derive(Debug)]
pub struct InstanceLock {
    _file: File,
    path: PathBuf,
}

impl InstanceLock {
    /// Data folder this lock covers.
    pub fn data_dir(&self) -> &Path {
        self.path.parent().unwrap_or(Path::new("."))
    }
}

/// Claims `data_dir` for this process; fails if a service already runs on it.
pub fn lock(data_dir: &Path) -> anyhow::Result<InstanceLock> {
    std::fs::create_dir_all(data_dir).with_context(|| format!("creating {}", data_dir.display()))?;
    let path = data_dir.join(LOCK_FILE);
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(InstanceLock { _file: file, path }),
        Err(TryLockError::WouldBlock) => {
            let at = read(data_dir)
                .map(|i| format!(" at {}", i.base))
                .unwrap_or_default();
            bail!(
                "PortPilot is already running{at} for {} (only one PortPilot service runs per data folder)",
                data_dir.display()
            )
        }
        Err(TryLockError::Error(e)) => Err(e).with_context(|| format!("locking {}", path.display())),
    }
}

/// Ports to try, in order: the preferred one, then (unless it was set
/// explicitly) the next [`FALLBACK_PORTS`], then `0` (any free port).
pub fn candidates(preferred: u16, explicit: bool) -> Vec<u16> {
    if explicit {
        return vec![preferred];
    }
    let mut v = vec![preferred];
    v.extend((1..=FALLBACK_PORTS).filter_map(|i| preferred.checked_add(i)));
    v.push(0);
    v
}

/// Binds the service's listener on `host`, falling back to another port when
/// the preferred one is busy (see [`candidates`]).
pub async fn bind(host: IpAddr, preferred: u16, explicit: bool) -> anyhow::Result<tokio::net::TcpListener> {
    let in_use = || {
        anyhow::anyhow!(
            "port {preferred} (LPM_PORT) is already in use by another program. \
             Free it, choose another LPM_PORT, or remove LPM_PORT to let PortPilot pick a free port"
        )
    };
    for port in candidates(preferred, explicit) {
        // A program listening on 0.0.0.0 doesn't stop a bind on 127.0.0.1 on
        // Windows, which would split the port between two programs: only use
        // a port nothing else holds. Port 0 is picked free by the OS.
        if port != 0 {
            let free = tokio::task::spawn_blocking(move || probe_sync(port))
                .await
                .unwrap_or(ProbeResult::InUse);
            match free {
                ProbeResult::Free => {}
                _ if explicit => return Err(in_use()),
                _ => continue,
            }
        }
        match tokio::net::TcpListener::bind(SocketAddr::new(host, port)).await {
            Ok(listener) => {
                let got = listener.local_addr().map(|a| a.port()).unwrap_or(port);
                if got != preferred {
                    tracing::warn!(
                        preferred,
                        port = got,
                        "port {preferred} is in use by another program; PortPilot uses port {got}"
                    );
                }
                return Ok(listener);
            }
            Err(e) if !explicit && matches!(e.kind(), ErrorKind::AddrInUse | ErrorKind::PermissionDenied) => {
                continue
            }
            Err(e) if e.kind() == ErrorKind::AddrInUse => return Err(in_use()),
            Err(e) => return Err(e).with_context(|| format!("binding {host}:{port}")),
        }
    }
    bail!("no free port for PortPilot near {preferred}")
}

/// The address clients use for a listener bound on `host:port`.
pub fn base_url(host: IpAddr, port: u16) -> String {
    let host = match host {
        h if h.is_unspecified() || h.is_loopback() => "127.0.0.1".to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
        IpAddr::V4(v4) => v4.to_string(),
    };
    format!("http://{host}:{port}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_fall_back_unless_explicit() {
        assert_eq!(candidates(7878, true), vec![7878]);
        let c = candidates(7878, false);
        assert_eq!(c.first(), Some(&7878));
        assert_eq!(c[1], 7879);
        assert_eq!(c.len(), FALLBACK_PORTS as usize + 2);
        assert_eq!(c.last(), Some(&0));
        // Never overflows past 65535.
        assert_eq!(
            candidates(65_530, false),
            vec![65_530, 65_531, 65_532, 65_533, 65_534, 65_535, 0]
        );
    }

    #[test]
    fn base_url_uses_loopback_for_local_binds() {
        assert_eq!(
            base_url("0.0.0.0".parse().unwrap(), 7900),
            "http://127.0.0.1:7900"
        );
        assert_eq!(
            base_url("127.0.0.1".parse().unwrap(), 7878),
            "http://127.0.0.1:7878"
        );
    }
}
