//! User-tunable settings (persisted; defaults come from server config).

use lpm_domain::port::PortRange;
use lpm_domain::service::HealthCheck;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

/// UI theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    /// Follow the OS.
    #[default]
    System,
    /// Light.
    Light,
    /// Dark.
    Dark,
}

/// Persisted settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Allocation range.
    pub port_range: PortRange,
    /// Scan depth (1..=6).
    pub scan_depth: u8,
    /// Stop services when LPM exits.
    pub stop_on_exit: bool,
    /// Guard rail on concurrently running services.
    pub max_running_services: u16,
    /// Health check template for new services.
    pub default_health_check: HealthCheck,
    /// In-memory log lines per service.
    pub log_buffer_lines: u32,
    /// UI theme.
    pub theme: Theme,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            port_range: PortRange::default(),
            scan_depth: 3,
            stop_on_exit: true,
            max_running_services: 20,
            default_health_check: HealthCheck::default(),
            log_buffer_lines: 2000,
            theme: Theme::System,
        }
    }
}

/// Partial update of [`Settings`].
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsPatch {
    /// New range.
    pub port_range: Option<PortRangeInput>,
    /// New depth.
    pub scan_depth: Option<u8>,
    /// Stop on exit.
    pub stop_on_exit: Option<bool>,
    /// Max running.
    pub max_running_services: Option<u16>,
    /// Default health check.
    pub default_health_check: Option<HealthCheck>,
    /// Log buffer lines.
    pub log_buffer_lines: Option<u32>,
    /// Theme.
    pub theme: Option<Theme>,
}

/// Unvalidated port range input.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct PortRangeInput {
    /// Start.
    pub start: u32,
    /// End.
    pub end: u32,
}

impl Settings {
    /// Validates and applies a patch, returning the new settings.
    pub fn apply(&self, patch: SettingsPatch) -> AppResult<Settings> {
        let mut s = self.clone();
        if let Some(r) = patch.port_range {
            s.port_range = PortRange::new(r.start, r.end)
                .map_err(|e| AppError::validation("port_range", e.to_string()))?;
        }
        if let Some(d) = patch.scan_depth {
            if !(1..=6).contains(&d) {
                return Err(AppError::validation("scan_depth", "must be 1..6"));
            }
            s.scan_depth = d;
        }
        if let Some(v) = patch.stop_on_exit {
            s.stop_on_exit = v;
        }
        if let Some(m) = patch.max_running_services {
            if !(1..=500).contains(&m) {
                return Err(AppError::validation("max_running_services", "must be 1..500"));
            }
            s.max_running_services = m;
        }
        if let Some(h) = patch.default_health_check {
            h.validate()?;
            s.default_health_check = h;
        }
        if let Some(l) = patch.log_buffer_lines {
            if !(100..=100_000).contains(&l) {
                return Err(AppError::validation("log_buffer_lines", "must be 100..100000"));
            }
            s.log_buffer_lines = l;
        }
        if let Some(t) = patch.theme {
            s.theme = t;
        }
        Ok(s)
    }
}
