#![allow(dead_code, missing_docs)]
use std::path::{Path, PathBuf};

/// Path of the `lpm-testbin` executable, building it on demand.
pub fn testbin() -> PathBuf {
    let name = if cfg!(windows) {
        "lpm-testbin.exe"
    } else {
        "lpm-testbin"
    };
    let find = || {
        let exe = std::env::current_exe().unwrap();
        exe.ancestors().map(|a| a.join(name)).find(|p| p.is_file())
    };
    if let Some(p) = find() {
        return p;
    }
    #[allow(clippy::disallowed_methods)]
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let st = std::process::Command::new(cargo)
        .args(["build", "-p", "lpm-testbin"])
        .status()
        .unwrap();
    assert!(st.success(), "building lpm-testbin failed");
    find().expect("lpm-testbin not found after build")
}

/// A currently free TCP port.
pub fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// Writes `files` (relative path → content) under `root`.
pub fn write_tree(root: &Path, files: &[(&str, &str)]) {
    for (rel, content) in files {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, content).unwrap();
    }
}

/// Two consecutive free ports outside the OS ephemeral range (avoids races
/// with other tests that bind port 0).
pub fn free_pair() -> u16 {
    let start = 20_000 + (std::process::id() % 4_000) as u16 * 2;
    (0..2_000u16)
        .map(|i| start + i * 2)
        .find(|p| {
            std::net::TcpListener::bind(("127.0.0.1", *p)).is_ok()
                && std::net::TcpListener::bind(("127.0.0.1", *p + 1)).is_ok()
        })
        .expect("free port pair")
}
