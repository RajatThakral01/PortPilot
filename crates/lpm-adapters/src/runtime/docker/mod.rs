//! Docker runtime: each service runs in its own container.
//!
//! * project bind-mounted at `/app`, working dir `/app/<working_dir>`;
//! * port published as `127.0.0.1:<port>:<port>` so browser URLs are identical
//!   to native mode;
//! * a named volume `lpm-deps-<service_id>` keeps dependencies (node_modules,
//!   pip user base, cargo target …) across runs; the install command runs in
//!   a one-off container when the lockfile hash changes (argv only);
//! * containers are labelled `lpm.managed=true` and joined to the LPM network
//!   so health checks reach them by name.

pub mod images;
pub mod path_mapper;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use bollard::container::{
    Config, CreateContainerOptions, ListContainersOptions, LogOutput, LogsOptions, RemoveContainerOptions,
    StartContainerOptions, StatsOptions, StopContainerOptions, WaitContainerOptions,
};
use bollard::errors::Error as DockerError;
use bollard::image::CreateImageOptions;
use bollard::models::{HostConfig, Mount, MountTypeEnum, PortBinding};
use bollard::network::CreateNetworkOptions;
use bollard::Docker;
use futures::StreamExt;
use lpm_application::ports::{
    OutputLine, ProcessExit, ResourceUsage, RunHandle, RuntimeError, ServiceLaunch, ServiceRuntime,
    StartedProcess,
};
use lpm_domain::command::CommandSpec;
use lpm_domain::event::LogStream;
use lpm_domain::ids::RunId;
use lpm_domain::run::RunRecord;
use lpm_domain::service::Ecosystem;
use tokio::sync::{mpsc, oneshot};

use self::images::{container_command, deps_layout, select_image, LOCKFILES};
use self::path_mapper::PathMapper;
use super::strip_ansi;

/// Docker runtime configuration (from server config).
#[derive(Debug, Clone)]
pub struct DockerConfig {
    /// Engine endpoint (`unix://…`, `npipe://…`, `tcp://…`); None = platform default.
    pub docker_host: Option<String>,
    /// Network services join.
    pub network: String,
    /// Host path of the mounted workspace.
    pub host_workspace: String,
    /// Mount point of the workspace inside the LPM container.
    pub container_workspace: PathBuf,
    /// Image overrides per ecosystem key.
    pub images: BTreeMap<String, String>,
}

/// Runs services as containers via the Docker Engine API.
pub struct DockerRuntime {
    docker: Docker,
    cfg: DockerConfig,
    mapper: PathMapper,
    /// Runs being prepared (pull/install) or running: run id → container name.
    live: Arc<Mutex<HashMap<RunId, String>>>,
    /// Runs stopped while still preparing.
    cancelled: Arc<Mutex<HashSet<RunId>>>,
    /// Lockfile hash last installed per deps volume.
    installed: Arc<Mutex<HashMap<String, String>>>,
}

const MANAGED: &str = "lpm.managed";

fn conflict_port(msg: &str, port: Option<u16>) -> Option<u16> {
    let m = msg.to_lowercase();
    let conflict = m.contains("port is already allocated")
        || m.contains("address already in use")
        || m.contains("bind: an attempt was made")
        || m.contains("ports are not available");
    if conflict {
        port
    } else {
        None
    }
}

fn container_name(launch: &ServiceLaunch) -> String {
    let short: String = launch
        .run_id
        .to_string()
        .chars()
        .rev()
        .take(8)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    format!("lpm-{}-{}", launch.service_name, short)
}

fn split_lines(
    buf: &mut String,
    chunk: &str,
    stream: LogStream,
    out: &mpsc::Sender<OutputLine>,
) -> Vec<OutputLine> {
    buf.push_str(chunk);
    let mut lines = Vec::new();
    while let Some(i) = buf.find('\n') {
        let line: String = buf.drain(..=i).collect();
        lines.push(OutputLine {
            stream,
            text: strip_ansi(line.trim_end_matches(['\n', '\r'])),
        });
    }
    let _ = out;
    lines
}

impl DockerRuntime {
    /// Connects to the engine (does not require it to be reachable yet).
    pub fn connect(cfg: DockerConfig) -> Result<Self, DockerError> {
        let docker = match cfg.docker_host.as_deref() {
            Some(h) if h.starts_with("tcp://") || h.starts_with("http://") => {
                Docker::connect_with_http(h, 120, bollard::API_DEFAULT_VERSION)?
            }
            Some(h) => Docker::connect_with_socket(h, 120, bollard::API_DEFAULT_VERSION)?,
            None => Docker::connect_with_local_defaults()?,
        };
        let mapper = PathMapper::new(&cfg.host_workspace, &cfg.container_workspace);
        Ok(Self {
            docker,
            cfg,
            mapper,
            live: Arc::default(),
            cancelled: Arc::default(),
            installed: Arc::default(),
        })
    }

    /// Shared client (for the port probe).
    pub fn client(&self) -> Docker {
        self.docker.clone()
    }

    async fn ensure_network(&self) -> Result<(), RuntimeError> {
        if self
            .docker
            .inspect_network::<String>(&self.cfg.network, None)
            .await
            .is_ok()
        {
            return Ok(());
        }
        let opts = CreateNetworkOptions {
            name: self.cfg.network.clone(),
            driver: "bridge".into(),
            labels: HashMap::from([(MANAGED.to_string(), "true".to_string())]),
            ..Default::default()
        };
        match self.docker.create_network(opts).await {
            Ok(_) => Ok(()),
            Err(e) if e.to_string().contains("already exists") => Ok(()),
            Err(e) => Err(RuntimeError::Failed(format!("docker network: {e}"))),
        }
    }

    fn lock_hash(workdir: &Path) -> String {
        let mut data = Vec::new();
        for f in LOCKFILES {
            if let Ok(b) = std::fs::read(workdir.join(f)) {
                data.extend_from_slice(f.as_bytes());
                data.extend_from_slice(&b);
            }
        }
        crate::config::sha256_hex(&data)
    }

    async fn image_present(&self, image: &str) -> bool {
        self.docker.inspect_image(image).await.is_ok()
    }

    async fn pull(docker: &Docker, image: &str, out: &mpsc::Sender<OutputLine>) -> Result<(), RuntimeError> {
        let _ = out
            .send(OutputLine {
                stream: LogStream::System,
                text: format!("pulling image {image}…"),
            })
            .await;
        let opts = CreateImageOptions {
            from_image: image.to_string(),
            ..Default::default()
        };
        let mut stream = docker.create_image(Some(opts), None, None);
        let mut last = String::new();
        while let Some(item) = stream.next().await {
            match item {
                Ok(info) => {
                    if let Some(status) = info.status {
                        if status != last
                            && !status.starts_with("Downloading")
                            && !status.starts_with("Extracting")
                        {
                            let _ = out
                                .send(OutputLine {
                                    stream: LogStream::System,
                                    text: status.clone(),
                                })
                                .await;
                            last = status;
                        }
                    }
                }
                Err(e) => return Err(RuntimeError::Failed(format!("pull {image}: {e}"))),
            }
        }
        Ok(())
    }

    /// Builds the container config for a launch.
    fn container_config(
        &self,
        launch: &ServiceLaunch,
        image: &str,
        cmd: Vec<String>,
        deps_volume: &str,
        publish: bool,
    ) -> Result<Config<String>, RuntimeError> {
        let host_root = self.mapper.to_host(&launch.project_root).ok_or_else(|| {
            RuntimeError::Failed(format!(
                "{} is outside the mounted workspace",
                launch.project_root.display()
            ))
        })?;
        let rel = launch
            .working_dir
            .strip_prefix(&launch.project_root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let workdir = if rel.is_empty() {
            "/app".to_string()
        } else {
            format!("/app/{rel}")
        };
        let (deps_target, deps_env) = deps_layout(launch.ecosystem, &workdir);
        let mut env: Vec<String> = launch.env.iter().map(|(k, v)| format!("{k}={v}")).collect();
        env.extend(deps_env.into_iter().map(|(k, v)| format!("{k}={v}")));
        let mounts = vec![
            Mount {
                target: Some("/app".into()),
                source: Some(host_root),
                typ: Some(MountTypeEnum::BIND),
                ..Default::default()
            },
            Mount {
                target: Some(deps_target),
                source: Some(deps_volume.to_string()),
                typ: Some(MountTypeEnum::VOLUME),
                ..Default::default()
            },
        ];
        let mut exposed = HashMap::new();
        let mut bindings = HashMap::new();
        if let (true, Some(p)) = (publish, launch.port) {
            exposed.insert(format!("{p}/tcp"), HashMap::new());
            bindings.insert(
                format!("{p}/tcp"),
                Some(vec![PortBinding {
                    host_ip: Some("127.0.0.1".into()),
                    host_port: Some(p.to_string()),
                }]),
            );
        }
        let labels = HashMap::from([
            (MANAGED.to_string(), "true".to_string()),
            ("lpm.service_id".to_string(), launch.service_id.to_string()),
            ("lpm.project_id".to_string(), launch.project_id.to_string()),
            ("lpm.run_id".to_string(), launch.run_id.to_string()),
        ]);
        Ok(Config {
            image: Some(image.to_string()),
            cmd: Some(cmd),
            working_dir: Some(workdir),
            env: Some(env),
            labels: Some(labels),
            exposed_ports: Some(exposed),
            tty: Some(false),
            host_config: Some(HostConfig {
                mounts: Some(mounts),
                port_bindings: Some(bindings),
                network_mode: Some(self.cfg.network.clone()),
                extra_hosts: Some(vec!["host.docker.internal:host-gateway".into()]),
                init: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        })
    }

    async fn create_and_start(
        &self,
        name: &str,
        config: Config<String>,
        port: Option<u16>,
    ) -> Result<(), RuntimeError> {
        let opts = CreateContainerOptions {
            name: name.to_string(),
            platform: None,
        };
        self.docker
            .create_container(Some(opts), config)
            .await
            .map_err(|e| RuntimeError::Failed(format!("create container: {e}")))?;
        if let Err(e) = self
            .docker
            .start_container(name, None::<StartContainerOptions<String>>)
            .await
        {
            let msg = e.to_string();
            let _ = self
                .docker
                .remove_container(
                    name,
                    Some(RemoveContainerOptions {
                        force: true,
                        ..Default::default()
                    }),
                )
                .await;
            return Err(match conflict_port(&msg, port) {
                Some(p) => RuntimeError::PortConflict(p),
                None => RuntimeError::Failed(format!("start container: {msg}")),
            });
        }
        Ok(())
    }

    /// Streams logs and waits for exit; removes the container afterwards.
    fn attach(
        docker: Docker,
        name: String,
        run_id: RunId,
        live: Arc<Mutex<HashMap<RunId, String>>>,
        out: mpsc::Sender<OutputLine>,
        exit: oneshot::Sender<ProcessExit>,
    ) {
        let d2 = docker.clone();
        let n2 = name.clone();
        let out2 = out.clone();
        tokio::spawn(async move {
            let opts = LogsOptions::<String> {
                follow: true,
                stdout: true,
                stderr: true,
                ..Default::default()
            };
            let mut logs = d2.logs(&n2, Some(opts));
            let (mut ob, mut eb) = (String::new(), String::new());
            while let Some(item) = logs.next().await {
                let lines = match item {
                    Ok(LogOutput::StdOut { message }) | Ok(LogOutput::Console { message }) => split_lines(
                        &mut ob,
                        &String::from_utf8_lossy(&message),
                        LogStream::Stdout,
                        &out2,
                    ),
                    Ok(LogOutput::StdErr { message }) => split_lines(
                        &mut eb,
                        &String::from_utf8_lossy(&message),
                        LogStream::Stderr,
                        &out2,
                    ),
                    Ok(_) => vec![],
                    Err(_) => break,
                };
                for l in lines {
                    if out2.send(l).await.is_err() {
                        return;
                    }
                }
            }
        });
        tokio::spawn(async move {
            let mut wait = docker.wait_container(&name, None::<WaitContainerOptions<String>>);
            let code = match wait.next().await {
                Some(Ok(r)) => Some(r.status_code as i32),
                Some(Err(DockerError::DockerContainerWaitError { code, .. })) => Some(code as i32),
                _ => None,
            };
            // give the log stream a moment to flush
            tokio::time::sleep(Duration::from_millis(300)).await;
            let _ = docker
                .remove_container(
                    &name,
                    Some(RemoveContainerOptions {
                        force: true,
                        ..Default::default()
                    }),
                )
                .await;
            live.lock().unwrap_or_else(|p| p.into_inner()).remove(&run_id);
            let _ = exit.send(ProcessExit { code });
        });
    }

    /// Runs the install command in a one-off container (same mounts, no ports).
    async fn install(
        &self,
        launch: &ServiceLaunch,
        image: &str,
        deps_volume: &str,
        out: &mpsc::Sender<OutputLine>,
    ) -> Result<(), RuntimeError> {
        let Some(install) = launch.install_command.as_ref() else {
            return Ok(());
        };
        let mut cmd = install.clone();
        if launch.ecosystem == Ecosystem::Python
            && !(cmd.program == "python" && cmd.args.first().map(String::as_str) == Some("-m"))
        {
            let _ = out
                .send(OutputLine {
                    stream: LogStream::System,
                    text: format!(
                        "skipping install `{}` (not available in the Python image)",
                        cmd.display()
                    ),
                })
                .await;
            return Ok(());
        }
        let name = format!("lpm-install-{}", &launch.run_id.to_string()[..8]);
        let _ = out
            .send(OutputLine {
                stream: LogStream::System,
                text: format!("installing dependencies: {}", cmd.display()),
            })
            .await;
        cmd = CommandSpec {
            program: cmd.program,
            args: cmd.args,
        };
        let config = self.container_config(launch, image, container_command(&cmd), deps_volume, false)?;
        self.create_and_start(&name, config, None).await?;
        let (etx, erx) = oneshot::channel();
        let (otx, mut orx) = mpsc::channel(256);
        let live = Arc::new(Mutex::new(HashMap::new()));
        Self::attach(self.docker.clone(), name, launch.run_id, live, otx, etx);
        let fwd = out.clone();
        let pump = tokio::spawn(async move {
            while let Some(l) = orx.recv().await {
                let _ = fwd.send(l).await;
            }
        });
        let code = erx.await.ok().and_then(|e| e.code);
        let _ = pump.await;
        if code != Some(0) {
            return Err(RuntimeError::Failed(format!(
                "dependency install failed (exit {code:?})"
            )));
        }
        Ok(())
    }
}

#[async_trait]
impl ServiceRuntime for DockerRuntime {
    fn kind(&self) -> &'static str {
        "docker"
    }

    fn bind_host(&self) -> &'static str {
        "0.0.0.0"
    }

    fn probe_host(&self, handle: &RunHandle) -> String {
        // Inside a container on the same network: reach the service by name.
        // Running LPM natively with Docker mode: the published port on localhost.
        if Path::new("/.dockerenv").exists() {
            handle.container_id.clone().unwrap_or_else(|| "127.0.0.1".into())
        } else {
            "127.0.0.1".into()
        }
    }

    async fn start(&self, launch: ServiceLaunch) -> Result<StartedProcess, RuntimeError> {
        if self.mapper.to_host(&launch.project_root).is_none() {
            return Err(RuntimeError::Failed(format!(
                "{} is not inside the mounted workspace {}",
                launch.project_root.display(),
                self.cfg.container_workspace.display()
            )));
        }
        if !launch.working_dir.is_dir() {
            return Err(RuntimeError::WorkingDirMissing(
                launch.working_dir.display().to_string(),
            ));
        }
        self.ensure_network().await?;
        let image = select_image(
            launch.docker_image.as_deref(),
            &self.cfg.images,
            launch.ecosystem,
            &launch.command.program,
        );
        let name = container_name(&launch);
        let deps_volume = format!("lpm-deps-{}", launch.service_id);
        let hash = Self::lock_hash(&launch.working_dir);
        let needs_install = launch.install_command.is_some()
            && self
                .installed
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .get(&deps_volume)
                != Some(&hash);
        let cmd = container_command(&launch.command);
        let (out_tx, out_rx) = mpsc::channel(1024);
        let (exit_tx, exit_rx) = oneshot::channel();
        let handle = RunHandle {
            run_id: launch.run_id,
            service_id: launch.service_id,
            pid: None,
            process_start_time: None,
            container_id: Some(name.clone()),
        };
        let resolved = CommandSpec {
            program: cmd[0].clone(),
            args: cmd[1..].to_vec(),
        };
        self.live
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(launch.run_id, name.clone());

        if self.image_present(&image).await && !needs_install {
            // Fast path: synchronous so port conflicts can be retried.
            let config = self.container_config(&launch, &image, cmd, &deps_volume, true)?;
            if let Err(e) = self.create_and_start(&name, config, launch.port).await {
                self.live
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .remove(&launch.run_id);
                return Err(e);
            }
            Self::attach(
                self.docker.clone(),
                name,
                launch.run_id,
                self.live.clone(),
                out_tx,
                exit_tx,
            );
        } else {
            // Slow path (pull / install) in the background; output explains progress.
            let me = DockerRuntime {
                docker: self.docker.clone(),
                cfg: self.cfg.clone(),
                mapper: self.mapper.clone(),
                live: self.live.clone(),
                cancelled: self.cancelled.clone(),
                installed: self.installed.clone(),
            };
            tokio::spawn(async move {
                let result: Result<(), RuntimeError> = async {
                    if !me.image_present(&image).await {
                        Self::pull(&me.docker, &image, &out_tx).await?;
                    }
                    if needs_install {
                        me.install(&launch, &image, &deps_volume, &out_tx).await?;
                        me.installed
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .insert(deps_volume.clone(), hash);
                    }
                    if me
                        .cancelled
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .remove(&launch.run_id)
                    {
                        return Err(RuntimeError::Failed("stopped before start".into()));
                    }
                    let config = me.container_config(&launch, &image, cmd, &deps_volume, true)?;
                    me.create_and_start(&name, config, launch.port).await
                }
                .await;
                match result {
                    Ok(()) => Self::attach(
                        me.docker.clone(),
                        name,
                        launch.run_id,
                        me.live.clone(),
                        out_tx,
                        exit_tx,
                    ),
                    Err(e) => {
                        let _ = out_tx
                            .send(OutputLine {
                                stream: LogStream::System,
                                text: e.to_string(),
                            })
                            .await;
                        me.live
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .remove(&launch.run_id);
                        let _ = exit_tx.send(ProcessExit { code: None });
                    }
                }
            });
        }
        Ok(StartedProcess {
            handle,
            resolved_command: resolved,
            output: out_rx,
            exit: exit_rx,
        })
    }

    async fn stop(&self, handle: &RunHandle, grace: Duration) -> Result<(), RuntimeError> {
        let Some(name) = handle.container_id.clone() else {
            return Ok(());
        };
        let exists = self.docker.inspect_container(&name, None).await.is_ok();
        if !exists {
            // still pulling/installing → cancel before the container is created
            if self
                .live
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .contains_key(&handle.run_id)
            {
                self.cancelled
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .insert(handle.run_id);
            }
            return Ok(());
        }
        let t = grace.as_secs().max(if grace.is_zero() { 0 } else { 1 }) as i64;
        match self
            .docker
            .stop_container(&name, Some(StopContainerOptions { t }))
            .await
        {
            Ok(()) => Ok(()),
            Err(e) if e.to_string().contains("304") || e.to_string().contains("not running") => Ok(()),
            Err(e) => {
                let _ = self
                    .docker
                    .remove_container(
                        &name,
                        Some(RemoveContainerOptions {
                            force: true,
                            ..Default::default()
                        }),
                    )
                    .await;
                Err(RuntimeError::Failed(format!("stop container: {e}")))
            }
        }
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
        let Some(name) = &handle.container_id else {
            return false;
        };
        matches!(self.docker.inspect_container(name, None).await, Ok(c) if c.state.as_ref().and_then(|s| s.running) == Some(true))
    }

    async fn adopt(&self, run: &RunRecord) -> Option<RunHandle> {
        if run.runtime != "docker" {
            return None;
        }
        let name = run.container_id.clone()?;
        let c = self.docker.inspect_container(&name, None).await.ok()?;
        if c.state.and_then(|s| s.running) != Some(true) {
            let _ = self
                .docker
                .remove_container(
                    &name,
                    Some(RemoveContainerOptions {
                        force: true,
                        ..Default::default()
                    }),
                )
                .await;
            return None;
        }
        Some(RunHandle {
            run_id: run.id,
            service_id: run.service_id,
            pid: None,
            process_start_time: None,
            container_id: Some(name),
        })
    }

    async fn usage(&self, handle: &RunHandle) -> Option<ResourceUsage> {
        let name = handle.container_id.as_ref()?;
        let mut s = self.docker.stats(
            name,
            Some(StatsOptions {
                stream: false,
                one_shot: false,
            }),
        );
        let st = s.next().await?.ok()?;
        let cpu_delta = st
            .cpu_stats
            .cpu_usage
            .total_usage
            .saturating_sub(st.precpu_stats.cpu_usage.total_usage) as f64;
        let sys_delta = st
            .cpu_stats
            .system_cpu_usage
            .unwrap_or(0)
            .saturating_sub(st.precpu_stats.system_cpu_usage.unwrap_or(0)) as f64;
        let cpus = st.cpu_stats.online_cpus.unwrap_or(1) as f64;
        let cpu = if sys_delta > 0.0 {
            (cpu_delta / sys_delta) * cpus * 100.0
        } else {
            0.0
        };
        Some(ResourceUsage {
            cpu_percent: cpu as f32,
            memory_bytes: st.memory_stats.usage.unwrap_or(0),
        })
    }
}

/// Removes stopped LPM containers left over from previous sessions.
pub async fn cleanup_exited(docker: &Docker) {
    let filters = HashMap::from([
        ("label".to_string(), vec![format!("{MANAGED}=true")]),
        ("status".to_string(), vec!["exited".to_string()]),
    ]);
    let opts = ListContainersOptions {
        all: true,
        filters,
        ..Default::default()
    };
    if let Ok(list) = docker.list_containers(Some(opts)).await {
        for c in list {
            if let Some(id) = c.id {
                let _ = docker
                    .remove_container(
                        &id,
                        Some(RemoveContainerOptions {
                            force: true,
                            ..Default::default()
                        }),
                    )
                    .await;
            }
        }
    }
}
