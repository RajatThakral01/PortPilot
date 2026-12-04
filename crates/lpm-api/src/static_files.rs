//! Static UI serving. `index.html` gets the install token injected at serve
//! time (the Host check in `security.rs` keeps it away from foreign sites).

use std::path::{Component, Path, PathBuf};

use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use lpm_application::ErrorKind;

use crate::error::ApiError;
use crate::state::AppState;

/// Placeholder replaced with the token in `index.html`.
pub const TOKEN_PLACEHOLDER: &str = "__LPM_TOKEN__";

/// Content Security Policy for the UI page: only PortPilot's own scripts,
/// styles and API (including its WebSocket); no framing, plugins or foreign
/// form targets. Inline styles are allowed for React `style` attributes.
pub const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
img-src 'self' data:; font-src 'self' data:; connect-src 'self' ws: wss:; object-src 'none'; \
base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "txt" => "text/plain; charset=utf-8",
        "map" => "application/json",
        _ => "application/octet-stream",
    }
}

/// Resolves a URL path inside `root` (rejects `..`, absolute and prefix components).
fn safe_join(root: &Path, url_path: &str) -> Option<PathBuf> {
    let mut out = root.to_path_buf();
    for c in Path::new(url_path.trim_start_matches('/')).components() {
        match c {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(out)
}

const FALLBACK_PAGE: &str = "<!doctype html><html><head><meta charset=\"utf-8\"><title>PortPilot</title></head><body style=\"font-family:system-ui;padding:2rem;max-width:42rem\"><h1>PortPilot is running</h1><p>This copy of <code>lpm</code> was built without the web UI (for example with <code>cargo install</code>). The terminal UI works: run <code>lpm</code> or <code>lpm ui</code>.</p><p>For the web UI, install a release build (installer, npm or the install script), or build from source with <code>npm ci &amp;&amp; npm run build</code> in <code>web/</code> and then <code>cargo install --path crates/lpm-server --features embed-ui</code>.</p></body></html>";

/// Fallback handler: `/api/*` → JSON 404; files from the UI dir; SPA routes → `index.html`.
pub async fn serve(State(st): State<AppState>, req: Request) -> Response {
    let path = req.uri().path().to_string();
    if path.starts_with("/api/") || path == "/api" {
        return ApiError::new(ErrorKind::NotFound, format!("no route for {path}")).into_response();
    }
    let Some(root) = st.web_dir.as_ref() else {
        return Html(FALLBACK_PAGE).into_response();
    };
    let has_ext = Path::new(&path).extension().is_some();
    if has_ext && path != "/index.html" {
        let Some(file) = safe_join(root, &path) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        return match tokio::fs::read(&file).await {
            Ok(bytes) => {
                let mut resp = bytes.into_response();
                let h = resp.headers_mut();
                h.insert(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static(content_type(&file)),
                );
                let cache = if path.starts_with("/assets/") {
                    "public, max-age=31536000, immutable"
                } else {
                    "no-cache"
                };
                h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
                h.insert(
                    header::X_CONTENT_TYPE_OPTIONS,
                    HeaderValue::from_static("nosniff"),
                );
                resp
            }
            Err(_) => StatusCode::NOT_FOUND.into_response(),
        };
    }
    match tokio::fs::read_to_string(root.join("index.html")).await {
        Ok(html) => {
            let html = html.replace(TOKEN_PLACEHOLDER, &st.token);
            let mut resp = Html(html).into_response();
            let h = resp.headers_mut();
            h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
            h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
            h.insert(
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            );
            h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
            resp
        }
        Err(_) => Html(FALLBACK_PAGE).into_response(),
    }
}
