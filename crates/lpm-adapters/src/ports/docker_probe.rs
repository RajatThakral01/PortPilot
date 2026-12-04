//! Docker-mode port probe: published ports of running containers,
//! then a connect probe against the host (`host.docker.internal` when LPM
//! runs inside a container, plus the native bind probe when it does not).

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use async_trait::async_trait;
use bollard::container::ListContainersOptions;
use bollard::Docker;
use lpm_application::ports::{PortProbe, ProbeResult};

use super::native_probe::probe_sync;

/// Probe for Docker mode.
pub struct DockerPortProbe {
    docker: Docker,
    in_container: bool,
}

impl DockerPortProbe {
    /// Creates a probe using a shared client.
    pub fn new(docker: Docker) -> Self {
        Self {
            docker,
            in_container: Path::new("/.dockerenv").exists(),
        }
    }
}

#[async_trait]
impl PortProbe for DockerPortProbe {
    async fn probe(&self, port: u16) -> ProbeResult {
        let opts = ListContainersOptions::<String> {
            all: false,
            filters: HashMap::new(),
            ..Default::default()
        };
        if let Ok(list) = self.docker.list_containers(Some(opts)).await {
            let published = list
                .iter()
                .flat_map(|c| c.ports.iter().flatten())
                .any(|p| p.public_port == Some(port));
            if published {
                return ProbeResult::InUse;
            }
        }
        if self.in_container {
            let addr = format!("host.docker.internal:{port}");
            match tokio::time::timeout(Duration::from_millis(300), tokio::net::TcpStream::connect(addr)).await
            {
                Ok(Ok(_)) => ProbeResult::InUse,
                _ => ProbeResult::Free,
            }
        } else {
            tokio::task::spawn_blocking(move || probe_sync(port))
                .await
                .unwrap_or(ProbeResult::InUse)
        }
    }
}

/// Docker-mode listener discovery: published ports of running containers
/// (host processes are not visible from inside the LPM container).
pub struct DockerListenerScanner {
    docker: Docker,
}

impl DockerListenerScanner {
    /// Creates a scanner using a shared client.
    pub fn new(docker: Docker) -> Self {
        Self { docker }
    }
}

#[async_trait]
impl lpm_application::ports::ListenerScanner for DockerListenerScanner {
    async fn scan(&self) -> lpm_application::AppResult<Vec<lpm_application::ports::HostListener>> {
        let opts = ListContainersOptions::<String> {
            all: false,
            filters: HashMap::new(),
            ..Default::default()
        };
        let list = self
            .docker
            .list_containers(Some(opts))
            .await
            .map_err(|e| lpm_application::AppError::runtime(format!("docker: {e}")))?;
        let mut by_port: std::collections::BTreeMap<u16, lpm_application::ports::HostListener> =
            Default::default();
        for c in list {
            let name = c
                .names
                .as_ref()
                .and_then(|n| n.first())
                .map(|n| n.trim_start_matches('/').to_string());
            for p in c.ports.iter().flatten() {
                let Some(port) = p.public_port else { continue };
                let e = by_port
                    .entry(port)
                    .or_insert_with(|| lpm_application::ports::HostListener {
                        port,
                        addresses: vec![],
                        pid: None,
                        process_name: c.image.clone(),
                        command: c.command.clone(),
                        cwd: None,
                        project_root: None,
                        container: name.clone(),
                    });
                let ip = p.ip.clone().unwrap_or_else(|| "*".into());
                if !e.addresses.contains(&ip) {
                    e.addresses.push(ip);
                }
            }
        }
        Ok(by_port.into_values().collect())
    }
}
