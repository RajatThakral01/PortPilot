//! Response types the terminal client reads (a tolerant subset of the
//! `/api/v1` JSON: unknown fields are ignored, missing ones default).

use serde::Deserialize;

/// `GET /healthz`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Health {
    /// `"ok"`.
    pub status: String,
    /// Server version.
    pub version: String,
    /// `"native"` or `"docker"`.
    pub runtime: String,
}

/// Project an LPM service belongs to (on a listener).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ManagedBy {
    /// Project id.
    pub project_id: String,
    /// Project name.
    pub project_name: String,
    /// Service id.
    pub service_id: String,
    /// Service name.
    pub service_name: String,
}

/// A TCP port something listens on (`GET /ports/listeners`).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Listener {
    /// Port.
    pub port: u16,
    /// Bound addresses.
    pub addresses: Vec<String>,
    /// Owning process id.
    pub pid: Option<u32>,
    /// Process name, e.g. `node.exe`.
    pub process_name: Option<String>,
    /// Command line, when the OS reports it.
    pub command: Option<String>,
    /// Working directory of the process.
    pub cwd: Option<String>,
    /// Project folder the process runs in, if known.
    pub project_root: Option<String>,
    /// Docker container name, if any.
    pub container: Option<String>,
    /// LPM service using the port.
    pub managed_by: Option<ManagedBy>,
    /// OS / system process (cannot be killed).
    pub system: bool,
}

impl Listener {
    /// Short "where" label: LPM project/service, else the folder name.
    pub fn place(&self) -> String {
        if let Some(m) = &self.managed_by {
            return format!("{} › {}", m.project_name, m.service_name);
        }
        if let Some(c) = &self.container {
            return format!("container {c}");
        }
        let dir = self.project_root.as_deref().or(self.cwd.as_deref()).unwrap_or("");
        if is_os_dir(dir) {
            return String::new();
        }
        dir.trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .to_string()
    }

    /// Process name or `unknown`.
    pub fn process(&self) -> &str {
        self.process_name.as_deref().unwrap_or("unknown")
    }

    /// Operating-system service: flagged by LPM, or a well-known OS process
    /// name. Hidden by the default `dev` filter (LPM services never are).
    pub fn is_os(&self) -> bool {
        if self.system {
            return true;
        }
        if self.managed_by.is_some() {
            return false;
        }
        let name = self.process().to_ascii_lowercase();
        let name = name.strip_suffix(".exe").unwrap_or(&name);
        OS_PROCESSES.contains(&name)
    }
}

/// Process names of OS services that listen on ports (Windows, macOS, Linux).
const OS_PROCESSES: &[&str] = &[
    "system",
    "svchost",
    "lsass",
    "wininit",
    "services",
    "spoolsv",
    "jhi_service",
    "smss",
    "csrss",
    "winlogon",
    "searchindexer",
    "msmpeng",
    "lsm",
    "launchd",
    "rapportd",
    "controlce",
    "controlcenter",
    "sharingd",
    "mdnsresponder",
    "remoted",
    "systemd",
    "systemd-resolve",
    "systemd-resolved",
    "avahi-daemon",
    "cupsd",
    "rpcbind",
    "chronyd",
    "sshd",
];

/// A drive root, `/`, or a Windows/macOS system folder: not a useful "where".
fn is_os_dir(dir: &str) -> bool {
    let d = dir
        .trim_end_matches(['/', '\\'])
        .to_ascii_lowercase()
        .replace('\\', "/");
    d.is_empty()
        || (d.len() == 2 && d.ends_with(':'))
        || d.contains(":/windows")
        || d.starts_with("/system")
        || d == "/usr/sbin"
}

/// `GET /ports/listeners`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ListenersOverview {
    /// Listening ports.
    pub items: Vec<Listener>,
}

/// `POST /ports/{port}/kill`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct KillResult {
    /// Port.
    pub port: u16,
    /// `lpm_service` or `process`.
    pub method: String,
    /// Process name.
    pub process_name: Option<String>,
    /// Pids ended.
    pub killed_pids: Vec<u32>,
    /// Port is free now.
    pub freed: bool,
}

/// Service (subset).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Service {
    /// Id.
    pub id: String,
    /// Name.
    pub name: String,
    /// frontend / backend / worker / other.
    pub kind: String,
    /// Framework.
    pub framework: String,
    /// Runtime state.
    pub state: String,
    /// Assigned port.
    pub port: Option<u16>,
    /// URL to open.
    pub url: Option<String>,
    /// Process id.
    pub pid: Option<u32>,
    /// Status message (e.g. crash reason).
    pub message: Option<String>,
    /// Kept running by "Stop all".
    pub protected: bool,
}

/// Project (subset).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Project {
    /// Id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Folder.
    pub root_path: String,
    /// stopped / partial / running / degraded.
    pub status: String,
    /// Services.
    pub services: Vec<Service>,
}

/// `{ "items": [...] }` wrapper.
#[derive(Debug, Clone, Deserialize)]
pub struct Items<T> {
    /// Items.
    pub items: Vec<T>,
}

/// One log line.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct LogLine {
    /// Sequence number.
    pub seq: u64,
    /// stdout / stderr / system.
    pub stream: String,
    /// Text.
    pub text: String,
}

/// `GET /services/{id}/logs`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Logs {
    /// Lines, oldest first.
    pub lines: Vec<LogLine>,
}

/// `POST /system/emergency-stop`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct StopAllResult {
    /// Services stopped.
    pub stopped: u32,
    /// Protected services left running.
    pub skipped_protected: Vec<String>,
}
