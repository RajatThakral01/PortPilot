//! Listener discovery: OS output parsers + a live scan of this machine.
mod common;

use lpm_adapters::ports::listeners::{
    find_project_root, parse_lsof, parse_netstat_windows, parse_proc_net_tcp, parse_ss, NativeListenerScanner,
};
use lpm_application::ports::ListenerScanner;

#[test]
fn windows_netstat() {
    let out = "\nActive Connections\n\n  Proto  Local Address          Foreign Address        State           PID\n  TCP    0.0.0.0:135            0.0.0.0:0              LISTENING       1288\n  TCP    127.0.0.1:3100         0.0.0.0:0              ABHÖREN         4124\n  TCP    127.0.0.1:50000        127.0.0.1:3100         ESTABLISHED     99\n  TCP    [::]:445               [::]:0                 LISTENING       4\n";
    let rows = parse_netstat_windows(out);
    assert_eq!(
        rows,
        vec![
            (135, "0.0.0.0".to_string(), Some(1288)),
            (3100, "127.0.0.1".to_string(), Some(4124)),
            (445, "::".to_string(), Some(4)),
        ],
        "listening detected by foreign *:0 regardless of locale; established skipped"
    );
}

#[test]
fn macos_lsof() {
    let out = "p501\ncnode\nn*:3000\nn[::1]:5173\np77\ncpython3.12\nn127.0.0.1:8000\n";
    assert_eq!(
        parse_lsof(out),
        vec![
            (3000, "*".into(), Some(501)),
            (5173, "::1".into(), Some(501)),
            (8000, "127.0.0.1".into(), Some(77))
        ]
    );
}

#[test]
fn linux_ss_and_proc() {
    let out = "LISTEN 0 4096 127.0.0.1:631 0.0.0.0:* users:((\"cupsd\",pid=812,fd=7))\nLISTEN 0 511 *:3000 *:* users:((\"node\",pid=4242,fd=21))\n";
    assert_eq!(
        parse_ss(out),
        vec![
            (631, "127.0.0.1".into(), Some(812)),
            (3000, "*".into(), Some(4242))
        ]
    );
    let proc = "  sl  local_address rem_address   st\n   0: 0100007F:0BB8 00000000:0000 0A 00000000\n   1: 0100007F:1F90 0100007F:C350 01 00000000\n";
    assert_eq!(parse_proc_net_tcp(proc), vec![(3000, "*".into(), None)]);
}

#[test]
fn project_root_detection() {
    let t = tempfile::tempdir().unwrap();
    common::write_tree(
        t.path(),
        &[
            ("repo/.git/HEAD", "x"),
            ("repo/web/src/a.txt", ""),
            ("solo/package.json", "{}"),
        ],
    );
    assert_eq!(
        find_project_root(&t.path().join("repo/web/src")).unwrap(),
        t.path().join("repo")
    );
    assert_eq!(
        find_project_root(&t.path().join("solo")).unwrap(),
        t.path().join("solo")
    );
    assert!(find_project_root(&t.path().join("nothing-here")).is_none());
}

#[tokio::test]
async fn live_scan_finds_our_own_listener() {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let found = NativeListenerScanner::default().scan().await.unwrap();
    let me = found.iter().find(|x| x.port == port).expect("own port listed");
    assert_eq!(me.pid, Some(std::process::id()));
    assert!(me
        .process_name
        .as_deref()
        .unwrap_or("")
        .contains("listeners_test"));
    assert!(me.cwd.is_some());
    assert!(
        found.windows(2).all(|w| w[0].port < w[1].port),
        "sorted and unique by port"
    );
}
