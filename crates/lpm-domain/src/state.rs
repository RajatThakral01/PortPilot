//! Service runtime state machine.

use serde::{Deserialize, Serialize};

use crate::DomainError;

/// Live state of a service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeState {
    /// Not running.
    #[default]
    Stopped,
    /// Spawned, waiting for readiness.
    Starting,
    /// Ready and healthy.
    Running,
    /// Running but failing health checks (or never became ready).
    Unhealthy,
    /// Stop in progress.
    Stopping,
    /// Exited unexpectedly.
    Crashed,
}

impl RuntimeState {
    /// True while a process/container exists.
    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Starting | Self::Running | Self::Unhealthy | Self::Stopping
        )
    }

    /// True if a start may be requested.
    pub fn can_start(self) -> bool {
        matches!(self, Self::Stopped | Self::Crashed)
    }
}

/// Events driving the state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StateEvent {
    /// User/system requested a start.
    StartRequested,
    /// Readiness or health probe succeeded.
    ProbeOk,
    /// Startup timeout elapsed without readiness.
    StartupTimedOut,
    /// Liveness failure threshold reached.
    ProbeFailed,
    /// Stop requested.
    StopRequested,
    /// Process exited without a stop request.
    ExitedUnexpectedly,
    /// Stop finished and port verified free.
    StopCompleted,
}

/// Applies an event; returns the next state or `InvalidTransition`.
pub fn transition(from: RuntimeState, event: StateEvent) -> Result<RuntimeState, DomainError> {
    use RuntimeState as S;
    use StateEvent as E;
    let next = match (from, event) {
        (S::Stopped | S::Crashed, E::StartRequested) => S::Starting,
        (S::Starting | S::Unhealthy, E::ProbeOk) => S::Running,
        (S::Running, E::ProbeOk) => S::Running,
        (S::Starting, E::StartupTimedOut) => S::Unhealthy,
        (S::Running, E::ProbeFailed) => S::Unhealthy,
        (S::Unhealthy, E::ProbeFailed) => S::Unhealthy,
        (S::Starting | S::Running | S::Unhealthy, E::StopRequested) => S::Stopping,
        (S::Crashed, E::StopRequested) => S::Stopped,
        (S::Starting | S::Running | S::Unhealthy, E::ExitedUnexpectedly) => S::Crashed,
        (S::Stopping, E::ExitedUnexpectedly) => S::Stopping,
        (S::Stopping, E::StopCompleted) => S::Stopped,
        (from, event) => return Err(DomainError::InvalidTransition { from, event }),
    };
    Ok(next)
}
