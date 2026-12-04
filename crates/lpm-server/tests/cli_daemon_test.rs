//! The real `lpm` binary: commands, background daemon start/stop, ports and
//! kill over the API. Uses its own data dir and a free port.
use std::process::{Command, Output};

struct Env {
    data: tempfile::TempDir,
    port: u16,
}

impl Env {
    fn new() -> Self {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        Self {
            data: tempfile::tempdir().unwrap(),
            port,
        }
    }

    fn lpm(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_lpm"))
            .args(args)
            .env("LPM_DATA_DIR", self.data.path())
            .env("LPM_PORT", self.port.to_string())
            .env("LPM_STOP_GRACE_SECS", "1")
            .env_remove("LPM_API_TOKEN")
            .output()
            .unwrap()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = self.lpm(&["daemon", "stop"]);
    }
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn help_version_and_bad_args() {
    let e = Env::new();
    let v = e.lpm(&["--version"]);
    assert!(v.status.success());
    assert!(text(&v).contains(env!("CARGO_PKG_VERSION")));
    let h = e.lpm(&["help"]);
    assert!(text(&h).contains("lpm kill <port>"));
    let bad = e.lpm(&["frobnicate"]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(text(&bad).contains("unknown command"));
    let bad_port = e.lpm(&["kill", "abc"]);
    assert_eq!(bad_port.status.code(), Some(2));
}

#[test]
fn widget_refuses_without_a_terminal() {
    let e = Env::new();
    let o = e.lpm(&[]);
    assert!(!o.status.success());
    assert!(text(&o).contains("needs a terminal"), "{}", text(&o));
}

#[test]
fn daemon_lifecycle_ports_and_kill() {
    let e = Env::new();
    let s = e.lpm(&["daemon", "status"]);
    assert_eq!(s.status.code(), Some(3), "{}", text(&s));

    let start = e.lpm(&["daemon", "start"]);
    assert!(start.status.success(), "{}", text(&start));
    assert!(text(&start).contains(&format!(":{}", e.port)));
    assert!(e.data.path().join("token").is_file());

    let status = e.lpm(&["daemon", "status"]);
    assert!(status.status.success(), "{}", text(&status));
    assert!(text(&status).contains("running"));

    // a second start is a no-op
    assert!(e.lpm(&["daemon", "start"]).status.success());

    // the daemon's own port shows up
    let ports = e.lpm(&["ports", "--all", "--json"]);
    assert!(ports.status.success(), "{}", text(&ports));
    let v: serde_json::Value = serde_json::from_slice(&ports.stdout).unwrap();
    assert!(
        v.as_array()
            .unwrap()
            .iter()
            .any(|p| p["port"] == serde_json::json!(e.port)),
        "{v}"
    );

    // kill a throwaway listener in a child process
    let (port, mut child) = spawn_listener();
    let k = e.lpm(&["kill", &port.to_string()]);
    assert!(k.status.success(), "{}", text(&k));
    assert!(text(&k).contains("is free"), "{}", text(&k));
    let _ = child.wait();

    // LPM refuses to kill itself
    let own = e.lpm(&["kill", &e.port.to_string()]);
    assert!(!own.status.success(), "{}", text(&own));

    let stop = e.lpm(&["daemon", "stop"]);
    assert!(stop.status.success(), "{}", text(&stop));
    assert!(text(&stop).contains("stopped"));
    assert_eq!(e.lpm(&["daemon", "status"]).status.code(), Some(3));
    assert!(text(&e.lpm(&["daemon", "stop"])).contains("not running"));
}

/// Starts `lpm-testbin` (a tiny HTTP server) on a free port.
fn spawn_listener() -> (u16, std::process::Child) {
    let name = if cfg!(windows) {
        "lpm-testbin.exe"
    } else {
        "lpm-testbin"
    };
    let bin = std::path::Path::new(env!("CARGO_BIN_EXE_lpm"))
        .parent()
        .unwrap()
        .join(name);
    if !bin.is_file() {
        #[allow(clippy::disallowed_methods)]
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        assert!(Command::new(cargo)
            .args(["build", "-p", "lpm-testbin"])
            .status()
            .unwrap()
            .success());
    }
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut child = Command::new(bin).env("PORT", port.to_string()).spawn().unwrap();
    for _ in 0..100 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return (port, child);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    panic!("testbin did not listen on {port}");
}

#[test]
fn config_from_the_terminal() {
    let e = Env::new();
    // `lpm config` starts the daemon if needed and lists every setting.
    let list = e.lpm(&["config"]);
    assert!(list.status.success(), "{}", text(&list));
    for key in [
        "port-range",
        "scan-depth",
        "stop-on-exit",
        "max-running",
        "startup-timeout",
        "health-interval",
        "log-lines",
        "theme",
    ] {
        assert!(text(&list).contains(key), "{key}: {}", text(&list));
    }

    let set = e.lpm(&["config", "set", "scan-depth", "4"]);
    assert!(set.status.success(), "{}", text(&set));
    assert!(text(&set).contains("scan-depth = 4"));
    assert_eq!(
        String::from_utf8_lossy(&e.lpm(&["config", "get", "scan-depth"]).stdout).trim(),
        "4"
    );

    let range = e.lpm(&["config", "set", "port-range", "4100-4199"]);
    assert!(
        text(&range).contains("port-range = 4100-4199"),
        "{}",
        text(&range)
    );
    let timeout = e.lpm(&["config", "set", "startup-timeout", "90"]);
    assert!(timeout.status.success(), "{}", text(&timeout));
    assert_eq!(
        String::from_utf8_lossy(&e.lpm(&["config", "get", "health-interval"]).stdout).trim(),
        "5"
    );

    // The server's validation message comes through.
    let bad = e.lpm(&["config", "set", "scan-depth", "9"]);
    assert!(!bad.status.success());
    assert!(
        text(&bad).to_lowercase().contains("scan_depth") || text(&bad).contains("1"),
        "{}",
        text(&bad)
    );
    assert_eq!(e.lpm(&["config", "set", "colour", "x"]).status.code(), Some(2));

    // Single user: no accounts, no admin key, the install token is enough.
    assert!(!e.data.path().join("admin.key").exists());
    assert_eq!(e.lpm(&["users"]).status.code(), Some(2), "`lpm users` is gone");

    // `lpm daemon stop` stops it.
    let stop = e.lpm(&["daemon", "stop"]);
    assert!(stop.status.success(), "{}", text(&stop));
    assert_eq!(e.lpm(&["daemon", "status"]).status.code(), Some(3));
}
