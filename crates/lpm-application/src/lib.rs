//! LPM application layer (hexagonal core).
//!
//! * [`ports`]: traits every outbound adapter implements (repositories,
//!   runtime, port probe, detector, health, logs, config files, events).
//! * [`Core`]: the use cases the inbound adapter (HTTP API) drives.
//! * [`supervisor`]: one actor task per running service (logs, health,
//!   metrics, exit handling, restart policy).

pub mod core;
pub mod error;
pub mod ports;
pub mod settings;
pub mod supervisor;
pub mod usecases;
pub mod views;

pub use crate::core::{Core, CoreOptions, Ports};
pub use error::{AppError, AppResult, ErrorKind};
pub use settings::{Settings, SettingsPatch, Theme};
