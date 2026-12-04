//! Background thread: polls the daemon and runs actions, so the UI never
//! blocks on HTTP.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::app::{Cmd, Msg};
use crate::client::{Client, ClientError};

/// How often ports and projects are refreshed.
pub const POLL_EVERY: Duration = Duration::from_secs(2);
/// How often followed logs are refreshed.
pub const LOGS_EVERY: Duration = Duration::from_millis(800);

/// Starts the worker; it ends when the `Cmd` sender is dropped.
pub fn spawn(client: Client, full: bool, rx: Receiver<Cmd>, tx: Sender<Msg>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        Worker {
            client,
            full,
            tx,
            logs: None,
        }
        .run(rx)
    })
}

struct Worker {
    client: Client,
    full: bool,
    tx: Sender<Msg>,
    logs: Option<String>,
}

impl Worker {
    fn run(mut self, rx: Receiver<Cmd>) {
        let mut next_poll = Instant::now();
        let mut next_logs = Instant::now();
        loop {
            let now = Instant::now();
            if now >= next_poll {
                self.poll();
                next_poll = Instant::now() + POLL_EVERY;
            }
            if now >= next_logs {
                self.poll_logs();
                next_logs = Instant::now() + LOGS_EVERY;
            }
            let wait = next_poll.min(next_logs).saturating_duration_since(Instant::now());
            match rx.recv_timeout(wait.max(Duration::from_millis(50))) {
                Ok(cmd) => {
                    if self.handle(cmd) {
                        next_poll = Instant::now();
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
    }

    /// Reports an error; returns nothing useful.
    fn fail(&mut self, e: ClientError) {
        match e {
            ClientError::Offline(m) => self.send(Msg::Offline(m)),
            other => self.send(Msg::Notice(other.to_string(), false)),
        }
    }

    fn poll(&mut self) {
        match self.client.listeners() {
            Ok(o) => self.send(Msg::Listeners(o.items)),
            Err(e) => return self.fail(e),
        }
        if self.full {
            match self.client.projects() {
                Ok(p) => self.send(Msg::Projects(p)),
                Err(e) => self.fail(e),
            }
        }
    }

    fn poll_logs(&mut self) {
        let Some(id) = self.logs.clone() else { return };
        match self.client.logs(&id, 1000) {
            Ok(l) => self.send(Msg::Logs(id, l.lines)),
            Err(e) => self.fail(e),
        }
    }

    /// Runs one command; `true` = refresh right away.
    fn handle(&mut self, cmd: Cmd) -> bool {
        match cmd {
            Cmd::Refresh => true,
            Cmd::SetFull(f) => {
                self.full = f;
                f
            }
            Cmd::FollowLogs(id) => {
                self.logs = id;
                self.poll_logs();
                false
            }
            Cmd::OpenUrl(_) => false,
            Cmd::Kill { port, force } => {
                match self.client.kill(port, force) {
                    Ok(r) => {
                        let who = r.process_name.unwrap_or_else(|| "process".into());
                        let text = if r.method == "lpm_service" {
                            format!("Stopped the PortPilot service on :{port}")
                        } else if r.freed {
                            format!("Killed {who} — :{port} is free")
                        } else {
                            format!("Killed {who}, but :{port} is still in use")
                        };
                        self.send(Msg::Notice(text, r.freed));
                    }
                    Err(e) => self.fail(e),
                }
                true
            }
            Cmd::Service { id, action } => {
                match self.client.service_action(&id, action) {
                    Ok(()) => self.send(Msg::Notice(format!("{}…", gerund(action)), true)),
                    Err(e) => self.fail(e),
                }
                true
            }
            Cmd::Project { id, action } => {
                match self.client.project_action(&id, action) {
                    Ok(()) => self.send(Msg::Notice(format!("{} project…", gerund(action)), true)),
                    Err(e) => self.fail(e),
                }
                true
            }
            Cmd::RunFolder(path) => {
                match self.client.run_folder(&path) {
                    Ok(_) => self.send(Msg::Notice(format!("Running {path}"), true)),
                    Err(e) => self.fail(e),
                }
                true
            }
            Cmd::StopAll => {
                match self.client.stop_all() {
                    Ok(r) => {
                        let kept = if r.skipped_protected.is_empty() {
                            String::new()
                        } else {
                            format!(", {} protected kept running", r.skipped_protected.len())
                        };
                        self.send(Msg::Notice(format!("Stopped {} services{kept}", r.stopped), true));
                    }
                    Err(e) => self.fail(e),
                }
                true
            }
        }
    }
}

fn gerund(action: &str) -> &'static str {
    match action {
        "start" => "Starting",
        "stop" => "Stopping",
        _ => "Restarting",
    }
}
