//! Kill switch: free a port by killing whatever holds it, and an emergency
//! stop for running services.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use futures::future::join_all;
use lpm_domain::graph::stop_order;
use lpm_domain::ids::{ProjectId, ServiceId};
use serde::{Deserialize, Serialize};

use crate::core::Core;
use crate::error::{AppError, AppResult};
use crate::ports::ProbeResult;

/// Result of `POST /ports/{port}/kill`.
#[derive(Debug, Clone, Serialize)]
pub struct KillResult {
    /// Port.
    pub port: u16,
    /// `lpm_service` (stopped through PortPilot) or `process` (killed).
    pub method: &'static str,
    /// Root pid (process kills).
    pub pid: Option<u32>,
    /// Process name.
    pub process_name: Option<String>,
    /// Every pid that was signalled.
    pub killed_pids: Vec<u32>,
    /// Port verified free afterwards.
    pub freed: bool,
}

/// Result of `POST /system/emergency-stop`.
#[derive(Debug, Clone, Serialize)]
pub struct EmergencyStopResult {
    /// Services that were stopped.
    pub stopped: usize,
    /// Protected services left running (`project/service`).
    pub skipped_protected: Vec<String>,
    /// Services that did not stop in time (`project/service`).
    pub still_running: Vec<String>,
}

/// `POST /system/emergency-stop` body.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct StopAllInput {
    /// Must be `STOP`.
    #[serde(default)]
    pub confirm: String,
    /// Protected services to stop anyway.
    #[serde(default)]
    pub include_protected: Vec<ServiceId>,
}

impl Core {
    async fn wait_free(&self, port: u16) -> bool {
        for _ in 0..30 {
            if self.p.probe.probe(port).await == ProbeResult::Free {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        false
    }

    /// Kills whatever listens on `port`.
    ///
    /// * PortPilot services are force-stopped through PortPilot (state stays
    ///   consistent).
    /// * Other processes: the whole tree is killed. Refuses system pids
    ///   (<= 4), PortPilot itself and containers PortPilot does not manage.
    pub async fn kill_port(&self, port: u16, force: bool) -> AppResult<KillResult> {
        let listeners = self.scan_listeners().await?;
        let l = listeners
            .items
            .into_iter()
            .find(|l| l.listener.port == port)
            .ok_or_else(|| AppError::not_found("listener on port", port))?;

        if let Some(m) = &l.managed_by {
            self.stop_service(m.service_id, true, true).await?;
            let freed = self.wait_free(port).await;
            return Ok(KillResult {
                port,
                method: "lpm_service",
                pid: None,
                process_name: None,
                killed_pids: vec![],
                freed,
            });
        }

        let pid = l.listener.pid.ok_or_else(|| {
            AppError::forbidden(
                "the OS did not report which process owns this port (run PortPilot as administrator)",
            )
        })?;
        if pid == std::process::id() {
            return Err(AppError::forbidden("refusing to kill PortPilot itself"));
        }
        if l.system {
            return Err(AppError::forbidden(
                "refusing to kill an operating-system process (system process or port below 1024)",
            ));
        }
        if l.listener.container.is_some() {
            return Err(AppError::forbidden(
                "this port belongs to a container not managed by PortPilot; stop it with Docker",
            ));
        }
        let killed = self.p.killer.kill_tree(pid, force).await?;
        let freed = self.wait_free(port).await;
        Ok(KillResult {
            port,
            method: "process",
            pid: Some(pid),
            process_name: l.listener.process_name,
            killed_pids: killed.killed_pids,
            freed,
        })
    }

    /// "Stop all": gracefully stops every running PortPilot service,
    /// project by project in reverse dependency order.
    ///
    /// * `confirm` must be exactly `STOP` (guards against accidental calls).
    /// * Protected services keep running unless listed in `include_protected`.
    /// * Processes PortPilot did not start are never touched.
    pub async fn emergency_stop(&self, input: StopAllInput) -> AppResult<EmergencyStopResult> {
        if input.confirm != "STOP" {
            return Err(AppError::validation("confirm", "type STOP to confirm"));
        }
        let mut by_project: HashMap<ProjectId, Vec<ServiceId>> = HashMap::new();
        for sid in self.sup.active_services() {
            let Some(pid) = self.sup.project_of(sid) else {
                continue;
            };
            by_project.entry(pid).or_default().push(sid);
        }
        let mut skipped = Vec::new();
        let mut plans = Vec::new();
        let mut selected = Vec::new();
        for (pid, active) in by_project {
            let Ok(project) = self.load_project(pid).await else {
                continue;
            };
            let mut chosen = HashSet::new();
            for sid in active {
                let Some(svc) = project.services.iter().find(|s| s.id == sid) else {
                    continue;
                };
                if svc.protected && !input.include_protected.contains(&sid) {
                    skipped.push(format!("{}/{}", project.name, svc.name));
                } else {
                    chosen.insert(sid);
                }
            }
            if chosen.is_empty() {
                continue;
            }
            let order: Vec<Vec<ServiceId>> = match stop_order(&project.services) {
                Ok(o) => o
                    .into_iter()
                    .map(|l| l.into_iter().filter(|s| chosen.contains(s)).collect::<Vec<_>>())
                    .filter(|l| !l.is_empty())
                    .collect(),
                Err(_) => vec![chosen.iter().copied().collect()],
            };
            selected.extend(chosen.iter().map(|sid| {
                let name = project
                    .services
                    .iter()
                    .find(|s| s.id == *sid)
                    .map(|s| s.name.clone())
                    .unwrap_or_default();
                (*sid, format!("{}/{}", project.name, name))
            }));
            plans.push(order);
        }
        join_all(plans.iter().map(|o| self.run_stop_order(o))).await;
        let still_running: Vec<String> = selected
            .iter()
            .filter(|(sid, _)| self.sup.info(*sid).state.is_active())
            .map(|(_, n)| n.clone())
            .collect();
        skipped.sort();
        let n = selected.len() - still_running.len();
        Ok(EmergencyStopResult {
            stopped: n,
            skipped_protected: skipped,
            still_running,
        })
    }
}
