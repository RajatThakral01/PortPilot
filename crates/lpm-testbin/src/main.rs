//! `lpm-testbin`: a tiny HTTP server for runtime tests.
//!
//! Flags: `--port N` (default `$PORT`), `--crash-after MS` (exit code 3),
//! `--ignore-sigterm` (unix), `--spawn-child` (grandchild listening on
//! port+1), `--never-listen`.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    #[allow(clippy::disallowed_methods)]
    let port: u16 = arg_value(&args, "--port")
        .or_else(|| std::env::var("PORT").ok())
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);

    #[cfg(unix)]
    if has("--ignore-sigterm") {
        // SAFETY: installing SIG_IGN for SIGTERM is always valid.
        unsafe {
            libc::signal(libc::SIGTERM, libc::SIG_IGN);
        }
    }

    if has("--spawn-child") {
        let exe = std::env::current_exe().expect("current exe");
        let mut cmd = std::process::Command::new(exe);
        cmd.args(["--port", &(port + 1).to_string()]);
        if has("--ignore-sigterm") {
            cmd.arg("--ignore-sigterm");
        }
        #[allow(clippy::zombie_processes)] // intentionally detached grandchild for tree-kill tests
        let child = cmd.spawn().expect("spawn child");
        println!("spawned child pid {}", child.id());
    }

    if has("--never-listen") {
        println!("running without listening");
        loop {
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    if let Some(ms) = arg_value(&args, "--crash-after").and_then(|v| v.parse::<u64>().ok()) {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            eprintln!("crashing on purpose");
            std::process::exit(3);
        });
    }

    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("bind failed: {e}");
            std::process::exit(2);
        }
    };
    println!("listening on {port}");
    eprintln!("\u{1b}[32mcolored stderr line\u{1b}[0m");
    for stream in listener.incoming() {
        let Ok(mut s) = stream else { continue };
        let mut buf = [0u8; 1024];
        let n = s.read(&mut buf).unwrap_or(0);
        let first = String::from_utf8_lossy(&buf[..n])
            .lines()
            .next()
            .unwrap_or("")
            .to_string();
        if !first.is_empty() {
            println!("request: {first}");
        }
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
    }
}
