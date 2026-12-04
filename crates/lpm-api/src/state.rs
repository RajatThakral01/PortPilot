//! Shared handler state.

use std::path::PathBuf;
use std::sync::Arc;

use lpm_application::Core;
use tokio::sync::watch;

/// State available to every handler.
#[derive(Clone)]
pub struct AppState {
    /// Application core.
    pub core: Arc<Core>,
    /// Install token (required in `X-LPM-Token`).
    pub token: Arc<String>,
    /// Accepted `Host` header values (`host:port`).
    pub allowed_hosts: Arc<Vec<String>>,
    /// Built UI directory (contains `index.html`).
    pub web_dir: Option<PathBuf>,
    /// Dev-only extra allowed origin (Vite dev server).
    pub dev_cors_origin: Option<String>,
    /// Flips to `true` on shutdown (closes WebSockets).
    pub shutdown: watch::Receiver<bool>,
    /// Server version.
    pub version: &'static str,
    /// Notified by `POST /system/shutdown` to stop the server gracefully.
    pub stop_server: Arc<tokio::sync::Notify>,
}

impl AppState {
    /// Default allowed hosts for a port: `127.0.0.1:<port>`, `localhost:<port>`.
    pub fn default_hosts(port: u16, extra: &[String]) -> Vec<String> {
        let mut v = vec![
            format!("127.0.0.1:{port}"),
            format!("localhost:{port}"),
            format!("[::1]:{port}"),
        ];
        v.extend(extra.iter().map(|h| h.to_lowercase()));
        v
    }

    /// Allowed browser origins derived from the allowed hosts.
    pub fn allowed_origins(&self) -> Vec<String> {
        let mut o: Vec<String> = self.allowed_hosts.iter().map(|h| format!("http://{h}")).collect();
        if let Some(d) = &self.dev_cors_origin {
            o.push(d.trim_end_matches('/').to_lowercase());
        }
        o
    }
}
