//! Application errors (mapped to HTTP by the API adapter).

use lpm_domain::DomainError;
use serde::Serialize;
use serde_json::{json, Value};

/// Error category; each maps to one API error code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorKind {
    /// Malformed request.
    BadRequest,
    /// Unknown id.
    NotFound,
    /// Uniqueness conflict.
    Conflict,
    /// Operation not allowed in the current runtime state.
    InvalidState,
    /// Requested port is taken.
    PortInUse,
    /// No free port in the range.
    PortRangeExhausted,
    /// Field validation failed.
    ValidationError,
    /// Dependency cycle.
    DependencyCycle,
    /// Path outside the allowed roots.
    PathNotAllowed,
    /// Process/container failure.
    RuntimeError,
    /// Refused for safety (e.g. killing a system process).
    Forbidden,
    /// Unexpected failure.
    Internal,
}

impl ErrorKind {
    /// Stable API code string.
    pub fn code(self) -> &'static str {
        match self {
            ErrorKind::BadRequest => "BAD_REQUEST",
            ErrorKind::NotFound => "NOT_FOUND",
            ErrorKind::Conflict => "CONFLICT",
            ErrorKind::InvalidState => "INVALID_STATE",
            ErrorKind::PortInUse => "PORT_IN_USE",
            ErrorKind::PortRangeExhausted => "PORT_RANGE_EXHAUSTED",
            ErrorKind::ValidationError => "VALIDATION_ERROR",
            ErrorKind::DependencyCycle => "DEPENDENCY_CYCLE",
            ErrorKind::PathNotAllowed => "PATH_NOT_ALLOWED",
            ErrorKind::RuntimeError => "RUNTIME_ERROR",
            ErrorKind::Forbidden => "FORBIDDEN",
            ErrorKind::Internal => "INTERNAL",
        }
    }
}

/// Error returned by every use case.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[error("{}: {message}", kind.code())]
pub struct AppError {
    /// Category.
    pub kind: ErrorKind,
    /// Human readable message.
    pub message: String,
    /// Structured details (`{}` when none).
    pub details: Value,
}

/// Result alias.
pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    /// Generic constructor.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            details: json!({}),
        }
    }

    /// Adds details.
    pub fn with_details(mut self, details: Value) -> Self {
        self.details = details;
        self
    }

    /// `NOT_FOUND` for an entity.
    pub fn not_found(what: &str, id: impl std::fmt::Display) -> Self {
        Self::new(ErrorKind::NotFound, format!("{what} {id} not found"))
    }

    /// `VALIDATION_ERROR` for a field.
    pub fn validation(field: &str, reason: impl Into<String>) -> Self {
        let reason = reason.into();
        Self::new(ErrorKind::ValidationError, format!("invalid {field}: {reason}"))
            .with_details(json!({ "fields": { field: reason } }))
    }

    /// `CONFLICT`.
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Conflict, message)
    }

    /// `INVALID_STATE`.
    pub fn invalid_state(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::InvalidState, message)
    }

    /// `INTERNAL`.
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Internal, message)
    }

    /// `RUNTIME_ERROR`.
    pub fn runtime(message: impl Into<String>) -> Self {
        let m = message.into();
        Self::new(ErrorKind::RuntimeError, m.clone()).with_details(json!({ "cause": m }))
    }

    /// `FORBIDDEN`.
    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Forbidden, message)
    }

    /// `PATH_NOT_ALLOWED`.
    pub fn path_not_allowed(path: &std::path::Path) -> Self {
        Self::new(
            ErrorKind::PathNotAllowed,
            format!("path {} is outside the allowed workspace roots", path.display()),
        )
    }
}

impl From<DomainError> for AppError {
    fn from(e: DomainError) -> Self {
        match &e {
            DomainError::Validation { field, reason } => AppError::validation(field, reason.clone()),
            DomainError::DependencyCycle(ids) => AppError::new(ErrorKind::DependencyCycle, e.to_string())
                .with_details(json!({ "cycle": ids.iter().map(|i| i.to_string()).collect::<Vec<_>>() })),
            DomainError::InvalidTransition { .. } => AppError::invalid_state(e.to_string()),
            DomainError::InvalidPort(_) | DomainError::InvalidPortRange { .. } => {
                AppError::validation("port", e.to_string())
            }
            DomainError::InvalidPath(..) => AppError::validation("path", e.to_string()),
            DomainError::InvalidId(_) => AppError::new(ErrorKind::BadRequest, e.to_string()),
        }
    }
}
