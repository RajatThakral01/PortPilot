//! Native runtime: services run as host child processes.

mod platform;
pub mod resolve;

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use lpm_application::ports::{
    OutputLine, ProcessExit, ResourceUsage, RunHandle, RuntimeError, ServiceLaunch, ServiceRuntime,
    StartedProcess,
};
use lpm_domain::command::CommandSpec;
use lpm_domain::event::LogStream;
use lpm_domain::ids::RunId;
use lpm_domain::run::RunRecord;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};

use super::strip_ansi;
use platform::Group;

struct Live {
    group: Arc<Group>,
}

/// Runs services as host processes in their own process group / job object.
pub struct NativeRuntime {
    live: Arc<Mutex<HashMap<RunId, Live>>>,
    adopted: Mutex<HashMap<RunId, u32>>,
    sys: Mutex<(System, Option<Instant>)>,
}

impl Default for NativeRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeRuntime {
    /// Creates the runtime.
    pub fn new() -> Self {
        Self {
            live: Arc::default(),
            adopted: Mutex::default(),
            sys: Mutex::new((System::new(), None)),
        }
    }

    fn refresh(&self) -> std::sync::MutexGuard<'_, (System, Option<Instant>)> {
        let mut g = self.sys.lock().unwrap_or_else(|p| p.into_inner());
        let stale = g.1.is_none_or(|t| t.elapsed() > Duration::from_millis(900));
        if stale {
            g.0.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing().with_cpu().with_memory(),
            );
            g.1 = Some(Instant::now());
        }
        g
    }

    /// Process start time (unix secs) of `pid`, if it exists.
    fn start_time_of(&self, pid: u32) -> Option<u64> {
        let mut g = self.sys.lock().unwrap_or_else(|p| p.into_inner());
        g.0.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[Pid::from_u32(pid)]),
            true,
            ProcessRefreshKind::nothing(),
        );
        g.0.process(Pid::from_u32(pid)).map(|p| p.start_time())
    }

    fn pid_of(&self, h: &RunHandle) -> Option<u32> {
        h.pid
    }
}

fn spawn_reader<R: AsyncRead + Unpin + Send + 'static>(
    reader: R,
    stream: LogStream,
    tx: mpsc::Sender<OutputLine>,
) {
    tokio::spawn(async move {
        let mut r = BufReader::new(reader);
        let mut buf = Vec::with_capacity(256);
        loop {
            buf.clear();
            match r.read_until(b'\n', &mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let text = String::from_utf8_lossy(&buf);
                    let text = strip_ansi(text.trim_end_matches(['\n', '\r']));
                    if tx.send(OutputLine { stream, text }).await.is_err() {
                        break;
                    }
                }
            }
        }
    });
}

#[async_trait]
impl ServiceRuntime for NativeRuntime {
    fn kind(&self) -> &'static str {
        "native"
    }

    fn bind_host(&self) -> &'static str {
        "127.0.0.1"
    }

    fn probe_host(&self, _handle: &RunHandle) -> String {
        "127.0.0.1".into()
    }

    async fn start(&self, launch: ServiceLaunch) -> Result<StartedProcess, RuntimeError> {
        if !launch.working_dir.is_dir() {
            return Err(RuntimeError::WorkingDirMissing(
                launch.working_dir.display().to_string(),
            ));
        }
        let program = resolve::resolve_program(
            &launch.command.program,
            &launch.working_dir,
            launch
                .env
                .get("PATH")
                .or_else(|| launch.env.get("Path"))
                .map(String::as_str),
        )?;
        let mut cmd = Command::new(&program);
        cmd.args(&launch.command.args)
            .current_dir(&launch.working_dir)
            .env_clear()
            .envs(&launch.env)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(false);
        platform::prepare(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => RuntimeError::ProgramNotFound(program.display().to_string()),
            _ => RuntimeError::Failed(format!("failed to spawn {}: {e}", program.display())),
        })?;
        let pid = child
            .id()
            .ok_or_else(|| RuntimeError::Failed("process exited immediately".into()))?;
        let group = Arc::new(
            platform::attach(&child, pid).map_err(|e| RuntimeError::Failed(format!("process group: {e}")))?,
        );
        self.live
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(launch.run_id, Live { group: group.clone() });

        let (out_tx, out_rx) = mpsc::channel(1024);
        if let Some(o) = child.stdout.take() {
            spawn_reader(o, LogStream::Stdout, out_tx.clone());
        }
        if let Some(e) = child.stderr.take() {
            spawn_reader(e, LogStream::Stderr, out_tx);
        }
        let (exit_tx, exit_rx) = oneshot::channel();
        let live = self.live.clone();
        let run_id = launch.run_id;
        tokio::spawn(async move {
            let status = child.wait().await;
            // Dropping the group closes the job object (Windows) → any leftover
            // grandchildren are killed (KILL_ON_JOB_CLOSE).
            live.lock().unwrap_or_else(|p| p.into_inner()).remove(&run_id);
            let code = status.ok().and_then(|s| s.code());
            let _ = exit_tx.send(ProcessExit { code });
        });
        let process_start_time = self.start_time_of(pid);
        Ok(StartedProcess {
            handle: RunHandle {
                run_id: launch.run_id,
                service_id: launch.service_id,
                pid: Some(pid),
                process_start_time,
                container_id: None,
            },
            resolved_command: CommandSpec {
                program: program.display().to_string(),
                args: launch.command.args.clone(),
            },
            output: out_rx,
            exit: exit_rx,
        })
    }

    async fn stop(&self, handle: &RunHandle, grace: Duration) -> Result<(), RuntimeError> {
        let group = self
            .live
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&handle.run_id)
            .map(|l| l.group.clone());
        let adopted_pid = self
            .adopted
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&handle.run_id)
            .copied();
        let group = match (group, adopted_pid) {
            (Some(g), _) => g,
            (None, Some(pid)) => Arc::new(platform::group_for_pid(pid)),
            (None, None) => return Ok(()), // already exited
        };
        if !grace.is_zero() {
            platform::graceful(&group);
            let deadline = Instant::now() + grace;
            while Instant::now() < deadline {
                if !self.is_alive(handle).await {
                    return Ok(());
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
        platform::force_kill(&group);
        self.adopted
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&handle.run_id);
        Ok(())
    }

    async fn is_alive(&self, handle: &RunHandle) -> bool {
        if self
            .live
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains_key(&handle.run_id)
        {
            return true;
        }
        let adopted = self
            .adopted
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&handle.run_id)
            .copied();
        match adopted {
            Some(pid) => {
                let alive =
                    self.start_time_of(pid).is_some() && self.start_time_of(pid) == handle.process_start_time;
                if !alive {
                    self.adopted
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .remove(&handle.run_id);
                }
                alive
            }
            None => false,
        }
    }

    async fn adopt(&self, run: &RunRecord) -> Option<RunHandle> {
        if run.runtime != "native" {
            return None;
        }
        let pid = run.pid?;
        let start = run.process_start_time?;
        if self.start_time_of(pid)? != start {
            return None;
        }
        self.adopted
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(run.id, pid);
        Some(RunHandle {
            run_id: run.id,
            service_id: run.service_id,
            pid: Some(pid),
            process_start_time: Some(start),
            container_id: None,
        })
    }

    async fn usage(&self, handle: &RunHandle) -> Option<ResourceUsage> {
        let root = Pid::from_u32(self.pid_of(handle)?);
        let g = self.refresh();
        let procs = g.0.processes();
        procs.get(&root)?;
        let (mut cpu, mut mem) = (0f32, 0u64);
        for (pid, p) in procs {
            let mut cur = Some(*pid);
            let mut hops = 0;
            while let Some(c) = cur {
                if c == root {
                    cpu += p.cpu_usage();
                    mem += p.memory();
                    break;
                }
                hops += 1;
                if hops > 64 {
                    break;
                }
                cur = procs.get(&c).and_then(|x| x.parent());
            }
        }
        Some(ResourceUsage {
            cpu_percent: cpu,
            memory_bytes: mem,
        })
    }
}
