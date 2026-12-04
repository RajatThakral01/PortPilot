//! LPM domain layer.
//!
//! Pure types and policies with no I/O: entities (projects, services, links,
//! port allocations, runs), the runtime state machine, start ordering, port
//! candidate ordering and environment composition. Everything here is
//! deterministic and unit-testable.

pub mod allocation;
pub mod command;
pub mod env;
pub mod error;
pub mod event;
pub mod graph;
pub mod ids;
pub mod link;
pub mod path;
pub mod port;
pub mod project;
pub mod run;
pub mod service;
pub mod state;

pub use error::DomainError;

/// Current UTC time. Kept here so all layers format timestamps identically.
pub fn now() -> time::OffsetDateTime {
    time::OffsetDateTime::now_utc()
}

/// RFC 3339 serde helpers for `OffsetDateTime` fields.
pub use time::serde::rfc3339;
