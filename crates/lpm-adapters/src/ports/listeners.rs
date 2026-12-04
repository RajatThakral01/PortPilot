//! Native listener discovery: which processes listen on which TCP ports.
//!
//! * Windows: `netstat -ano -p TCP` (listening = foreign address `*:0`,
//!   which is locale independent).
//! * macOS: `lsof -nP -iTCP -sTCP:LISTEN -F pcn`.
//! * Linux: `ss -H -ltnp`, falling back to `/proc/net/tcp{,6}` (no pids).
//!
//! Process name, command line and working directory come from `sysinfo`;
//! the nearest project root is the closest ancestor with `.git` or a
//! project manifest.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use lpm_application::error::{AppError, AppResult};
use lpm_application::ports::{HostListener, ListenerScanner};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// One raw `(port, address, pid)` row.
pub type RawListener = (u16, String, Option<u32>);

/// Files that mark a project folder.
const MANIFESTS: &[&str] = &[
    "package.json",
    "Cargo.toml",
    "go.mod",
    "pyproject.toml",
    "requirements.txt",
    "manage.py",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "Gemfile",
    "composer.json",
];

/// Splits `addr:port`, `[v6]:port` or `*:port`.
fn split_addr(s: &str) -> Option<(String, u16)> {
    let i = s.rfind(':')?;
    let port = s[i + 1..].parse().ok()?;
    let addr = s[..i].trim_start_matches('[').trim_end_matches(']').to_string();
    Some((if addr.is_empty() { "*".into() } else { addr }, port))
}

/// Parses Windows `netstat -ano -p TCP` (and `-p TCPv6`) output.
pub fn parse_netstat_windows(out: &str) -> Vec<RawListener> {
    out.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 5 || !f[0].eq_ignore_ascii_case("TCP") {
                return None;
            }
            let foreign = f[2];
            if !(foreign.ends_with(":0") || foreign.ends_with(":*")) {
                return None;
            }
            let (addr, port) = split_addr(f[1])?;
            Some((port, addr, f[f.len() - 1].parse().ok()))
        })
        .collect()
}

/// Parses `lsof -nP -iTCP -sTCP:LISTEN -F pcn` output.
pub fn parse_lsof(out: &str) -> Vec<RawListener> {
    let mut pid = None;
    let mut rows = Vec::new();
    for l in out.lines() {
        match l.split_at_checked(1) {
            Some(("p", v)) => pid = v.parse().ok(),
            Some(("n", v)) => {
                if let Some((addr, port)) = split_addr(v) {
                    rows.push((port, addr, pid));
                }
            }
            _ => {}
        }
    }
    rows
}

/// Parses `ss -H -ltnp` output.
pub fn parse_ss(out: &str) -> Vec<RawListener> {
    out.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 4 {
                return None;
            }
            let (addr, port) = split_addr(f[3])?;
            let pid = l
                .split("pid=")
                .nth(1)
                .and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next())
                .and_then(|p| p.parse().ok());
            Some((port, addr, pid))
        })
        .collect()
}

/// Parses `/proc/net/tcp` / `tcp6` (state `0A` = LISTEN).
pub fn parse_proc_net_tcp(out: &str) -> Vec<RawListener> {
    out.lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 4 || f[3] != "0A" {
                return None;
            }
            let (_, port_hex) = f[1].rsplit_once(':')?;
            Some((u16::from_str_radix(port_hex, 16).ok()?, "*".into(), None))
        })
        .collect()
}

fn run(program: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn raw_listeners() -> Result<Vec<RawListener>, String> {
    if cfg!(windows) {
        let mut rows = Vec::new();
        for proto in ["TCP", "TCPv6"] {
            let out = run("netstat", &["-ano", "-p", proto]).ok_or("netstat failed")?;
            rows.extend(parse_netstat_windows(&out));
        }
        Ok(rows)
    } else if cfg!(target_os = "macos") {
        // lsof exits 1 when nothing listens.
        Ok(run("lsof", &["-nP", "-iTCP", "-sTCP:LISTEN", "-F", "pcn"])
            .map(|o| parse_lsof(&o))
            .unwrap_or_default())
    } else if let Some(out) = run("ss", &["-H", "-ltnp"]) {
        Ok(parse_ss(&out))
    } else {
        let mut rows = Vec::new();
        for f in ["/proc/net/tcp", "/proc/net/tcp6"] {
            if let Ok(s) = std::fs::read_to_string(f) {
                rows.extend(parse_proc_net_tcp(&s));
            }
        }
        Ok(rows)
    }
}

/// Nearest ancestor (≤ 5 levels) with `.git`, else the nearest (≤ 2 levels)
/// with a project manifest.
pub fn find_project_root(cwd: &Path) -> Option<PathBuf> {
    cwd.parent()?;
    if let Some(git) = cwd
        .ancestors()
        .take(5)
        .find(|a| a.parent().is_some() && a.join(".git").exists())
    {
        return Some(git.to_path_buf());
    }
    cwd.ancestors()
        .take(3)
        .find(|a| a.parent().is_some() && MANIFESTS.iter().any(|m| a.join(m).is_file()))
        .map(Path::to_path_buf)
}

/// Discovers listeners on the local host.
pub struct NativeListenerScanner {
    sys: Arc<Mutex<System>>,
}

impl Default for NativeListenerScanner {
    fn default() -> Self {
        Self {
            sys: Arc::new(Mutex::new(System::new())),
        }
    }
}

fn scan_sync(sys: &Mutex<System>) -> Result<Vec<HostListener>, String> {
    let mut by_port: BTreeMap<u16, (Vec<String>, Option<u32>)> = BTreeMap::new();
    for (port, addr, pid) in raw_listeners()? {
        let e = by_port.entry(port).or_default();
        if !e.0.contains(&addr) {
            e.0.push(addr);
        }
        if e.1.is_none() {
            e.1 = pid;
        }
    }
    let pids: Vec<Pid> = by_port
        .values()
        .filter_map(|(_, p)| p.map(Pid::from_u32))
        .collect();
    let mut sys = sys.lock().unwrap_or_else(|p| p.into_inner());
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&pids),
        true,
        ProcessRefreshKind::nothing()
            .with_cmd(UpdateKind::Always)
            .with_cwd(UpdateKind::Always)
            .with_exe(UpdateKind::OnlyIfNotSet),
    );
    Ok(by_port
        .into_iter()
        .map(|(port, (addresses, pid))| {
            let proc_ = pid.and_then(|p| sys.process(Pid::from_u32(p)));
            let cwd = proc_
                .and_then(|p| p.cwd())
                .map(Path::to_path_buf)
                .filter(|c| !c.as_os_str().is_empty());
            let command = proc_.map(|p| {
                p.cmd()
                    .iter()
                    .map(|a| a.to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join(" ")
            });
            HostListener {
                port,
                addresses,
                pid,
                process_name: proc_.map(|p| p.name().to_string_lossy().into_owned()),
                command: command.filter(|c| !c.is_empty()),
                project_root: cwd.as_deref().and_then(find_project_root),
                cwd,
                container: None,
            }
        })
        .collect())
}

#[async_trait]
impl ListenerScanner for NativeListenerScanner {
    async fn scan(&self) -> AppResult<Vec<HostListener>> {
        let sys = self.sys.clone();
        tokio::task::spawn_blocking(move || scan_sync(&sys))
            .await
            .map_err(|e| AppError::internal(e.to_string()))?
            .map_err(|e| AppError::runtime(format!("port scan failed: {e}")))
    }
}
