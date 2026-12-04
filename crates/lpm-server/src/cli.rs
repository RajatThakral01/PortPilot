//! `lpm` command line: parsing and the non-server commands.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::io::IsTerminal;
use std::process::ExitCode;

use lpm_tui::Mode;

use crate::config::Config;
use crate::daemon::Daemon;
use crate::settings_cli::{self, ConfigCmd};

/// Parsed command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Terminal UI (widget or full page).
    Ui(UiMode),
    /// Run the server in the foreground.
    Serve,
    /// `daemon start|stop|restart|status|logs`.
    Daemon(String),
    /// Print listening ports.
    Ports {
        /// Include system processes.
        all: bool,
        /// JSON output.
        json: bool,
    },
    /// Kill whatever holds a port.
    Kill {
        /// Port.
        port: u16,
        /// Skip the graceful stop.
        force: bool,
    },
    /// `lpm config …`: settings.
    Config(ConfigCmd),
    /// Print the version.
    Version,
    /// Print usage.
    Help,
}

/// UI mode chosen on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiMode {
    /// `lpm`.
    Widget,
    /// `lpm ui`.
    Full,
}

/// Usage text.
pub const USAGE: &str = "\
PortPilot — local dev ports and projects

USAGE
  lpm                  ports widget: listening ports, kill with x (stays open)
  lpm ui               full page: ports, projects, services, logs
  lpm ports [--all] [--json]
                       print listening ports (--all includes system processes)
  lpm kill <port> [--force]
                       end the process tree holding <port>
  lpm config           list the settings
  lpm config set <setting> <value>
                       change one, e.g. lpm config set port-range 4000-4999
  lpm daemon <start|stop|restart|status|logs>
                       manage the background PortPilot service
  lpm serve            run PortPilot in the foreground (Docker, service managers)
  lpm version          print the version
  lpm help             show this help

In the widget press f for the full page and ? for all keys. Closing the
terminal leaves your services running; `lpm daemon stop` stops PortPilot.
Settings: `lpm config`. Startup options: LPM_* environment variables.
";

/// Parses `args` (without the program name).
pub fn parse(args: &[String]) -> Result<Command, String> {
    let mut it = args.iter().map(String::as_str);
    let Some(first) = it.next() else {
        return Ok(Command::Ui(UiMode::Widget));
    };
    let rest: Vec<&str> = it.collect();
    let flag = |f: &str| rest.contains(&f);
    let unknown = |allowed: &[&str]| -> Result<(), String> {
        match rest.iter().find(|a| a.starts_with('-') && !allowed.contains(a)) {
            Some(a) => Err(format!("unknown option {a}")),
            None => Ok(()),
        }
    };
    match first {
        "widget" | "w" => Ok(Command::Ui(UiMode::Widget)),
        "ui" | "full" | "top" => Ok(Command::Ui(UiMode::Full)),
        "serve" | "server" => Ok(Command::Serve),
        "daemon" | "d" => {
            let sub = rest.first().copied().unwrap_or("status");
            match sub {
                "start" | "stop" | "restart" | "status" | "logs" => Ok(Command::Daemon(sub.to_string())),
                other => Err(format!(
                    "unknown daemon command `{other}` (start, stop, restart, status, logs)"
                )),
            }
        }
        "ports" | "ls" | "ps" => {
            unknown(&["--all", "-a", "--json"])?;
            Ok(Command::Ports {
                all: flag("--all") || flag("-a"),
                json: flag("--json"),
            })
        }
        "kill" | "free" => {
            unknown(&["--force", "-f"])?;
            let port = rest
                .iter()
                .find(|a| !a.starts_with('-'))
                .ok_or("usage: lpm kill <port> [--force]")?
                .trim_start_matches(':')
                .parse::<u16>()
                .map_err(|_| "the port must be a number between 1 and 65535".to_string())?;
            if port == 0 {
                return Err("the port must be a number between 1 and 65535".into());
            }
            Ok(Command::Kill {
                port,
                force: flag("--force") || flag("-f"),
            })
        }
        "config" | "settings" => settings_cli::parse_config(&rest).map(Command::Config),
        "version" | "--version" | "-V" => Ok(Command::Version),
        "help" | "--help" | "-h" => Ok(Command::Help),
        other => Err(format!("unknown command `{other}`")),
    }
}

/// Runs a non-`serve` command.
pub fn run(cmd: Command, config: &Config) -> ExitCode {
    let daemon = Daemon::from_config(config);
    let result = match cmd {
        Command::Ui(mode) => ui(&daemon, mode),
        Command::Daemon(sub) => daemon_cmd(&daemon, &sub),
        Command::Ports { all, json } => ports(&daemon, all, json),
        Command::Kill { port, force } => kill(&daemon, port, force),
        Command::Config(c) => connect(&daemon).and_then(|cl| settings_cli::config(&cl, c)),
        Command::Serve | Command::Version | Command::Help => Ok(()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lpm: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// Client of the running daemon (started if needed).
fn connect(daemon: &Daemon) -> anyhow::Result<lpm_tui::client::Client> {
    daemon.ensure_running()?;
    daemon.client()
}

fn ui(daemon: &Daemon, mode: UiMode) -> anyhow::Result<()> {
    if !std::io::stdout().is_terminal() {
        anyhow::bail!("`lpm` needs a terminal. For scripts use `lpm ports` or `lpm kill <port>`.");
    }
    let health = daemon.ensure_running()?;
    let client = daemon.client()?;
    let mode = match mode {
        UiMode::Widget => Mode::Widget,
        UiMode::Full => Mode::Full,
    };
    lpm_tui::run(client, mode, &health.version, env!("CARGO_PKG_VERSION"))
}

fn daemon_cmd(daemon: &Daemon, sub: &str) -> anyhow::Result<()> {
    match sub {
        "start" => {
            let h = daemon.start()?;
            println!(
                "PortPilot daemon v{} running at {} ({})",
                h.version,
                daemon.base(),
                h.runtime
            );
        }
        "stop" => {
            if daemon.stop()? {
                println!("PortPilot daemon stopped");
            } else {
                println!("PortPilot daemon is not running");
            }
        }
        "restart" => {
            daemon.stop()?;
            let h = daemon.start()?;
            println!("PortPilot daemon v{} running at {}", h.version, daemon.base());
        }
        "logs" => {
            println!("{}", daemon.log_path().display());
            println!("{}", crate::daemon::tail(&daemon.log_path(), 40));
        }
        _ => match daemon.health() {
            Some(h) => println!(
                "running · v{} · {} · {}\ndata: {}",
                h.version,
                h.runtime,
                daemon.base(),
                daemon.data_dir.display()
            ),
            None => {
                println!("not running (starts automatically with `lpm`)");
                std::process::exit(3);
            }
        },
    }
    Ok(())
}

fn ports(daemon: &Daemon, all: bool, json: bool) -> anyhow::Result<()> {
    daemon.ensure_running()?;
    let mut items = daemon
        .client()?
        .listeners()
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .items;
    items.retain(|l| all || !l.system);
    items.sort_by_key(|l| l.port);
    if json {
        let v: Vec<_> = items
            .iter()
            .map(|l| {
                serde_json::json!({
                    "port": l.port, "pid": l.pid, "process": l.process_name,
                    "where": l.place(), "command": l.command, "system": l.system,
                    "lpm": l.managed_by.as_ref().map(|m| serde_json::json!({
                        "project": m.project_name, "service": m.service_name })),
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }
    if items.is_empty() {
        println!(
            "Nothing is listening{}.",
            if all {
                ""
            } else {
                " (use --all to include system processes)"
            }
        );
        return Ok(());
    }
    println!("{:<6} {:<20} {:<8} WHERE", "PORT", "PROCESS", "PID");
    for l in &items {
        let pid = l.pid.map(|p| p.to_string()).unwrap_or_default();
        println!(
            "{:<6} {:<20} {:<8} {}",
            l.port,
            truncate(l.process(), 20),
            pid,
            l.place()
        );
    }
    Ok(())
}

fn kill(daemon: &Daemon, port: u16, force: bool) -> anyhow::Result<()> {
    daemon.ensure_running()?;
    let r = daemon
        .client()?
        .kill(port, force)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let who = r.process_name.unwrap_or_else(|| "process".into());
    if r.method == "lpm_service" {
        println!("Stopped the PortPilot service on :{port}");
    } else if r.freed {
        println!("Killed {who} (pids {:?}); :{port} is free", r.killed_pids);
    } else {
        anyhow::bail!("killed {who}, but :{port} is still in use");
    }
    Ok(())
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(n - 1).collect();
        t.push('…');
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(a: &[&str]) -> Result<Command, String> {
        parse(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn no_args_opens_widget() {
        assert_eq!(p(&[]), Ok(Command::Ui(UiMode::Widget)));
        assert_eq!(p(&["ui"]), Ok(Command::Ui(UiMode::Full)));
    }

    #[test]
    fn parses_kill() {
        assert_eq!(
            p(&["kill", "3000"]),
            Ok(Command::Kill {
                port: 3000,
                force: false
            })
        );
        assert_eq!(
            p(&["kill", ":5173", "-f"]),
            Ok(Command::Kill {
                port: 5173,
                force: true
            })
        );
        assert!(p(&["kill"]).is_err());
        assert!(p(&["kill", "0"]).is_err());
        assert!(p(&["kill", "70000"]).is_err());
        assert!(p(&["kill", "80", "--nope"]).is_err());
    }

    #[test]
    fn parses_ports_and_daemon() {
        assert_eq!(
            p(&["ports", "--all"]),
            Ok(Command::Ports {
                all: true,
                json: false
            })
        );
        assert_eq!(p(&["daemon"]), Ok(Command::Daemon("status".into())));
        assert_eq!(p(&["daemon", "stop"]), Ok(Command::Daemon("stop".into())));
        assert!(p(&["daemon", "explode"]).is_err());
        assert_eq!(p(&["serve"]), Ok(Command::Serve));
        assert!(p(&["bogus"]).is_err());
    }
}
