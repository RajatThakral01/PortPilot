//! Server configuration and install token.

pub mod env;
pub mod token;

pub use env::{Config, ConfigError, LogFormat, RuntimeMode};
