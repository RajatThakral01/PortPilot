//! Process-tree killer used by the kill switch.

use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use lpm_application::error::{AppError, AppResult};
use lpm_application::ports::{KilledProcess, ProcessKiller};
use sysinfo::{Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, Signal, System};

/// Kills a process and all its descendants using `sysinfo`
/// (SIGTERM → SIGKILL on Unix, TerminateProcess on Windows).
#[derive(Debug, Default, Clone)]
pub struct SysinfoProcessKiller;

/// Root pid plus every descendant, deepest first.
fn tree(sys: &System, root: Pid) -> Vec<Pid> {
    let mut children: HashMap<Pid, Vec<Pid>> = HashMap::new();
    for (pid, p) in sys.processes() {
        if let Some(parent) = p.parent() {
            children.entry(parent).or_default().push(*pid);
        }
    }
    let mut order = Vec::new();
    let mut stack = vec![root];
    while let Some(p) = stack.pop() {
        if order.contains(&p) {
            continue;
        }
        order.push(p);
        stack.extend(children.get(&p).into_iter().flatten().copied());
    }
    order.reverse();
    order
}

/// True while `pid` is still running. A zombie (exited, waiting for its
/// parent to reap it) holds no ports or resources, so it counts as gone.
fn alive(sys: &System, pid: Pid) -> bool {
    sys.process(pid)
        .is_some_and(|p| !matches!(p.status(), ProcessStatus::Zombie | ProcessStatus::Dead))
}

fn kill_sync(pid: u32, force: bool) -> AppResult<KilledProcess> {
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let root = Pid::from_u32(pid);
    if sys.process(root).is_none() {
        return Err(AppError::not_found("process", pid));
    }
    let pids = tree(&sys, root);
    if !force && cfg!(unix) {
        for p in &pids {
            if let Some(proc_) = sys.process(*p) {
                let _ = proc_.kill_with(Signal::Term);
            }
        }
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(100));
            sys.refresh_processes_specifics(
                ProcessesToUpdate::Some(&pids),
                true,
                ProcessRefreshKind::nothing(),
            );
            if pids.iter().all(|p| !alive(&sys, *p)) {
                break;
            }
        }
    }
    for p in &pids {
        if let Some(proc_) = sys.process(*p) {
            proc_.kill();
        }
    }
    std::thread::sleep(Duration::from_millis(200));
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[root]),
        true,
        ProcessRefreshKind::nothing(),
    );
    if alive(&sys, root) {
        return Err(AppError::runtime(format!(
            "process {pid} could not be killed (insufficient permissions?)"
        )));
    }
    Ok(KilledProcess {
        pid,
        killed_pids: pids.iter().map(|p| p.as_u32()).collect(),
    })
}

#[async_trait]
impl ProcessKiller for SysinfoProcessKiller {
    async fn kill_tree(&self, pid: u32, force: bool) -> AppResult<KilledProcess> {
        tokio::task::spawn_blocking(move || kill_sync(pid, force))
            .await
            .map_err(|e| AppError::internal(e.to_string()))?
    }
}
