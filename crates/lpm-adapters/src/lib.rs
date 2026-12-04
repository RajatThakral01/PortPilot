//! LPM outbound adapters. Each module implements one or more port traits
//! from `lpm_application::ports`. Only `lpm-server` wires concrete types.

pub mod config;
pub mod detect;
pub mod events;
pub mod folders;
pub mod health;
pub mod killer;
pub mod logs;
pub mod ports;
pub mod runtime;
pub mod sqlite;
