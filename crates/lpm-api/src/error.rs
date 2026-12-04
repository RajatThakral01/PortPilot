//! `AppError` → HTTP response mapping and the standard error body
//! `{"error":{"code","message","details"}}`.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use lpm_application::{AppError, ErrorKind};
use serde_json::json;

/// API error wrapper.
#[derive(Debug)]
pub struct ApiError(pub AppError);

impl From<AppError> for ApiError {
    fn from(e: AppError) -> Self {
        Self(e)
    }
}

impl ApiError {
    /// Builds an error with an explicit code.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self(AppError::new(kind, message))
    }

    /// 401 UNAUTHORIZED.
    pub fn unauthorized() -> Response {
        error_body(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "missing or invalid X-LPM-Token",
            json!({}),
        )
    }

    /// 403 with a custom code.
    pub fn forbidden(code: &str, message: &str) -> Response {
        error_body(StatusCode::FORBIDDEN, code, message, json!({}))
    }
}

/// HTTP status for an error kind.
pub fn status_for(kind: ErrorKind) -> StatusCode {
    match kind {
        ErrorKind::BadRequest => StatusCode::BAD_REQUEST,
        ErrorKind::NotFound => StatusCode::NOT_FOUND,
        ErrorKind::Conflict
        | ErrorKind::InvalidState
        | ErrorKind::PortInUse
        | ErrorKind::PortRangeExhausted => StatusCode::CONFLICT,
        ErrorKind::ValidationError | ErrorKind::DependencyCycle => StatusCode::UNPROCESSABLE_ENTITY,
        ErrorKind::PathNotAllowed | ErrorKind::Forbidden => StatusCode::FORBIDDEN,
        ErrorKind::RuntimeError => StatusCode::BAD_GATEWAY,
        ErrorKind::Internal => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

/// Standard error body.
pub fn error_body(status: StatusCode, code: &str, message: &str, details: serde_json::Value) -> Response {
    (
        status,
        Json(json!({ "error": { "code": code, "message": message, "details": details } })),
    )
        .into_response()
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let e = self.0;
        // Internal errors never leak details.
        let (message, details) = if e.kind == ErrorKind::Internal {
            ("internal error".to_string(), json!({}))
        } else {
            (e.message, e.details)
        };
        error_body(status_for(e.kind), e.kind.code(), &message, details)
    }
}

/// Handler result alias.
pub type ApiResult<T> = Result<T, ApiError>;
