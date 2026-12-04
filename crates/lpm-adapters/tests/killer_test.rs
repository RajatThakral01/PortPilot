//! Process-tree killer against real processes.
mod common;

use std::time::Duration;

use lpm_adapters::killer::SysinfoProcessKiller;
use lpm_adapters::ports::native_probe::probe_sync;
use lpm_application::ports::*;
use lpm_application::ErrorKind;

#[tokio::test]
async fn killer_ends_a_real_process_tree() {
    let port = common::free_pair();
    let mut child = std::process::Command::new(common::testbin())
        .args(["--port", &port.to_string(), "--spawn-child"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..100 {
        if probe_sync(port) == ProbeResult::InUse && probe_sync(port + 1) == ProbeResult::InUse {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let r = SysinfoProcessKiller.kill_tree(child.id(), false).await.unwrap();
    assert!(
        r.killed_pids.len() >= 2,
        "parent + grandchild: {:?}",
        r.killed_pids
    );
    let _ = child.wait();
    let mut free = false;
    for _ in 0..50 {
        if probe_sync(port) == ProbeResult::Free && probe_sync(port + 1) == ProbeResult::Free {
            free = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(free, "both ports released");
    assert_eq!(
        SysinfoProcessKiller
            .kill_tree(child.id(), true)
            .await
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
}
