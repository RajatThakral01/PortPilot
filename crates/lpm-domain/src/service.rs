//! Service entity and its value objects.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::command::{render_placeholders, CommandSpec};
use crate::ids::{ProjectId, ServiceId};
use crate::path::RelativePath;
use crate::DomainError;

/// Role of a service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceKind {
    /// Browser-facing dev server.
    Frontend,
    /// API / server.
    Backend,
    /// Background worker without a port.
    Worker,
    /// Anything else.
    Other,
}

/// Detected or chosen framework.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum Framework {
    Vite,
    Nextjs,
    Cra,
    Angular,
    Express,
    Nestjs,
    NodeGeneric,
    Django,
    Fastapi,
    Flask,
    Rust,
    Go,
    SpringBoot,
    Rails,
    Laravel,
    Custom,
}

impl Framework {
    /// Ecosystem name used to pick runtime images and resolution rules.
    pub fn ecosystem(self) -> Ecosystem {
        use Framework::*;
        match self {
            Vite | Nextjs | Cra | Angular | Express | Nestjs | NodeGeneric => Ecosystem::Node,
            Django | Fastapi | Flask => Ecosystem::Python,
            Rust => Ecosystem::Rust,
            Go => Ecosystem::Go,
            SpringBoot => Ecosystem::Java,
            Rails => Ecosystem::Ruby,
            Laravel => Ecosystem::Php,
            Custom => Ecosystem::Other,
        }
    }

    /// Env var prefix the framework exposes to browser code, if any.
    pub fn public_env_prefix(self) -> Option<&'static str> {
        match self {
            Framework::Vite => Some("VITE_"),
            Framework::Nextjs => Some("NEXT_PUBLIC_"),
            Framework::Cra => Some("REACT_APP_"),
            _ => None,
        }
    }

    /// True if the framework cannot receive the API URL at runtime (needs a manual step).
    pub fn needs_manual_url_config(self) -> bool {
        matches!(self, Framework::Angular)
    }
}

/// Language ecosystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum Ecosystem {
    Node,
    Python,
    Rust,
    Go,
    Java,
    Ruby,
    Php,
    Other,
}

/// Package manager / build tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum PackageManager {
    Npm,
    Pnpm,
    Yarn,
    Bun,
    Pip,
    Poetry,
    Uv,
    Cargo,
    Go,
    Maven,
    Gradle,
    Bundler,
    Composer,
}

/// How the allocated port reaches the service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PortStrategy {
    /// Environment variable (e.g. `PORT`).
    Env {
        /// Variable name.
        var: String,
    },
    /// CLI flags appended to the command; `{port}`/`{host}` placeholders.
    Flag {
        /// Flag template.
        template: Vec<String>,
    },
    /// Both an env var and flags.
    EnvAndFlag {
        /// Variable name.
        var: String,
        /// Flag template.
        template: Vec<String>,
    },
    /// Service takes no port.
    None,
}

impl PortStrategy {
    /// Env var name carrying the port, if any.
    pub fn env_var(&self) -> Option<&str> {
        match self {
            PortStrategy::Env { var } | PortStrategy::EnvAndFlag { var, .. } => Some(var),
            _ => None,
        }
    }

    /// Flag template, if any.
    pub fn flags(&self) -> &[String] {
        match self {
            PortStrategy::Flag { template } | PortStrategy::EnvAndFlag { template, .. } => template,
            _ => &[],
        }
    }

    /// True if the service needs a port at all.
    pub fn uses_port(&self) -> bool {
        !matches!(self, PortStrategy::None)
    }
}

/// Health check probe type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthKind {
    /// TCP connect succeeds.
    Tcp,
    /// HTTP GET returns status < 500.
    Http,
    /// No probe: running as soon as spawned.
    None,
}

/// Readiness/liveness probe configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthCheck {
    /// Probe type.
    #[serde(rename = "type")]
    pub kind: HealthKind,
    /// HTTP path (http only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Seconds between liveness checks.
    #[serde(default = "default_interval")]
    pub interval_secs: u32,
    /// Per-check timeout.
    #[serde(default = "default_timeout")]
    pub timeout_secs: u32,
    /// Max seconds from spawn to ready.
    #[serde(default = "default_startup")]
    pub startup_timeout_secs: u32,
}

fn default_interval() -> u32 {
    5
}
fn default_timeout() -> u32 {
    2
}
fn default_startup() -> u32 {
    60
}

impl Default for HealthCheck {
    fn default() -> Self {
        Self {
            kind: HealthKind::Tcp,
            path: None,
            interval_secs: default_interval(),
            timeout_secs: default_timeout(),
            startup_timeout_secs: default_startup(),
        }
    }
}

impl HealthCheck {
    /// Validates bounds.
    pub fn validate(&self) -> Result<(), DomainError> {
        if !(1..=3600).contains(&self.interval_secs) {
            return Err(DomainError::validation(
                "health_check.interval_secs",
                "must be 1..3600",
            ));
        }
        if !(1..=300).contains(&self.timeout_secs) {
            return Err(DomainError::validation(
                "health_check.timeout_secs",
                "must be 1..300",
            ));
        }
        if !(1..=3600).contains(&self.startup_timeout_secs) {
            return Err(DomainError::validation(
                "health_check.startup_timeout_secs",
                "must be 1..3600",
            ));
        }
        if let Some(p) = &self.path {
            if !p.starts_with('/') || p.contains(['\r', '\n', ' ']) {
                return Err(DomainError::validation(
                    "health_check.path",
                    "must start with '/' and have no spaces",
                ));
            }
        }
        Ok(())
    }
}

/// What to do when a service exits unexpectedly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RestartPolicy {
    /// Stay crashed.
    #[default]
    Never,
    /// Restart with exponential backoff.
    OnFailure {
        /// Maximum restart attempts.
        max_retries: u32,
        /// Initial backoff in ms (doubles per attempt).
        backoff_ms: u64,
    },
}

/// User-provided environment variable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvOverride {
    /// Variable name.
    pub key: String,
    /// Value.
    pub value: String,
    /// When true, wins over LPM computed variables.
    #[serde(default)]
    pub force: bool,
}

/// Opt-in env file sync target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvFileSync {
    /// File relative to the service working dir.
    pub file: RelativePath,
}

/// A runnable unit with one port.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Service {
    /// Identifier.
    pub id: ServiceId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Slug name unique within the project (`[a-z0-9-]`).
    pub name: String,
    /// Role.
    pub kind: ServiceKind,
    /// Framework.
    pub framework: Framework,
    /// Working directory relative to the project root.
    pub working_dir: RelativePath,
    /// Start command.
    pub command: CommandSpec,
    /// Dependency install command (Docker mode).
    pub install_command: Option<CommandSpec>,
    /// Package manager.
    pub package_manager: Option<PackageManager>,
    /// Port injection strategy.
    pub port_strategy: PortStrategy,
    /// Framework default port.
    pub default_port: Option<u16>,
    /// User pinned port.
    pub preferred_port: Option<u16>,
    /// Probe configuration.
    pub health_check: HealthCheck,
    /// Restart policy.
    pub restart_policy: RestartPolicy,
    /// User env overrides.
    pub env: Vec<EnvOverride>,
    /// Services that must be running first.
    pub depends_on: Vec<ServiceId>,
    /// Opt-in env file sync.
    pub env_file_sync: Option<EnvFileSync>,
    /// Docker image override.
    pub docker_image: Option<String>,
    /// Start with the project automatically.
    pub auto_start: bool,
    /// Critical service: "Stop all" leaves it running unless explicitly included.
    #[serde(default)]
    pub protected: bool,
    /// Set once a user edits the service; scans then leave it alone.
    pub user_modified: bool,
    /// Last scan did not find the service any more.
    pub missing: bool,
    /// Detection confidence 0..1.
    pub confidence: f32,
    /// Display/start ordering tiebreaker.
    pub sort_order: i32,
    /// Creation time.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// Last update time.
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

impl Service {
    /// Builds the concrete command for a given port and bind host:
    /// placeholders rendered in the base command, then flag template appended.
    pub fn launch_command(&self, port: u16, host: &str) -> CommandSpec {
        let base = self.command.render(port, host);
        let flags = self
            .port_strategy
            .flags()
            .iter()
            .map(|f| render_placeholders(f, port, host));
        base.with_args(flags)
    }

    /// Validates every user-editable field.
    pub fn validate(&self) -> Result<(), DomainError> {
        validate_slug(&self.name)?;
        self.command.validate("command")?;
        if let Some(c) = &self.install_command {
            c.validate("install_command")?;
        }
        if let Some(p) = self.preferred_port {
            crate::port::Port::new(p as u32)
                .map_err(|e| DomainError::validation("preferred_port", e.to_string()))?;
        }
        self.health_check.validate()?;
        match &self.port_strategy {
            PortStrategy::Env { var } | PortStrategy::EnvAndFlag { var, .. } => {
                validate_env_key(var, "port_strategy.var")?
            }
            _ => {}
        }
        for o in &self.env {
            validate_env_key(&o.key, "env")?;
            if o.value.contains('\0') {
                return Err(DomainError::validation("env", "value must not contain NUL"));
            }
        }
        if self.depends_on.contains(&self.id) {
            return Err(DomainError::validation(
                "depends_on",
                "service cannot depend on itself",
            ));
        }
        if let RestartPolicy::OnFailure {
            max_retries,
            backoff_ms,
        } = self.restart_policy
        {
            if max_retries > 20 || backoff_ms > 600_000 {
                return Err(DomainError::validation(
                    "restart_policy",
                    "max_retries <= 20 and backoff_ms <= 600000",
                ));
            }
        }
        if let Some(img) = &self.docker_image {
            if img.trim().is_empty() || img.contains(char::is_whitespace) {
                return Err(DomainError::validation("docker_image", "invalid image reference"));
            }
        }
        Ok(())
    }
}

/// Validates a service slug: 1..50 chars of `[a-z0-9-]`.
pub fn validate_slug(name: &str) -> Result<(), DomainError> {
    if name.is_empty() || name.len() > 50 {
        return Err(DomainError::validation("name", "must be 1..50 characters"));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(DomainError::validation("name", "only a-z, 0-9 and '-' allowed"));
    }
    Ok(())
}

/// Validates an environment variable name (`[A-Za-z_][A-Za-z0-9_]*`, ≤128).
pub fn validate_env_key(key: &str, field: &str) -> Result<(), DomainError> {
    let mut chars = key.chars();
    let ok_first = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    if !ok_first || key.len() > 128 || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(DomainError::validation(
            field,
            format!("invalid environment variable name '{key}'"),
        ));
    }
    Ok(())
}

/// Turns arbitrary text into a service slug (`[a-z0-9-]`, max 50).
pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    let mut res: String = trimmed.chars().take(50).collect();
    if res.is_empty() {
        res = "app".into();
    }
    res
}
