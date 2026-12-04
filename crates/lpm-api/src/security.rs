//! Security middleware: Host allowlist (DNS rebinding),
//! Origin check on state-changing requests and WebSocket upgrades (CSRF),
//! and the install token on every `/api/v1` request.

use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, Method};
use axum::middleware::Next;
use axum::response::Response;
use subtle::ConstantTimeEq;
use tower_http::cors::{AllowOrigin, CorsLayer};

use crate::error::ApiError;
use crate::state::AppState;

/// Token header name.
pub const TOKEN_HEADER: &str = "x-lpm-token";

/// Constant-time token comparison.
pub fn token_matches(expected: &str, given: &str) -> bool {
    expected.len() == given.len() && bool::from(expected.as_bytes().ct_eq(given.as_bytes()))
}

fn is_ws_upgrade(req: &Request) -> bool {
    req.headers()
        .get(header::UPGRADE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"))
}

/// Middleware applied to every request.
pub async fn guard(State(st): State<AppState>, req: Request, next: Next) -> Response {
    // 1. Host allowlist — protects everything, including index.html (token inside).
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("")
        .to_lowercase();
    if !st.allowed_hosts.contains(&host) {
        return ApiError::forbidden("FORBIDDEN_HOST", "Host header not allowed");
    }
    let path = req.uri().path().to_string();
    let is_api = path.starts_with("/api/");
    let is_dev_preflight = req.method() == Method::OPTIONS && st.dev_cors_origin.is_some();

    // 2. Origin check for mutations and WebSocket upgrades.
    let mutating = !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if (mutating || is_ws_upgrade(&req)) && !is_dev_preflight {
        if let Some(origin) = req.headers().get(header::ORIGIN).and_then(|o| o.to_str().ok()) {
            let o = origin.trim_end_matches('/').to_lowercase();
            if !st.allowed_origins().contains(&o) {
                return ApiError::forbidden("FORBIDDEN_ORIGIN", "Origin not allowed");
            }
        }
    }

    // 3. Token on the API (WebSocket authenticates with its first message).
    if is_api && path != "/api/v1/events" && !is_dev_preflight {
        let given = req
            .headers()
            .get(TOKEN_HEADER)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if !token_matches(&st.token, given) {
            return ApiError::unauthorized();
        }
    }
    next.run(req).await
}

/// CORS layer for the Vite dev server (dev builds only).
pub fn dev_cors(origin: &str) -> CorsLayer {
    let origin =
        HeaderValue::from_str(origin.trim_end_matches('/')).unwrap_or(HeaderValue::from_static("null"));
    CorsLayer::new()
        .allow_origin(AllowOrigin::exact(origin))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ])
        .allow_headers([
            header::CONTENT_TYPE,
            header::HeaderName::from_static(TOKEN_HEADER),
        ])
}
