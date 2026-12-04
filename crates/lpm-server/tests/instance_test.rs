//! The service's own port: fallback when busy, strict `LPM_PORT`, the
//! `server.json` record and one service per data folder.

use std::net::{IpAddr, Ipv4Addr, TcpListener};

use lpm_adapters::ports::native_probe::probe_sync;
use lpm_application::ports::ProbeResult;
use lpm_server::instance::{self, ServerInfo};

const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

/// A port held by "another program" for the duration of the test.
fn busy_port() -> (TcpListener, u16) {
    let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = l.local_addr().unwrap().port();
    (l, port)
}

#[tokio::test]
async fn busy_default_port_falls_back_to_a_free_one() {
    let (_other, port) = busy_port();
    let listener = instance::bind(LOOPBACK, port, false).await.unwrap();
    let got = listener.local_addr().unwrap().port();
    assert_ne!(got, port, "must not share the busy port");
}

#[tokio::test]
async fn free_preferred_port_is_used_as_is() {
    // A port nothing holds on any address (OS-picked ports can be in use on
    // 0.0.0.0 or ::1 by other programs, which the fallback rightly avoids).
    let port = (20_000..30_000)
        .find(|&p| probe_sync(p) == ProbeResult::Free)
        .expect("a free port");
    let listener = instance::bind(LOOPBACK, port, false).await.unwrap();
    assert_eq!(listener.local_addr().unwrap().port(), port);
}

#[tokio::test]
async fn explicit_port_never_moves() {
    let (_other, port) = busy_port();
    let err = instance::bind(LOOPBACK, port, true)
        .await
        .unwrap_err()
        .to_string();
    assert!(
        err.contains(&format!("port {port} (LPM_PORT) is already in use")),
        "{err}"
    );
    assert!(err.contains("remove LPM_PORT"), "{err}");
}

#[test]
fn server_file_round_trip_and_removal() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(instance::read(dir.path()), None);
    let info = ServerInfo {
        base: "http://127.0.0.1:7881".into(),
        port: 7881,
        pid: 42,
        version: "1.1.0".into(),
    };
    instance::write(dir.path(), &info).unwrap();
    assert_eq!(instance::read(dir.path()), Some(info));
    // Another process's record is left alone; our own is removed.
    instance::remove(dir.path(), 7);
    assert!(instance::read(dir.path()).is_some());
    instance::remove(dir.path(), 42);
    assert_eq!(instance::read(dir.path()), None);
}

#[test]
fn corrupt_server_file_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(instance::SERVER_FILE), "{not json").unwrap();
    assert_eq!(instance::read(dir.path()), None);
}

#[test]
fn only_one_service_per_data_folder() {
    let dir = tempfile::tempdir().unwrap();
    let first = instance::lock(dir.path()).unwrap();
    let info = ServerInfo {
        base: "http://127.0.0.1:7883".into(),
        port: 7883,
        pid: 1,
        version: "1.1.0".into(),
    };
    instance::write(dir.path(), &info).unwrap();
    let err = instance::lock(dir.path()).unwrap_err().to_string();
    assert!(err.contains("already running at http://127.0.0.1:7883"), "{err}");
    // Another data folder is independent.
    let other = tempfile::tempdir().unwrap();
    assert!(instance::lock(other.path()).is_ok());
    // Released when the service ends.
    drop(first);
    assert!(instance::lock(dir.path()).is_ok());
}
