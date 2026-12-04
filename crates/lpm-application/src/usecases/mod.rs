//! Use cases, implemented as methods on [`crate::Core`] grouped by area.

pub mod config_sync;
pub mod folders;
pub mod kill;
pub mod lifecycle;
pub mod links;
pub mod listeners;
pub mod logs;
pub mod ports;
pub mod projects;
pub mod scan;
pub mod services;
pub mod settings;

use lpm_domain::command::CommandSpec;
use lpm_domain::ids::ServiceId;
use lpm_domain::link::LinkStatus;
use lpm_domain::service::{
    EnvFileSync, EnvOverride, Framework, HealthCheck, PackageManager, PortStrategy, RestartPolicy,
    ServiceKind,
};
use serde::{Deserialize, Deserializer};

/// Distinguishes "field absent" (None) from "set to null" (Some(None)).
fn double_option<'de, T, D>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// `POST /projects` body.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterProjectInput {
    /// Absolute path.
    pub root_path: String,
    /// Optional display name.
    pub name: Option<String>,
    /// Create even when nothing is detected.
    #[serde(default)]
    pub allow_empty: bool,
}

/// `PATCH /projects/{id}` body.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectPatch {
    /// New name.
    pub name: Option<String>,
    /// New tags.
    pub tags: Option<Vec<String>>,
}

/// `POST /projects/{id}/services` body.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceInput {
    /// Slug.
    pub name: String,
    /// Kind.
    pub kind: ServiceKind,
    /// Command.
    pub command: CommandSpec,
    /// Framework (default custom).
    pub framework: Option<Framework>,
    /// Working dir (default root).
    pub working_dir: Option<String>,
    /// Install command.
    pub install_command: Option<CommandSpec>,
    /// Package manager.
    pub package_manager: Option<PackageManager>,
    /// Port strategy (default env PORT).
    pub port_strategy: Option<PortStrategy>,
    /// Default port.
    pub default_port: Option<u16>,
    /// Pinned port.
    pub preferred_port: Option<u16>,
    /// Probe.
    pub health_check: Option<HealthCheck>,
    /// Restart policy.
    pub restart_policy: Option<RestartPolicy>,
    /// Env overrides.
    pub env: Option<Vec<EnvOverride>>,
    /// Dependencies.
    pub depends_on: Option<Vec<ServiceId>>,
    /// Env file sync.
    pub env_file_sync: Option<EnvFileSync>,
    /// Docker image.
    pub docker_image: Option<String>,
    /// Auto start.
    pub auto_start: Option<bool>,
    /// Protected from "Stop all".
    pub protected: Option<bool>,
}

/// `PATCH /services/{id}` body (absent = unchanged, null = clear).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(missing_docs)]
pub struct ServicePatch {
    pub name: Option<String>,
    pub kind: Option<ServiceKind>,
    pub framework: Option<Framework>,
    pub working_dir: Option<String>,
    pub command: Option<CommandSpec>,
    #[serde(default, deserialize_with = "double_option")]
    pub install_command: Option<Option<CommandSpec>>,
    #[serde(default, deserialize_with = "double_option")]
    pub package_manager: Option<Option<PackageManager>>,
    pub port_strategy: Option<PortStrategy>,
    #[serde(default, deserialize_with = "double_option")]
    pub preferred_port: Option<Option<u16>>,
    pub health_check: Option<HealthCheck>,
    pub restart_policy: Option<RestartPolicy>,
    pub env: Option<Vec<EnvOverride>>,
    pub depends_on: Option<Vec<ServiceId>>,
    #[serde(default, deserialize_with = "double_option")]
    pub env_file_sync: Option<Option<EnvFileSync>>,
    #[serde(default, deserialize_with = "double_option")]
    pub docker_image: Option<Option<String>>,
    pub auto_start: Option<bool>,
    pub protected: Option<bool>,
    pub sort_order: Option<i32>,
}

impl ServicePatch {
    /// True if the patch changes how the process is launched.
    pub fn affects_launch(&self) -> bool {
        self.working_dir.is_some()
            || self.command.is_some()
            || self.install_command.is_some()
            || self.port_strategy.is_some()
            || self.preferred_port.is_some()
            || self.env.is_some()
            || self.docker_image.is_some()
            || self.framework.is_some()
    }
}

/// `POST /projects/{id}/links` body.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkInput {
    /// Consumer.
    pub consumer_service_id: ServiceId,
    /// Provider.
    pub provider_service_id: ServiceId,
    /// Env var.
    pub env_var: String,
    /// Template.
    pub url_template: Option<String>,
}

/// `PATCH /links/{id}` body.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkPatch {
    /// Status.
    pub status: Option<LinkStatus>,
    /// Env var.
    pub env_var: Option<String>,
    /// Template.
    pub url_template: Option<String>,
}
