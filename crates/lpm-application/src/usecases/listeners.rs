//! Port discovery: every listening TCP port on the host, annotated with
//! which LPM service owns it and whether its folder is a known project.

use std::collections::HashMap;

use lpm_domain::ids::{ProjectId, ServiceId};
use lpm_domain::path::{is_within, path_key};
use lpm_domain::port::PortRange;
use serde::Serialize;
use time::OffsetDateTime;

use crate::core::Core;
use crate::error::AppResult;
use crate::ports::HostListener;

/// LPM service that owns a listener.
#[derive(Debug, Clone, Serialize)]
pub struct ManagedBy {
    /// Project.
    pub project_id: ProjectId,
    /// Project name.
    pub project_name: String,
    /// Service.
    pub service_id: ServiceId,
    /// Service name.
    pub service_name: String,
}

/// A listener plus LPM context.
#[derive(Debug, Clone, Serialize)]
pub struct ListenerView {
    /// Raw listener.
    #[serde(flatten)]
    pub listener: HostListener,
    /// Running LPM service on this port.
    pub managed_by: Option<ManagedBy>,
    /// Already-registered project containing the process folder.
    pub registered_project_id: Option<ProjectId>,
    /// Port lies in LPM's allocation range.
    pub in_range: bool,
    /// OS/system listener (privileged port, system pid or LPM itself).
    pub system: bool,
}

/// `GET /ports/listeners` body.
#[derive(Debug, Clone, Serialize)]
pub struct ListenersOverview {
    /// Listeners sorted by port.
    pub items: Vec<ListenerView>,
    /// Scan time.
    #[serde(with = "time::serde::rfc3339")]
    pub scanned_at: OffsetDateTime,
    /// LPM range.
    pub range: PortRange,
}

impl Core {
    /// Scans the host for listening ports.
    pub async fn scan_listeners(&self) -> AppResult<ListenersOverview> {
        let raw = self.p.listeners.scan().await?;
        let projects = self.p.projects.list().await?;
        let mut by_port: HashMap<u16, ManagedBy> = HashMap::new();
        for (sid, info) in self.sup.snapshot() {
            let (true, Some(port)) = (info.state.is_active(), info.port) else {
                continue;
            };
            let found = projects
                .iter()
                .find_map(|p| p.services.iter().find(|s| s.id == sid).map(|s| (p, s)));
            if let Some((p, s)) = found {
                by_port.insert(
                    port,
                    ManagedBy {
                        project_id: p.id,
                        project_name: p.name.clone(),
                        service_id: s.id,
                        service_name: s.name.clone(),
                    },
                );
            }
        }
        let range = self.settings().port_range;
        let items: Vec<ListenerView> = raw
            .into_iter()
            .map(|l| {
                let folder = l.project_root.as_ref().or(l.cwd.as_ref());
                let registered_project_id = folder.and_then(|f| {
                    projects
                        .iter()
                        .filter(|p| is_within(&p.root_path, f) || path_key(&p.root_path) == path_key(f))
                        .max_by_key(|p| path_key(&p.root_path).len())
                        .map(|p| p.id)
                });
                ListenerView {
                    managed_by: by_port.get(&l.port).cloned(),
                    registered_project_id,
                    in_range: range.contains(l.port),
                    system: l.port < 1024
                        || l.pid.is_some_and(|p| p <= 4 || p == std::process::id())
                        || l.process_name.as_deref().is_some_and(is_os_process),
                    listener: l,
                }
            })
            .collect();
        Ok(ListenersOverview {
            items,
            scanned_at: lpm_domain::now(),
            range,
        })
    }
}

/// Operating-system processes PortPilot never kills: ending one can take down
/// several OS services at once (`svchost.exe` hosts many) or the session.
const OS_PROCESSES: &[&str] = &[
    // Windows
    "system",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "spoolsv.exe",
    "lsaiso.exe",
    "fontdrvhost.exe",
    "dwm.exe",
    // macOS
    "launchd",
    "mdnsresponder",
    "rapportd",
    "controlcenter",
    "sharingd",
    "remoted",
    "airplayxpchelper",
    // Linux
    "systemd",
    "systemd-resolved",
    "systemd-networkd",
    "sshd",
    "cupsd",
    "avahi-daemon",
    "dnsmasq",
    "chronyd",
    "rpcbind",
];

/// True if `name` is a known operating-system process (case-insensitive).
pub fn is_os_process(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    OS_PROCESSES.contains(&n.as_str())
}
