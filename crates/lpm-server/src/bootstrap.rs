//! Composition root: the only place that knows concrete adapter types.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context;
use lpm_adapters::config::EnvFileWriter;
use lpm_adapters::detect::FsProjectDetector;
use lpm_adapters::events::BroadcastEventBus;
use lpm_adapters::health::NetHealthChecker;
use lpm_adapters::logs::FileLogStore;
use lpm_adapters::ports::{NativeListenerScanner, NativePortProbe};
use lpm_adapters::runtime::native::NativeRuntime;
use lpm_adapters::sqlite::{connect, SqliteStore};
use lpm_api::AppState;
use lpm_application::ports::{ListenerScanner, PortProbe, ServiceRuntime};
use lpm_application::{Core, CoreOptions, Ports, Settings};
use lpm_domain::service::HealthCheck;
use tokio::sync::watch;

use crate::config::{Config, RuntimeMode};

/// Everything `main` needs to serve.
pub struct App {
    /// Router with state.
    pub router: axum::Router,
    /// Core (for shutdown).
    pub core: Arc<Core>,
    /// Signals WebSockets to close.
    pub shutdown_tx: watch::Sender<bool>,
    /// Notified by `POST /api/v1/system/shutdown`.
    pub stop_server: Arc<tokio::sync::Notify>,
}

/// Resolves the UI directory: `LPM_WEB_DIR`, `<exe dir>/web`, `./web/dist`.
fn resolve_web_dir(config: &Config) -> Option<PathBuf> {
    if let Some(d) = &config.web_dir {
        return Some(d.clone());
    }
    let mut candidates = vec![];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("web"));
        }
    }
    candidates.push(PathBuf::from("web/dist"));
    candidates
        .into_iter()
        .find(|c| c.join("index.html").is_file())
        .or_else(|| embedded_web_dir(config))
}

/// With `embed-ui`: unpacks the UI baked into the binary into
/// `<data>/web/<hash of index.html>` (once per UI build) and returns it.
#[cfg(feature = "embed-ui")]
fn embedded_web_dir(config: &Config) -> Option<PathBuf> {
    use sha2::{Digest, Sha256};
    static WEB: include_dir::Dir<'static> = include_dir::include_dir!("$CARGO_MANIFEST_DIR/../../web/dist");
    let index = WEB.get_file("index.html")?;
    let hash: String = Sha256::digest(index.contents())
        .iter()
        .take(6)
        .map(|b| format!("{b:02x}"))
        .collect();
    let dir = config.data_dir.join("web").join(hash);
    if !dir.join("index.html").is_file() {
        let tmp = dir.with_extension("tmp");
        let _ = std::fs::remove_dir_all(&tmp);
        if let Err(e) = std::fs::create_dir_all(&tmp).and_then(|_| WEB.extract(&tmp)) {
            tracing::warn!(error = %e, "unpacking the embedded web UI failed");
            return None;
        }
        if let Err(e) = std::fs::rename(&tmp, &dir) {
            tracing::warn!(error = %e, "unpacking the embedded web UI failed");
            return None;
        }
    }
    Some(dir)
}

#[cfg(not(feature = "embed-ui"))]
fn embedded_web_dir(_config: &Config) -> Option<PathBuf> {
    None
}

type RuntimeAdapters = (
    Arc<dyn ServiceRuntime>,
    Arc<dyn PortProbe>,
    Arc<dyn ListenerScanner>,
);

fn runtime_adapters(config: &Config) -> anyhow::Result<RuntimeAdapters> {
    match config.runtime {
        RuntimeMode::Native => Ok((
            Arc::new(NativeRuntime::new()),
            Arc::new(NativePortProbe),
            Arc::new(NativeListenerScanner::default()),
        )),
        #[cfg(feature = "docker")]
        RuntimeMode::Docker => {
            use lpm_adapters::ports::docker_probe::{DockerListenerScanner, DockerPortProbe};
            use lpm_adapters::runtime::docker::{DockerConfig, DockerRuntime};
            let docker_cfg = DockerConfig {
                docker_host: config.docker_host.clone(),
                network: config.docker_network.clone(),
                host_workspace: config.host_workspace_path.clone().unwrap_or_default(),
                container_workspace: config.container_workspace_path.clone(),
                images: config.docker_images.clone(),
            };
            let rt = Arc::new(DockerRuntime::connect(docker_cfg).context("connecting to Docker")?);
            let probe = Arc::new(DockerPortProbe::new(rt.client()));
            let client = rt.client();
            tokio::spawn(async move { lpm_adapters::runtime::docker::cleanup_exited(&client).await });
            let listeners = Arc::new(DockerListenerScanner::new(rt.client()));
            Ok((rt, probe, listeners))
        }
        #[cfg(not(feature = "docker"))]
        RuntimeMode::Docker => anyhow::bail!("this build has no Docker support (feature `docker` disabled)"),
    }
}

/// Builds adapters, core and router.
pub async fn build(config: &Config) -> anyhow::Result<App> {
    std::fs::create_dir_all(&config.data_dir)
        .with_context(|| format!("creating data dir {}", config.data_dir.display()))?;
    let pool = connect(&config.database_url).await.context("opening database")?;
    let store = Arc::new(SqliteStore::new(pool));
    let (runtime, probe, listeners) = runtime_adapters(config)?;
    let logs = Arc::new(FileLogStore::new(
        Some(config.data_dir.join("logs")),
        config.log_buffer_lines as usize,
        config.log_file_max_bytes,
        config.log_file_keep,
    ));
    let ports = Ports {
        projects: store.clone(),
        services: store.clone(),
        links: store.clone(),
        runs: store.clone(),
        settings: store.clone(),
        config_changes: store.clone(),
        registry: store.clone(),
        probe,
        detector: Arc::new(FsProjectDetector),
        runtime,
        logs,
        health: Arc::new(NetHealthChecker),
        config_writer: Arc::new(EnvFileWriter),
        events: Arc::new(BroadcastEventBus::default()),
        listeners,
        killer: Arc::new(lpm_adapters::killer::SysinfoProcessKiller),
        folders: Arc::new(lpm_adapters::folders::LocalFolderBrowser::new(
            config.home_dir.clone(),
        )),
    };
    let default_settings = Settings {
        port_range: config.port_range,
        scan_depth: config.scan_depth,
        stop_on_exit: config.stop_on_exit,
        max_running_services: config.max_running_services,
        default_health_check: HealthCheck {
            startup_timeout_secs: config.startup_timeout_secs,
            interval_secs: config.health_interval_secs,
            ..HealthCheck::default()
        },
        log_buffer_lines: config.log_buffer_lines,
        theme: Default::default(),
    };
    let opts = CoreOptions {
        base_env: config.env_passthrough.clone(),
        stop_grace: config.stop_grace,
        backups_dir: config.data_dir.join("backups"),
        allowed_roots: (config.runtime == RuntimeMode::Docker)
            .then(|| vec![config.container_workspace_path.clone()]),
        docker_mode: config.runtime == RuntimeMode::Docker,
        default_settings,
        ..CoreOptions::default()
    };
    let core = Core::new(ports, opts)
        .await
        .map_err(|e| anyhow::anyhow!(e.to_string()))?;
    core.seed_workspace_roots(&config.workspace_roots)
        .await
        .map_err(|e| anyhow::anyhow!(e.to_string()))?;
    match core.reconcile_runs().await {
        Ok((adopted, closed)) if adopted + closed > 0 => {
            tracing::info!(adopted, closed, "reconciled runs from previous session")
        }
        Ok(_) => {}
        Err(e) => tracing::warn!(error = %e, "run reconciliation failed"),
    }
    core.start_autostart_services().await;

    let token = crate::config::token::load_or_create(&config.data_dir, config.api_token.as_deref())
        .context("install token")?;
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let stop_server = Arc::new(tokio::sync::Notify::new());
    let web_dir = resolve_web_dir(config);
    match &web_dir {
        Some(d) => tracing::info!(dir = %d.display(), "serving web UI"),
        None => tracing::warn!("web UI not found (build web/ or set LPM_WEB_DIR); API only"),
    }
    let state = AppState {
        core: core.clone(),
        token: Arc::new(token),
        allowed_hosts: Arc::new(AppState::default_hosts(config.port, &config.allowed_hosts)),
        web_dir,
        dev_cors_origin: config.dev_cors_origin.clone(),
        shutdown: shutdown_rx,
        version: env!("CARGO_PKG_VERSION"),
        stop_server: stop_server.clone(),
    };
    Ok(App {
        router: lpm_api::router(state),
        core,
        shutdown_tx,
        stop_server,
    })
}
