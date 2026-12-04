//! LPM terminal client.
//!
//! * [`run`] opens the terminal UI: a compact ports widget (listening ports +
//!   kill) that stays open, and a full page (`f`) with projects, services and
//!   logs.
//! * [`client::Client`] talks to the LPM daemon over its loopback HTTP API, so
//!   services keep running after the terminal closes.

pub mod app;
pub mod client;
pub mod model;
pub mod ui;
pub mod worker;

use std::sync::mpsc;
use std::time::Duration;

use ratatui::crossterm::event::{self, Event, KeyEventKind};

pub use app::Mode;
use app::{App, Cmd};
use client::Client;

/// Opens the terminal UI and blocks until the user quits.
pub fn run(client: Client, mode: Mode, daemon_version: &str, cli_version: &str) -> anyhow::Result<()> {
    let mut app = App::new(mode);
    app.daemon_version = format!("v{daemon_version}");
    if !daemon_version.is_empty() && daemon_version != cli_version {
        app.version_warning = Some(format!(
            "daemon v{daemon_version} ≠ lpm v{cli_version}: run `lpm daemon restart`"
        ));
    }
    let (cmd_tx, cmd_rx) = mpsc::channel::<Cmd>();
    let (msg_tx, msg_rx) = mpsc::channel();
    let worker = worker::spawn(client, mode == Mode::Full, cmd_rx, msg_tx);

    let mut terminal = ratatui::try_init()?;
    let result = (|| -> anyhow::Result<()> {
        while !app.quit {
            while let Ok(m) = msg_rx.try_recv() {
                app.on_msg(m);
            }
            terminal.draw(|f| ui::draw(f, &app))?;
            if event::poll(Duration::from_millis(150))? {
                if let Event::Key(key) = event::read()? {
                    if key.kind != KeyEventKind::Press {
                        continue;
                    }
                    for cmd in app.on_key(key) {
                        match cmd {
                            Cmd::OpenUrl(url) => open_url(&url),
                            other => {
                                let _ = cmd_tx.send(other);
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    })();
    ratatui::restore();
    drop(cmd_tx);
    let _ = worker.join();
    result
}

/// Opens `url` in the default browser (http/https only; output discarded).
pub fn open_url(url: &str) {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return;
    }
    use std::process::{Command, Stdio};
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    let _ = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
