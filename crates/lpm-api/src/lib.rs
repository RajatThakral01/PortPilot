//! LPM HTTP API (driving adapter): REST under `/api/v1`, a WebSocket event
//! stream at `/api/v1/events`, and the static web UI.

pub mod error;
pub mod extract;
pub mod routes;
pub mod security;
pub mod state;
pub mod static_files;

use axum::middleware;
use axum::Router;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::trace::TraceLayer;

pub use state::AppState;

/// Maximum request body size (1 MB).
pub const BODY_LIMIT: usize = 1024 * 1024;

/// Builds the full router with security middleware applied.
pub fn router(state: AppState) -> Router {
    let api = routes::api_routes();
    let mut app = Router::new()
        .merge(api)
        .fallback(static_files::serve)
        .layer(middleware::from_fn_with_state(state.clone(), security::guard))
        .layer(RequestBodyLimitLayer::new(BODY_LIMIT))
        .layer(TraceLayer::new_for_http());
    if let Some(origin) = state.dev_cors_origin.clone() {
        app = app.layer(security::dev_cors(&origin));
    }
    app.with_state(state)
}
