//! Background daemon: the `lpm` terminal commands talk to an `lpm serve`
//! process running in the background, starting it on first use. Services keep
//! running when the terminal closes.

use std::fs::OpenOptions;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{bail, Context};
use lpm_tui::client::Client;
use lpm_tui::model::Health;

use crate::config::Config;
use crate::instance;

/// Rotate the daemon log above this size when starting.
const LOG_MAX_BYTES: u64 = 5 * 1024 * 1024;

/// Where the daemon listens and keeps its data.
#[derive(Debug)]
pub struct Daemon {
    /// Address from the configuration (`LPM_HOST`/`LPM_PORT`).
    configured: String,
    /// Address of the running daemon: the one it recorded in
    /// `<data>/server.json` (it may have moved to a free port), else
    /// `configured`.
    base: Mutex<String>,
    /// Data directory (token, database, logs).
    pub data_dir: PathBuf,
    /// `LPM_API_TOKEN`, if set.
    pub token_override: Option<String>,
}

impl Daemon {
    /// From the same configuration `lpm serve` uses.
    pub fn from_config(c: &Config) -> Self {
        let configured = instance::base_url(c.host, c.port);
        Self {
            base: Mutex::new(configured.clone()),
            configured,
            data_dir: c.data_dir.clone(),
            token_override: c.api_token.clone(),
        }
    }

    /// `http://127.0.0.1:<port>` of the daemon (after [`Self::health`] or
    /// [`Self::ensure_running`], the address it actually answers on).
    pub fn base(&self) -> String {
        self.base
            .lock()
            .map(|b| b.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    /// Daemon output (`lpm serve` logs).
    pub fn log_path(&self) -> PathBuf {
        self.data_dir.join("daemon.log")
    }

    /// Health of this data folder's daemon, if it is running: first where it
    /// recorded it listens, then at the configured address.
    ///
    /// Another program, or another PortPilot with its own data folder, may
    /// answer on the configured port; it counts only if it accepts this data
    /// folder's install token.
    pub fn health(&self) -> Option<Health> {
        let recorded = instance::read(&self.data_dir).map(|i| i.base);
        for base in recorded
            .into_iter()
            .chain(std::iter::once(self.configured.clone()))
        {
            let Some(h) = Client::health(&base).ok().filter(|h| h.status == "ok") else {
                continue;
            };
            if self.is_ours(&base) {
                if let Ok(mut b) = self.base.lock() {
                    *b = base;
                }
                return Some(h);
            }
        }
        None
    }

    /// The PortPilot at `base` accepts this data folder's token.
    fn is_ours(&self, base: &str) -> bool {
        self.token()
            .is_ok_and(|t| Client::new(base, t).call("GET", "/settings", None).is_ok())
    }

    fn token(&self) -> anyhow::Result<String> {
        match &self.token_override {
            Some(t) => Ok(t.clone()),
            None => Ok(std::fs::read_to_string(self.data_dir.join("token"))
                .with_context(|| format!("reading the install token in {}", self.data_dir.display()))?
                .trim()
                .to_string()),
        }
    }

    /// API client (reads the install token).
    pub fn client(&self) -> anyhow::Result<Client> {
        Ok(Client::new(self.base(), self.token()?))
    }

    /// Returns the running daemon's health, starting it first if needed.
    pub fn ensure_running(&self) -> anyhow::Result<Health> {
        match self.health() {
            Some(h) => Ok(h),
            None => self.start(),
        }
    }

    /// Starts `lpm serve` in the background and waits until it answers.
    pub fn start(&self) -> anyhow::Result<Health> {
        if let Some(h) = self.health() {
            return Ok(h);
        }
        std::fs::create_dir_all(&self.data_dir)
            .with_context(|| format!("creating {}", self.data_dir.display()))?;
        let log = self.log_path();
        if std::fs::metadata(&log).is_ok_and(|m| m.len() > LOG_MAX_BYTES) {
            let _ = std::fs::rename(&log, log.with_extension("log.1"));
        }
        let out = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .with_context(|| format!("opening {}", log.display()))?;
        let exe = std::env::current_exe().context("locating the lpm executable")?;
        let mut cmd = Command::new(exe);
        cmd.arg("serve")
            .env("LPM_DAEMON", "1")
            .stdin(Stdio::null())
            .stdout(out.try_clone()?)
            .stderr(out);
        let mut child = spawn_detached(&mut cmd).context("starting the PortPilot daemon")?;
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            if let Some(h) = self.health() {
                return Ok(h);
            }
            if let Some(status) = child.try_wait()? {
                bail!(
                    "the PortPilot daemon exited ({status}). Last lines of {}:\n{}",
                    log.display(),
                    tail(&log, 8)
                );
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        bail!(
            "the PortPilot daemon did not answer within 20 s; see {}",
            log.display()
        )
    }

    /// Stops the daemon gracefully (its services stop too if `stop_on_exit`).
    /// Returns `false` if it wasn't running.
    pub fn stop(&self) -> anyhow::Result<bool> {
        if self.health().is_none() {
            return Ok(false);
        }
        self.client()?
            .shutdown()
            .map_err(|e| anyhow::anyhow!("asking the daemon to stop: {e}"))?;
        let deadline = Instant::now() + Duration::from_secs(60);
        while Instant::now() < deadline {
            if self.health().is_none() {
                return Ok(true);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        bail!("the PortPilot daemon is still answering after 60 s")
    }
}

#[cfg(windows)]
fn spawn_detached(cmd: &mut Command) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    no_inherit_std_handles();
    // Leave the terminal's job (so closing the terminal doesn't end LPM) when
    // allowed; otherwise start without breaking away.
    cmd.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB);
    match cmd.spawn() {
        Ok(c) => Ok(c),
        Err(_) => {
            cmd.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
            cmd.spawn()
        }
    }
}

/// Windows passes every inheritable handle to a child. Our own stdin/stdout/
/// stderr may be a caller's pipes (`lpm daemon start | …`, installers, tests);
/// a long-lived daemon holding them would keep the caller waiting forever.
#[cfg(windows)]
fn no_inherit_std_handles() {
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Console::{
        GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    for id in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: only reads our own standard handle and clears its inherit
        // flag; invalid/null handles are skipped.
        unsafe {
            let h = GetStdHandle(id);
            if !h.is_null() && h != INVALID_HANDLE_VALUE {
                SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

#[cfg(unix)]
fn spawn_detached(cmd: &mut Command) -> std::io::Result<std::process::Child> {
    use std::os::unix::process::CommandExt;
    // Own process group: Ctrl-C in the terminal doesn't reach the daemon.
    cmd.process_group(0);
    cmd.spawn()
}

/// Last `n` lines of a file.
pub fn tail(path: &std::path::Path, n: usize) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}
