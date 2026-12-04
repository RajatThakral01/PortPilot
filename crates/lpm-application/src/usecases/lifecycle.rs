//! Start / stop / restart of services and projects, reconciliation, shutdown.

use std::sync::Arc;
use std::time::Duration;

use futures::future::join_all;
use lpm_domain::allocation::BlockedPort;
use lpm_domain::env::{compose, EnvMap};
use lpm_domain::event::DomainEvent;
use lpm_domain::graph::{start_order, stop_order};
use lpm_domain::ids::{ProjectId, RunId, ServiceId};
use lpm_domain::link::LinkStatus;
use lpm_domain::project::Project;
use lpm_domain::run::{EndReason, RunRecord};
use lpm_domain::service::{Framework, Service, ServiceKind};
use lpm_domain::state::{RuntimeState, StateEvent};
use tokio::sync::{mpsc, oneshot};

use crate::core::Core;
use crate::error::{AppError, AppResult, ErrorKind};
use crate::ports::{RuntimeError, ServiceLaunch};
use crate::supervisor::actor::{launch_run, run_actor, Active, ActorCmd, ActorSpec};
use crate::views::ServiceView;

/// Env computed by LPM for a launch, split by source.
pub(crate) struct ComputedEnv {
    /// PORT, HOST, BROWSER, polling flags, LPM ids.
    pub lpm: EnvMap,
    /// Variables from active links.
    pub links: EnvMap,
}

fn runtime_error(e: RuntimeError) -> AppError {
    match e {
        RuntimeError::PortConflict(p) => {
            AppError::new(ErrorKind::PortInUse, e.to_string()).with_details(serde_json::json!({ "port": p }))
        }
        RuntimeError::ProgramNotFound(_) | RuntimeError::WorkingDirMissing(_) => {
            AppError::runtime(e.to_string())
        }
        RuntimeError::Failed(m) => AppError::runtime(m),
    }
}

impl Core {
    /// Computes LPM + link variables for a service on `port`.
    pub(crate) async fn computed_env(&self, s: &Service, port: Option<u16>) -> AppResult<ComputedEnv> {
        let host = self.p.runtime.bind_host();
        let mut lpm = EnvMap::new();
        if let (Some(p), Some(var)) = (port, s.port_strategy.env_var()) {
            lpm.insert(var.to_string(), p.to_string());
        }
        if s.framework == Framework::Cra {
            lpm.insert("HOST".into(), host.into());
        }
        if s.kind == ServiceKind::Frontend {
            lpm.insert("BROWSER".into(), "none".into());
        }
        if self.opts.docker_mode {
            for k in [
                "CHOKIDAR_USEPOLLING",
                "WATCHPACK_POLLING",
                "WATCHFILES_FORCE_POLLING",
            ] {
                lpm.insert(k.into(), "true".into());
            }
        }
        lpm.insert("LPM_SERVICE_ID".into(), s.id.to_string());
        lpm.insert("LPM_PROJECT_ID".into(), s.project_id.to_string());

        let mut links = EnvMap::new();
        for link in self.p.links.list_by_project(s.project_id).await? {
            if link.consumer_service_id != s.id || link.status != LinkStatus::Active {
                continue;
            }
            let Some(provider) = self.p.services.get(link.provider_service_id).await? else {
                continue;
            };
            if let Some(pp) = self.ensure_allocation(&provider).await? {
                links.insert(link.env_var.clone(), link.resolve(pp));
            }
        }
        Ok(ComputedEnv { lpm, links })
    }

    async fn build_launch(
        &self,
        project: &Project,
        s: &Service,
        port: Option<u16>,
    ) -> AppResult<(ServiceLaunch, EnvMap)> {
        let computed = self.computed_env(s, port).await?;
        let mut all = computed.lpm.clone();
        all.extend(computed.links.clone());
        let env = compose(&self.opts.base_env, &s.env, &all);
        let mut sync_vars = computed.links;
        if let (Some(p), Some(var)) = (port, s.port_strategy.env_var()) {
            sync_vars.insert(var.to_string(), p.to_string());
        }
        let launch = ServiceLaunch {
            service_id: s.id,
            project_id: s.project_id,
            run_id: RunId::new(),
            service_name: s.name.clone(),
            project_root: project.root_path.clone(),
            working_dir: s.working_dir.join_to(&project.root_path),
            command: s.launch_command(port.unwrap_or(0), self.p.runtime.bind_host()),
            install_command: s.install_command.clone(),
            env,
            port,
            ecosystem: s.framework.ecosystem(),
            docker_image: s.docker_image.clone(),
        };
        Ok((launch, sync_vars))
    }

    /// Starts one service. Returns once the process is spawned;
    /// readiness is reported via events.
    pub async fn start_service(self: &Arc<Self>, id: ServiceId) -> AppResult<ServiceView> {
        let s = self.load_service(id).await?;
        let project = self.load_project(s.project_id).await?;
        if project.missing || s.missing {
            return Err(AppError::invalid_state(
                "the project folder or service was not found on disk; rescan first",
            ));
        }
        let max = self.settings().max_running_services as usize;
        if self.sup.active_count() >= max {
            return Err(AppError::conflict(format!(
                "maximum of {max} running services reached"
            )));
        }
        let state = self.sup.info(id).state;
        self.sup
            .transition(id, project.id, StateEvent::StartRequested, None, |i| {
                i.adopted = false;
                i.restarts = 0;
                i.last_exit_code = None;
            })
            .map_err(|_| AppError::invalid_state(format!("service is {}", state_name(state))))?;
        if let Err(e) = self.launch(&project, &s).await {
            self.sup
                .reset(id, project.id, RuntimeState::Stopped, Some(e.message.clone()));
            return Err(e);
        }
        self.get_service(id).await
    }

    async fn launch(self: &Arc<Self>, project: &Project, s: &Service) -> AppResult<()> {
        let deps = self.actor_deps();
        let mut attempt = 0u32;
        loop {
            attempt += 1;
            let port = if s.port_strategy.uses_port() {
                Some(self.allocate_for(s, None).await?)
            } else {
                None
            };
            self.sup.update(s.id, project.id, |i| i.port = port);
            let (launch, sync_vars) = self.build_launch(project, s, port).await?;
            if s.env_file_sync.is_some() {
                if let Err(e) = self.sync_env_file_on_start(project, s, &sync_vars).await {
                    tracing::warn!(service = %s.id, error = %e, "env file sync failed");
                }
            }
            match launch_run(&deps, &launch).await {
                Ok((active, rec)) => {
                    self.spawn_actor(s, project.id, port, Some(launch), active, &rec, false);
                    return Ok(());
                }
                Err(RuntimeError::PortConflict(p))
                    if s.preferred_port.is_none() && attempt < self.opts.max_port_attempts =>
                {
                    tracing::info!(port = p, "port conflict at start, retrying with another port");
                    let ttl = time::Duration::seconds(self.opts.conflict_block_ttl.as_secs() as i64);
                    self.p
                        .registry
                        .block(&BlockedPort {
                            port: p,
                            reason: "bind_conflict".into(),
                            expires_at: Some(lpm_domain::now() + ttl),
                        })
                        .await?;
                }
                Err(e) => {
                    let rec = RunRecord {
                        id: launch.run_id,
                        service_id: s.id,
                        runtime: self.p.runtime.kind().into(),
                        port: port.unwrap_or(0),
                        pid: None,
                        process_start_time: None,
                        container_id: None,
                        command: launch.command.clone(),
                        log_path: None,
                        started_at: lpm_domain::now(),
                        ended_at: Some(lpm_domain::now()),
                        exit_code: None,
                        end_reason: Some(EndReason::StartFailed),
                    };
                    let _ = self.p.runs.create(&rec).await;
                    return Err(runtime_error(e));
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_actor(
        &self,
        s: &Service,
        project_id: ProjectId,
        port: Option<u16>,
        launch: Option<ServiceLaunch>,
        active: Active,
        rec: &RunRecord,
        adopted: bool,
    ) {
        let (tx, rx) = mpsc::channel(4);
        self.sup.attach(s.id, project_id, tx);
        self.sup.update(s.id, project_id, |i| {
            i.pid = rec.pid;
            i.container_id = rec.container_id.clone();
            i.run_id = Some(rec.id);
            i.started_at = Some(rec.started_at);
            i.port = port;
            i.adopted = adopted;
        });
        let spec = ActorSpec {
            service_id: s.id,
            project_id,
            health: s.health_check.clone(),
            restart: s.restart_policy.clone(),
            port,
            stop_grace: self.opts.stop_grace,
            launch,
        };
        tokio::spawn(run_actor(self.actor_deps(), self.sup.clone(), spec, active, rx));
    }

    /// Stops a service. With `wait`, returns after the port is free.
    pub async fn stop_service(&self, id: ServiceId, wait: bool, force: bool) -> AppResult<ServiceView> {
        let s = self.load_service(id).await?;
        let info = self.sup.info(id);
        match info.state {
            RuntimeState::Stopped => return Err(AppError::invalid_state("service is not running")),
            RuntimeState::Crashed => {
                if let Some(tx) = self.sup.command(id) {
                    let _ = tx.send(ActorCmd::Stop { reply: None, force }).await;
                } else {
                    let _ = self
                        .sup
                        .transition(id, s.project_id, StateEvent::StopRequested, None, |_| {});
                }
            }
            RuntimeState::Stopping => {}
            _ => match self.sup.command(id) {
                Some(tx) => {
                    let (rtx, rrx) = oneshot::channel();
                    if tx
                        .send(ActorCmd::Stop {
                            reply: Some(rtx),
                            force,
                        })
                        .await
                        .is_err()
                    {
                        self.sup.reset(
                            id,
                            s.project_id,
                            RuntimeState::Stopped,
                            Some("supervisor gone".into()),
                        );
                    } else if wait {
                        let _ =
                            tokio::time::timeout(self.opts.stop_grace + Duration::from_secs(30), rrx).await;
                    }
                }
                None => self.sup.reset(id, s.project_id, RuntimeState::Stopped, None),
            },
        }
        if wait {
            let mut rx = self.sup.subscribe(id, s.project_id);
            let _ = tokio::time::timeout(
                self.opts.stop_grace + Duration::from_secs(30),
                rx.wait_for(|i| matches!(i.state, RuntimeState::Stopped | RuntimeState::Crashed)),
            )
            .await;
        }
        self.get_service(id).await
    }

    /// Stop (if active) then start.
    pub async fn restart_service(self: &Arc<Self>, id: ServiceId) -> AppResult<ServiceView> {
        let state = self.sup.info(id).state;
        if state.is_active() || state == RuntimeState::Crashed {
            self.stop_service(id, true, false).await?;
        }
        self.start_service(id).await
    }

    fn runnable(p: &Project) -> Vec<Service> {
        p.services.iter().filter(|s| !s.missing).cloned().collect()
    }

    /// Starts a project in dependency order (background); returns the layers.
    pub async fn start_project(self: &Arc<Self>, id: ProjectId) -> AppResult<Vec<Vec<ServiceId>>> {
        let p = self.load_project(id).await?;
        let order = start_order(&Self::runnable(&p))?;
        let core = self.clone();
        let o = order.clone();
        tokio::spawn(async move {
            if let Err(message) = core.run_start_order(&o).await {
                core.publish(DomainEvent::ProjectOperationFailed {
                    project_id: id,
                    message,
                });
            }
        });
        Ok(order)
    }

    /// Stops a project in reverse dependency order (background).
    pub async fn stop_project(self: &Arc<Self>, id: ProjectId) -> AppResult<Vec<Vec<ServiceId>>> {
        let p = self.load_project(id).await?;
        let order = stop_order(&p.services)?;
        let core = self.clone();
        let o = order.clone();
        tokio::spawn(async move { core.run_stop_order(&o).await });
        Ok(order)
    }

    /// Stops then starts a project (background).
    pub async fn restart_project(self: &Arc<Self>, id: ProjectId) -> AppResult<Vec<Vec<ServiceId>>> {
        let p = self.load_project(id).await?;
        let order = start_order(&Self::runnable(&p))?;
        let stop = stop_order(&p.services)?;
        let core = self.clone();
        let o = order.clone();
        tokio::spawn(async move {
            core.run_stop_order(&stop).await;
            if let Err(message) = core.run_start_order(&o).await {
                core.publish(DomainEvent::ProjectOperationFailed {
                    project_id: id,
                    message,
                });
            }
        });
        Ok(order)
    }

    pub(crate) async fn run_stop_order(&self, order: &[Vec<ServiceId>]) {
        for layer in order {
            let futs = layer.iter().filter(|id| {
                let st = self.sup.info(**id).state;
                st.is_active() || st == RuntimeState::Crashed
            });
            join_all(futs.map(|id| self.stop_service(*id, true, false))).await;
        }
    }

    /// Starts layer by layer, waiting for each layer to be Running before the next.
    pub(crate) async fn run_start_order(self: &Arc<Self>, order: &[Vec<ServiceId>]) -> Result<(), String> {
        for (i, layer) in order.iter().enumerate() {
            let starts = layer.iter().map(|id| {
                let core = self.clone();
                let id = *id;
                async move {
                    if core.sup.info(id).state.can_start() {
                        core.start_service(id)
                            .await
                            .map(|_| ())
                            .map_err(|e| (id, e.message))
                    } else {
                        Ok(())
                    }
                }
            });
            for r in join_all(starts).await {
                if let Err((id, msg)) = r {
                    return Err(format!("{}: {msg}", self.service_name(id).await));
                }
            }
            if i + 1 == order.len() {
                break;
            }
            for id in layer {
                self.wait_ready(*id).await.map_err(|m| m.to_string())?;
            }
        }
        Ok(())
    }

    async fn service_name(&self, id: ServiceId) -> String {
        self.p
            .services
            .get(id)
            .await
            .ok()
            .flatten()
            .map_or_else(|| id.to_string(), |s| s.name)
    }

    async fn wait_ready(&self, id: ServiceId) -> Result<(), String> {
        let s = self.load_service(id).await.map_err(|e| e.message)?;
        let mut rx = self.sup.subscribe(id, s.project_id);
        let timeout = Duration::from_secs(s.health_check.startup_timeout_secs as u64 + 10);
        let finished = tokio::time::timeout(
            timeout,
            rx.wait_for(|i| !matches!(i.state, RuntimeState::Starting)),
        )
        .await
        .map(|r| r.is_ok())
        .unwrap_or(false);
        let state = self.sup.info(id).state;
        match (finished, state) {
            (true, RuntimeState::Running) => Ok(()),
            _ => Err(format!(
                "{} is {} — dependent services were not started",
                s.name,
                state_name(state)
            )),
        }
    }

    /// Re-attaches to runs left by a previous LPM instance.
    /// Returns `(adopted, closed)`.
    pub async fn reconcile_runs(self: &Arc<Self>) -> AppResult<(usize, usize)> {
        let (mut adopted, mut closed) = (0, 0);
        for run in self.p.runs.open_runs().await? {
            let service = self.p.services.get(run.service_id).await?;
            if let Some(s) = service {
                if let Some(handle) = self.p.runtime.adopt(&run).await {
                    let port = (run.port != 0).then_some(run.port);
                    self.sup.reset(
                        s.id,
                        s.project_id,
                        RuntimeState::Running,
                        Some("adopted after PortPilot restart".into()),
                    );
                    let active = Active {
                        handle,
                        output: None,
                        exit: None,
                    };
                    self.spawn_actor(&s, s.project_id, port, None, active, &run, true);
                    adopted += 1;
                    continue;
                }
            }
            self.p
                .runs
                .finish(run.id, lpm_domain::now(), None, EndReason::LpmRestart)
                .await?;
            closed += 1;
        }
        Ok((adopted, closed))
    }

    /// Starts every service flagged `auto_start` (dependency order per project).
    pub async fn start_autostart_services(self: &Arc<Self>) {
        let Ok(projects) = self.p.projects.list().await else {
            return;
        };
        for p in projects {
            let auto: Vec<Service> = p
                .services
                .iter()
                .filter(|s| s.auto_start && !s.missing)
                .cloned()
                .collect();
            if auto.is_empty() || p.missing {
                continue;
            }
            if let Ok(order) = start_order(&auto) {
                let core = self.clone();
                tokio::spawn(async move {
                    if let Err(message) = core.run_start_order(&order).await {
                        core.publish(DomainEvent::ProjectOperationFailed {
                            project_id: p.id,
                            message,
                        });
                    }
                });
            }
        }
    }

    /// Stops all services if `stop_on_exit` is set (graceful shutdown).
    pub async fn shutdown(&self) {
        if !self.settings().stop_on_exit {
            return;
        }
        let ids = self.sup.active_services();
        join_all(ids.into_iter().map(|id| self.stop_service(id, true, false))).await;
    }
}

fn state_name(s: RuntimeState) -> &'static str {
    match s {
        RuntimeState::Stopped => "stopped",
        RuntimeState::Starting => "starting",
        RuntimeState::Running => "running",
        RuntimeState::Unhealthy => "unhealthy",
        RuntimeState::Stopping => "stopping",
        RuntimeState::Crashed => "crashed",
    }
}
