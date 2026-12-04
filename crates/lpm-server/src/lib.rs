//! LPM server library: configuration, composition root and run loop.
//! The `lpm` binary is a thin wrapper around [`run`].

pub mod bootstrap;
pub mod cli;
pub mod config;
pub mod daemon;
pub mod instance;
pub mod settings_cli;
pub mod shutdown;
pub mod telemetry;

use std::net::SocketAddr;

use anyhow::Context;

use crate::config::Config;

/// `lpm serve`: logging, async runtime and [`run`], blocking until shutdown.
/// Shared by the `lpm` binary and the desktop app (which runs itself with
/// `serve` as the background daemon).
pub fn serve_blocking(config: Config) -> std::process::ExitCode {
    telemetry::init(&config);
    tracing::info!(version = env!("CARGO_PKG_VERSION"), runtime = ?config.runtime, port = config.port, "lpm starting");
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(r) => r,
        Err(e) => {
            tracing::error!(error = %e, "starting the async runtime failed");
            return std::process::ExitCode::FAILURE;
        }
    };
    match runtime.block_on(run(config)) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!(error = format!("{e:#}"), "lpm failed");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Builds the app and serves until a shutdown signal; then stops services
/// (if `stop_on_exit`) and closes WebSockets.
///
/// Only one service runs per data folder. If the preferred port is taken by
/// another program the service uses a free one (unless `LPM_PORT` was set)
/// and records it in `<data>/server.json` for the `lpm` commands and the
/// desktop app; see [`instance`].
pub async fn run(mut config: Config) -> anyhow::Result<()> {
    let _lock = instance::lock(&config.data_dir)?;
    let listener = instance::bind(config.host, config.port, config.port_explicit).await?;
    let addr: SocketAddr = listener.local_addr().context("reading the listening address")?;
    // Accepted `Host` headers and origins follow the port actually in use.
    config.port = addr.port();
    let app = bootstrap::build(&config).await?;
    let pid = std::process::id();
    instance::write(
        &config.data_dir,
        &instance::ServerInfo {
            base: instance::base_url(config.host, config.port),
            port: config.port,
            pid,
            version: env!("CARGO_PKG_VERSION").to_string(),
        },
    )
    .with_context(|| {
        format!(
            "writing {}",
            config.data_dir.join(instance::SERVER_FILE).display()
        )
    })?;
    tracing::info!(%addr, runtime = app.core.runtime_kind(), data_dir = %config.data_dir.display(), "lpm listening");
    let result = serve(listener, app, shutdown::signal()).await;
    instance::remove(&config.data_dir, pid);
    result
}

/// Serves on an existing listener until `stop` resolves (used by tests).
pub async fn serve(
    listener: tokio::net::TcpListener,
    app: bootstrap::App,
    stop: impl std::future::Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    let core = app.core.clone();
    let tx = app.shutdown_tx;
    let stop_server = app.stop_server;
    axum::serve(
        listener,
        app.router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        tokio::select! {
            _ = stop => {},
            _ = stop_server.notified() => tracing::info!("shutdown requested over the API"),
        }
        tracing::info!("shutting down");
        core.shutdown().await;
        let _ = tx.send(true);
    })
    .await
    .context("server error")
}
