//! One actor task per running service: forwards logs, runs readiness and
//! liveness probes, samples metrics, handles exits and the restart policy.

use std::sync::Arc;
use std::time::Duration;

use lpm_domain::event::{DomainEvent, LogStream};
use lpm_domain::ids::{ProjectId, RunId, ServiceId};
use lpm_domain::run::{EndReason, RunRecord};
use lpm_domain::service::{HealthCheck, HealthKind, RestartPolicy};
use lpm_domain::state::{RuntimeState, StateEvent};
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

use super::Supervisor;
use crate::ports::{
    EventPublisher, HealthChecker, HostListener, ListenerScanner, LogStore, OutputLine, PortProbe,
    PortRegistry, ProbeResult, ProcessExit, RunHandle, RunRepository, RuntimeError, ServiceLaunch,
    ServiceRuntime,
};

/// Consecutive liveness failures before a service becomes Unhealthy.
const FAIL_THRESHOLD: u32 = 3;
/// Readiness poll interval while Starting.
const READY_POLL: Duration = Duration::from_millis(500);
/// When a still-starting service is first checked for listening on the wrong port.
const WRONG_PORT_CHECK: Duration = Duration::from_secs(5);

/// Commands sent to an actor.
pub(crate) enum ActorCmd {
    /// Stop the service; reply once fully stopped. `force` skips the grace period.
    Stop {
        reply: Option<oneshot::Sender<()>>,
        force: bool,
    },
}

/// Ports the actor needs.
#[derive(Clone)]
pub(crate) struct ActorDeps {
    pub runtime: Arc<dyn ServiceRuntime>,
    pub logs: Arc<dyn LogStore>,
    pub health: Arc<dyn HealthChecker>,
    pub events: Arc<dyn EventPublisher>,
    pub runs: Arc<dyn RunRepository>,
    pub probe: Arc<dyn PortProbe>,
    pub registry: Arc<dyn PortRegistry>,
    pub listeners: Arc<dyn ListenerScanner>,
}

/// Static description of what the actor supervises.
#[derive(Clone)]
pub(crate) struct ActorSpec {
    pub service_id: ServiceId,
    pub project_id: ProjectId,
    pub health: HealthCheck,
    pub restart: RestartPolicy,
    pub port: Option<u16>,
    pub stop_grace: Duration,
    /// Launch description for restarts (None for adopted runs).
    pub launch: Option<ServiceLaunch>,
}

/// A live process.
pub(crate) struct Active {
    pub handle: RunHandle,
    pub output: Option<mpsc::Receiver<OutputLine>>,
    pub exit: Option<oneshot::Receiver<ProcessExit>>,
}

enum Outcome {
    Stopped(Option<oneshot::Sender<()>>),
    Exited(Option<i32>),
}

fn log(deps: &ActorDeps, sid: ServiceId, stream: LogStream, text: String) {
    let line = deps.logs.push(sid, stream, text);
    deps.events.publish(DomainEvent::Log {
        service_id: sid,
        line,
    });
}

/// Starts one run: opens its log file, spawns, records the run.
pub(crate) async fn launch_run(
    deps: &ActorDeps,
    launch: &ServiceLaunch,
) -> Result<(Active, RunRecord), RuntimeError> {
    let log_path = deps.logs.begin_run(launch.service_id, launch.run_id);
    log(
        deps,
        launch.service_id,
        LogStream::System,
        format!(
            "starting: {} (port {})",
            launch.command.display(),
            launch.port.map_or("-".into(), |p| p.to_string())
        ),
    );
    let started = match deps.runtime.start(launch.clone()).await {
        Ok(s) => s,
        Err(e) => {
            log(
                deps,
                launch.service_id,
                LogStream::System,
                format!("start failed: {e}"),
            );
            deps.logs.end_run(launch.service_id);
            return Err(e);
        }
    };
    let record = RunRecord {
        id: launch.run_id,
        service_id: launch.service_id,
        runtime: deps.runtime.kind().to_string(),
        port: launch.port.unwrap_or(0),
        pid: started.handle.pid,
        process_start_time: started.handle.process_start_time,
        container_id: started.handle.container_id.clone(),
        command: started.resolved_command.clone(),
        log_path,
        started_at: lpm_domain::now(),
        ended_at: None,
        exit_code: None,
        end_reason: None,
    };
    if let Err(e) = deps.runs.create(&record).await {
        tracing::warn!(error = %e, "failed to record run");
    }
    let _ = deps.registry.touch(launch.service_id).await;
    Ok((
        Active {
            handle: started.handle,
            output: Some(started.output),
            exit: Some(started.exit),
        },
        record,
    ))
}

/// Actor main loop. Runs until the service is stopped or stays crashed.
pub(crate) async fn run_actor(
    deps: ActorDeps,
    sup: Arc<Supervisor>,
    spec: ActorSpec,
    mut active: Active,
    mut cmd_rx: mpsc::Receiver<ActorCmd>,
) {
    let sid = spec.service_id;
    let pid = spec.project_id;
    let mut restarts = 0u32;
    loop {
        match supervise(&deps, &sup, &spec, &mut active, &mut cmd_rx).await {
            Outcome::Stopped(reply) => {
                if let Some(r) = reply {
                    let _ = r.send(());
                }
                break;
            }
            Outcome::Exited(code) => {
                drain(&deps, sid, &mut active.output).await;
                log(
                    &deps,
                    sid,
                    LogStream::System,
                    format!("process exited unexpectedly (code {})", fmt_code(code)),
                );
                finish(&deps, active.handle.run_id, code, EndReason::Crashed).await;
                deps.logs.end_run(sid);
                let _ = sup.transition(
                    sid,
                    pid,
                    StateEvent::ExitedUnexpectedly,
                    Some(format!("exited with code {}", fmt_code(code))),
                    |i| {
                        i.last_exit_code = code;
                        i.pid = None;
                        i.container_id = None;
                    },
                );
                let (max, backoff) = match spec.restart {
                    RestartPolicy::OnFailure {
                        max_retries,
                        backoff_ms,
                    } => (max_retries, backoff_ms),
                    RestartPolicy::Never => (0, 0),
                };
                let Some(base_launch) = spec.launch.clone() else {
                    break;
                };
                if code == Some(0) || restarts >= max {
                    break;
                }
                let delay = Duration::from_millis(backoff.saturating_mul(1u64 << restarts.min(16)));
                restarts += 1;
                log(
                    &deps,
                    sid,
                    LogStream::System,
                    format!(
                        "restarting in {} ms (attempt {restarts}/{max})",
                        delay.as_millis()
                    ),
                );
                tokio::select! {
                    _ = tokio::time::sleep(delay) => {}
                    cmd = cmd_rx.recv() => {
                        let _ = sup.transition(sid, pid, StateEvent::StopRequested, None, |_| {});
                        if let Some(ActorCmd::Stop { reply: Some(r), .. }) = cmd { let _ = r.send(()); }
                        break;
                    }
                }
                let mut launch = base_launch;
                launch.run_id = RunId::new();
                if sup
                    .transition(
                        sid,
                        pid,
                        StateEvent::StartRequested,
                        Some(format!("restart {restarts}/{max}")),
                        |i| i.restarts = restarts,
                    )
                    .is_err()
                {
                    break;
                }
                match launch_run(&deps, &launch).await {
                    Ok((a, rec)) => {
                        sup.update(sid, pid, |i| {
                            i.pid = rec.pid;
                            i.container_id = rec.container_id.clone();
                            i.run_id = Some(rec.id);
                            i.started_at = Some(rec.started_at);
                        });
                        active = a;
                    }
                    Err(e) => {
                        let _ = sup.transition(
                            sid,
                            pid,
                            StateEvent::ExitedUnexpectedly,
                            Some(format!("restart failed: {e}")),
                            |_| {},
                        );
                        break;
                    }
                }
            }
        }
    }
    sup.detach(sid);
}

fn fmt_code(code: Option<i32>) -> String {
    code.map_or_else(|| "unknown".to_string(), |c| c.to_string())
}

async fn finish(deps: &ActorDeps, run_id: RunId, code: Option<i32>, reason: EndReason) {
    if let Err(e) = deps.runs.finish(run_id, lpm_domain::now(), code, reason).await {
        tracing::warn!(error = %e, "failed to finish run");
    }
}

async fn next_line(rx: &mut Option<mpsc::Receiver<OutputLine>>) -> Option<OutputLine> {
    match rx {
        Some(r) => r.recv().await,
        None => std::future::pending().await,
    }
}

async fn wait_exit(rx: &mut Option<oneshot::Receiver<ProcessExit>>) -> Option<i32> {
    match rx.as_mut() {
        Some(r) => r.await.ok().and_then(|e| e.code),
        None => std::future::pending().await,
    }
}

/// Folder paths compared loosely: trailing separators ignored, and case
/// ignored on Windows (the OS reports `C:\x\` where LPM stored `c:\x`).
fn same_dir(a: &std::path::Path, b: &std::path::Path) -> bool {
    let norm = |p: &std::path::Path| {
        let s = p.to_string_lossy();
        let s = s.trim_end_matches(['/', '\\']);
        if cfg!(windows) {
            s.to_lowercase()
        } else {
            s.to_string()
        }
    };
    norm(a) == norm(b)
}

/// Ports this run listens on other than `assigned`: sockets owned by the run's
/// pid, or by a process started in the service's working folder (child
/// processes such as `npm` → `node` have their own pid).
pub(crate) fn off_target_ports(
    listeners: &[HostListener],
    pid: Option<u32>,
    working_dir: Option<&std::path::Path>,
    assigned: u16,
) -> Vec<u16> {
    let mut ports: Vec<u16> = listeners
        .iter()
        .filter(|l| l.port != assigned)
        .filter(|l| {
            (pid.is_some() && l.pid == pid)
                || matches!((working_dir, l.cwd.as_deref()), (Some(w), Some(c)) if same_dir(w, c))
        })
        .map(|l| l.port)
        .collect();
    ports.sort_unstable();
    ports.dedup();
    ports
}

/// "It listens on 3150, not on 3103" hint, when the run ignored LPM's port.
async fn wrong_port_hint(
    deps: &ActorDeps,
    spec: &ActorSpec,
    handle: &RunHandle,
    assigned: u16,
) -> Option<String> {
    let listeners = deps.listeners.scan().await.ok()?;
    let wd = spec.launch.as_ref().map(|l| l.working_dir.as_path());
    let ports = off_target_ports(&listeners, handle.pid, wd, assigned);
    if ports.is_empty() {
        return None;
    }
    let list = ports.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
    Some(format!(
        "it listens on {list}, not on {assigned} (the port PortPilot gave it). Put {{port}} in the command, or make the app read PORT"
    ))
}

/// Forwards remaining buffered output after an exit (bounded wait).
async fn drain(deps: &ActorDeps, sid: ServiceId, rx: &mut Option<mpsc::Receiver<OutputLine>>) {
    let Some(r) = rx.as_mut() else { return };
    let deadline = Instant::now() + Duration::from_millis(1500);
    while let Ok(Some(line)) = tokio::time::timeout_at(deadline, r.recv()).await {
        log(deps, sid, line.stream, line.text);
    }
    *rx = None;
}

async fn supervise(
    deps: &ActorDeps,
    sup: &Supervisor,
    spec: &ActorSpec,
    active: &mut Active,
    cmd_rx: &mut mpsc::Receiver<ActorCmd>,
) -> Outcome {
    let sid = spec.service_id;
    let pid = spec.project_id;
    let hc = &spec.health;
    let probe_host = deps.runtime.probe_host(&active.handle);
    let probe_enabled = hc.kind != HealthKind::None && spec.port.is_some();
    let started = Instant::now();
    let startup = Duration::from_secs(hc.startup_timeout_secs as u64);
    if !probe_enabled && sup.info(sid).state == RuntimeState::Starting {
        let _ = sup.transition(sid, pid, StateEvent::ProbeOk, None, |_| {});
    }
    let mut fails = 0u32;
    let mut hinted = false;
    let mut wrong_port: Option<String> = None;
    let mut last_ok: Option<bool> = None;
    let mut next_probe = Instant::now() + Duration::from_millis(300);
    let mut metrics = tokio::time::interval(Duration::from_secs(2));
    metrics.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            line = next_line(&mut active.output) => match line {
                Some(l) => log(deps, sid, l.stream, l.text),
                None => active.output = None,
            },
            code = wait_exit(&mut active.exit) => {
                active.exit = None;
                return Outcome::Exited(code);
            }
            _ = tokio::time::sleep_until(next_probe) => {
                if active.exit.is_none() && !deps.runtime.is_alive(&active.handle).await {
                    return Outcome::Exited(None);
                }
                let state = sup.info(sid).state;
                if probe_enabled {
                    let port = spec.port.unwrap_or_default();
                    let r = deps.health.check(&probe_host, port, hc).await;
                    if last_ok != Some(r.ok) {
                        last_ok = Some(r.ok);
                        deps.events.publish(DomainEvent::Health {
                            service_id: sid, ok: r.ok, latency_ms: r.latency_ms, error: r.error.clone(),
                        });
                    }
                    match state {
                        RuntimeState::Starting => {
                            if r.ok {
                                let secs = started.elapsed().as_secs_f32();
                                let _ = sup.transition(sid, pid, StateEvent::ProbeOk, Some(format!("ready after {secs:.1}s")), |_| {});
                                log(deps, sid, LogStream::System, format!("ready on port {port} after {secs:.1}s"));
                            } else if !hinted && started.elapsed() >= WRONG_PORT_CHECK.min(startup) {
                                // Early, once: say so right away when the app took another port.
                                hinted = true;
                                wrong_port = wrong_port_hint(deps, spec, &active.handle, port).await;
                                if let Some(h) = &wrong_port {
                                    log(deps, sid, LogStream::System, format!("still waiting for port {port}: {h}"));
                                }
                            } else if started.elapsed() >= startup {
                                let mut msg = format!("not ready after {}s", startup.as_secs());
                                if let Some(h) = wrong_port_hint(deps, spec, &active.handle, port).await.or(wrong_port.take()) {
                                    msg = format!("{msg}: {h}");
                                }
                                log(deps, sid, LogStream::System, msg.clone());
                                let _ = sup.transition(sid, pid, StateEvent::StartupTimedOut, Some(msg), |_| {});
                            }
                        }
                        RuntimeState::Running => {
                            if r.ok { fails = 0; } else {
                                fails += 1;
                                if fails >= FAIL_THRESHOLD {
                                    let _ = sup.transition(sid, pid, StateEvent::ProbeFailed, r.error.clone(), |_| {});
                                }
                            }
                        }
                        RuntimeState::Unhealthy if r.ok => {
                            fails = 0;
                            let _ = sup.transition(sid, pid, StateEvent::ProbeOk, None, |_| {});
                        }
                        _ => {}
                    }
                }
                let st = sup.info(sid).state;
                next_probe = Instant::now() + if st == RuntimeState::Starting {
                    READY_POLL
                } else {
                    Duration::from_secs(hc.interval_secs.max(1) as u64)
                };
            }
            _ = metrics.tick() => {
                if let Some(u) = deps.runtime.usage(&active.handle).await {
                    deps.events.publish(DomainEvent::Metrics {
                        service_id: sid, cpu_percent: u.cpu_percent, memory_bytes: u.memory_bytes,
                    });
                }
            }
            cmd = cmd_rx.recv() => {
                let (reply, force) = match cmd { Some(ActorCmd::Stop { reply, force }) => (reply, force), None => (None, false) };
                let grace = if force { Duration::ZERO } else { spec.stop_grace };
                stop_active(deps, sup, spec, active, grace).await;
                return Outcome::Stopped(reply);
            }
        }
    }
}

/// Graceful stop → force kill → wait for exit → wait for port free → Stopped.
async fn stop_active(
    deps: &ActorDeps,
    sup: &Supervisor,
    spec: &ActorSpec,
    active: &mut Active,
    grace: Duration,
) {
    let sid = spec.service_id;
    let pid = spec.project_id;
    let _ = sup.transition(sid, pid, StateEvent::StopRequested, None, |_| {});
    log(deps, sid, LogStream::System, "stopping".into());
    if let Err(e) = deps.runtime.stop(&active.handle, grace).await {
        log(deps, sid, LogStream::System, format!("stop error: {e}"));
    }
    let mut code = None;
    if let Some(exit) = active.exit.take() {
        if let Ok(Ok(e)) = tokio::time::timeout(grace + Duration::from_secs(5), exit).await {
            code = e.code;
        }
    }
    drain(deps, sid, &mut active.output).await;
    if let Some(port) = spec.port {
        for _ in 0..25 {
            if deps.probe.probe(port).await == ProbeResult::Free {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
    finish(deps, active.handle.run_id, code, EndReason::Stopped).await;
    log(deps, sid, LogStream::System, "stopped".into());
    deps.logs.end_run(sid);
    let _ = sup.transition(sid, pid, StateEvent::StopCompleted, None, |i| {
        i.pid = None;
        i.container_id = None;
        i.last_exit_code = code;
        i.adopted = false;
    });
}
