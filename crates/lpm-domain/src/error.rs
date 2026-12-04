//! Domain errors.

use crate::ids::ServiceId;
use crate::state::{RuntimeState, StateEvent};

/// Errors raised by domain invariants.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum DomainError {
    /// Port number outside the allowed range.
    #[error("invalid port {0}: must be between 1024 and 65535")]
    InvalidPort(u32),
    /// Port range with start >= end or out of bounds.
    #[error("invalid port range {start}-{end}")]
    InvalidPortRange {
        /// Range start.
        start: u32,
        /// Range end.
        end: u32,
    },
    /// Path rejected (absolute, `..`, NUL, ...).
    #[error("invalid path '{0}': {1}")]
    InvalidPath(String, &'static str),
    /// Identifier could not be parsed.
    #[error("invalid id '{0}'")]
    InvalidId(String),
    /// Illegal state transition.
    #[error("cannot apply {event:?} while {from:?}")]
    InvalidTransition {
        /// Current state.
        from: RuntimeState,
        /// Event applied.
        event: StateEvent,
    },
    /// Service dependency cycle.
    #[error("dependency cycle between services")]
    DependencyCycle(Vec<ServiceId>),
    /// Generic validation failure on a named field.
    #[error("invalid {field}: {reason}")]
    Validation {
        /// Field name.
        field: String,
        /// Human readable reason.
        reason: String,
    },
}

impl DomainError {
    /// Convenience constructor for [`DomainError::Validation`].
    pub fn validation(field: impl Into<String>, reason: impl Into<String>) -> Self {
        Self::Validation {
            field: field.into(),
            reason: reason.into(),
        }
    }
}
