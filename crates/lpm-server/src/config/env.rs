//! The ONLY place environment variables are read. Everything else receives
//! an immutable [`Config`].
#![allow(clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::time::Duration;

use lpm_domain::port::PortRange;

/// Which runtime adapter to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeMode {
    /// Host processes.
    Native,
    /// Docker containers.
    Docker,
}

/// Log output format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    /// Human readable.
    Pretty,
    /// JSON lines.
    Json,
}

/// Port the PortPilot service prefers when `LPM_PORT` is not set.
pub const DEFAULT_PORT: u16 = 7878;

/// Validated server configuration.
#[derive(Debug, Clone)]
pub struct Config {
    /// Bind address.
    pub host: IpAddr,
    /// Preferred bind port.
    pub port: u16,
    /// `LPM_PORT` was set: use exactly that port (no fallback). Docker mode
    /// publishes this port, so it must not move.
    pub port_explicit: bool,
    /// Extra accepted `Host` headers (`LPM_ALLOWED_HOSTS`). Only needed when
    /// the browser reaches PortPilot on another host:port than it binds, e.g.
    /// Docker publishing the container's port on the host's 127.0.0.1.
    pub allowed_hosts: Vec<String>,
    /// Runtime adapter.
    pub runtime: RuntimeMode,
    /// Data directory.
    pub data_dir: PathBuf,
    /// sqlx database URL.
    pub database_url: String,
    /// Roots seeded on first start.
    pub workspace_roots: Vec<PathBuf>,
    /// Host path of the mounted workspace (Docker mode).
    pub host_workspace_path: Option<String>,
    /// Mount point inside the container (Docker mode).
    pub container_workspace_path: PathBuf,
    /// Default allocation range.
    pub port_range: PortRange,
    /// Default scan depth.
    pub scan_depth: u8,
    /// Default stop-on-exit.
    pub stop_on_exit: bool,
    /// Default max running services.
    pub max_running_services: u16,
    /// Grace period on stop.
    pub stop_grace: Duration,
    /// Default readiness timeout.
    pub startup_timeout_secs: u32,
    /// Default liveness interval.
    pub health_interval_secs: u32,
    /// In-memory log lines per service.
    pub log_buffer_lines: u32,
    /// Log file rotation size.
    pub log_file_max_bytes: u64,
    /// Rotated files kept.
    pub log_file_keep: u32,
    /// LPM's own log filter.
    pub log_level: String,
    /// LPM's own log format.
    pub log_format: LogFormat,
    /// Token override (never logged).
    pub api_token: Option<String>,
    /// UI directory.
    pub web_dir: Option<PathBuf>,
    /// Dev CORS origin.
    pub dev_cors_origin: Option<String>,
    /// Docker endpoint.
    pub docker_host: Option<String>,
    /// Docker network for services.
    pub docker_network: String,
    /// Image overrides per ecosystem (`node`, `python`, …).
    pub docker_images: BTreeMap<String, String>,
    /// Host env vars passed to native services.
    pub env_passthrough: BTreeMap<String, String>,
    /// The user's home folder (folder picker start page).
    pub home_dir: Option<PathBuf>,
}

/// Invalid configuration.
#[derive(Debug, thiserror::Error)]
#[error("invalid configuration: {0}")]
pub struct ConfigError(pub String);

/// Default passthrough allowlist.
pub const DEFAULT_PASSTHROUGH: &[&str] = &[
    "PATH",
    "Path",
    "PATHEXT",
    "HOME",
    "USER",
    "USERNAME",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "CommonProgramFiles",
    "SYSTEMROOT",
    "SystemRoot",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "TEMP",
    "TMP",
    "TMPDIR",
    "LANG",
    "LC_ALL",
    "SHELL",
    "TERM",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "OS",
    "NVM_DIR",
    "NVM_HOME",
    "NVM_SYMLINK",
    "FNM_DIR",
    "FNM_MULTISHELL_PATH",
    "VOLTA_HOME",
    "PNPM_HOME",
    "PYENV_ROOT",
    "PYENV",
    "CONDA_PREFIX",
    "VIRTUAL_ENV",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "GOPATH",
    "GOROOT",
    "GOCACHE",
    "JAVA_HOME",
    "MAVEN_HOME",
    "GRADLE_HOME",
    "GEM_HOME",
    "GEM_PATH",
    "RBENV_ROOT",
    "COMPOSER_HOME",
    "SSL_CERT_FILE",
    "NODE_EXTRA_CA_CERTS",
];

fn parse<T: std::str::FromStr>(name: &str, v: Option<String>, default: T) -> Result<T, ConfigError> {
    match v.filter(|s| !s.trim().is_empty()) {
        None => Ok(default),
        Some(s) => s
            .trim()
            .parse()
            .map_err(|_| ConfigError(format!("{name}={s} is not valid"))),
    }
}

fn parse_bool(name: &str, v: Option<String>, default: bool) -> Result<bool, ConfigError> {
    match v.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()) {
        None => Ok(default),
        Some(s) if ["1", "true", "yes", "on"].contains(&s.as_str()) => Ok(true),
        Some(s) if ["0", "false", "no", "off"].contains(&s.as_str()) => Ok(false),
        Some(s) => Err(ConfigError(format!("{name}={s} is not a boolean"))),
    }
}

fn default_data_dir(get: &dyn Fn(&str) -> Option<String>, docker: bool) -> PathBuf {
    if docker {
        return PathBuf::from("/data");
    }
    if cfg!(windows) {
        if let Some(a) = get("APPDATA") {
            return PathBuf::from(a).join("lpm");
        }
    } else if cfg!(target_os = "macos") {
        if let Some(h) = get("HOME") {
            return PathBuf::from(h).join("Library/Application Support/lpm");
        }
    } else {
        if let Some(x) = get("XDG_DATA_HOME") {
            return PathBuf::from(x).join("lpm");
        }
        if let Some(h) = get("HOME") {
            return PathBuf::from(h).join(".local/share/lpm");
        }
    }
    PathBuf::from(".lpm-data")
}

impl Config {
    /// Reads the process environment (and a `.env` file in native mode).
    pub fn from_env() -> Result<Self, ConfigError> {
        let _ = dotenvy::dotenv();
        Self::from_lookup(&|k| std::env::var(k).ok(), &|| std::env::vars().collect())
    }

    /// Builds a config from a lookup function (testable).
    pub fn from_lookup(
        get: &dyn Fn(&str) -> Option<String>,
        all: &dyn Fn() -> Vec<(String, String)>,
    ) -> Result<Self, ConfigError> {
        let runtime = match get("LPM_RUNTIME").map(|s| s.trim().to_lowercase()).as_deref() {
            None | Some("") | Some("native") => RuntimeMode::Native,
            Some("docker") => RuntimeMode::Docker,
            Some(o) => return Err(ConfigError(format!("LPM_RUNTIME={o} must be native or docker"))),
        };
        let docker = runtime == RuntimeMode::Docker;
        // PortPilot is a single-user tool for this machine and only listens on
        // loopback. Docker mode is the exception: the server must bind 0.0.0.0
        // *inside* the container so the published port reaches it (compose
        // publishes it on the host's 127.0.0.1 only), so it defaults to allowed
        // there. Elsewhere LPM_ALLOW_NON_LOOPBACK must be set explicitly.
        let allow_non_loopback = parse_bool("LPM_ALLOW_NON_LOOPBACK", get("LPM_ALLOW_NON_LOOPBACK"), docker)?;
        let default_host = if docker { "0.0.0.0" } else { "127.0.0.1" };
        let host: IpAddr = parse("LPM_HOST", get("LPM_HOST"), default_host.parse().expect("ip"))?;
        if !host.is_loopback() && !allow_non_loopback {
            return Err(ConfigError(format!(
                "LPM_HOST={host} is not loopback; PortPilot only serves this machine \
                 (LPM_ALLOW_NON_LOOPBACK=true is for Docker mode: bind inside the container, publish on 127.0.0.1)"
            )));
        }
        let port_explicit = get("LPM_PORT").is_some_and(|v| !v.trim().is_empty());
        let port: u16 = parse("LPM_PORT", get("LPM_PORT"), DEFAULT_PORT)?;
        if port == 0 {
            return Err(ConfigError("LPM_PORT must not be 0".into()));
        }
        let start: u32 = parse("LPM_PORT_RANGE_START", get("LPM_PORT_RANGE_START"), 3100)?;
        let end: u32 = parse("LPM_PORT_RANGE_END", get("LPM_PORT_RANGE_END"), 3999)?;
        let port_range = PortRange::new(start, end).map_err(|e| ConfigError(e.to_string()))?;
        let data_dir = get("LPM_DATA_DIR")
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| default_data_dir(get, docker));
        let database_url = get("LPM_DATABASE_URL")
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| {
                format!("sqlite://{}?mode=rwc", data_dir.join("lpm.db").display()).replace('\\', "/")
            });
        let sep = if cfg!(windows) && !docker { ';' } else { ':' };
        let default_roots = if docker {
            "/workspace".to_string()
        } else {
            String::new()
        };
        let workspace_roots = get("LPM_WORKSPACE_ROOTS")
            .unwrap_or(default_roots)
            .split(sep)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .collect();
        let host_workspace_path = get("LPM_HOST_WORKSPACE_PATH").filter(|s| !s.trim().is_empty());
        if docker && host_workspace_path.is_none() {
            return Err(ConfigError(
                "LPM_HOST_WORKSPACE_PATH is required when LPM_RUNTIME=docker".into(),
            ));
        }
        let scan_depth: u8 = parse("LPM_SCAN_MAX_DEPTH", get("LPM_SCAN_MAX_DEPTH"), 3)?;
        if !(1..=6).contains(&scan_depth) {
            return Err(ConfigError("LPM_SCAN_MAX_DEPTH must be 1..6".into()));
        }
        let api_token = get("LPM_API_TOKEN").filter(|s| !s.is_empty());
        if api_token.as_ref().is_some_and(|t| t.len() < 32) {
            return Err(ConfigError("LPM_API_TOKEN must be at least 32 characters".into()));
        }
        let log_format = match get("LPM_LOG_FORMAT").map(|s| s.to_lowercase()).as_deref() {
            Some("json") => LogFormat::Json,
            Some("pretty") => LogFormat::Pretty,
            None | Some("") => {
                if docker {
                    LogFormat::Json
                } else {
                    LogFormat::Pretty
                }
            }
            Some(o) => return Err(ConfigError(format!("LPM_LOG_FORMAT={o} must be pretty or json"))),
        };
        let passthrough_names: Vec<String> = match get("LPM_ENV_PASSTHROUGH").filter(|s| !s.trim().is_empty())
        {
            Some(list) => list
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            None => DEFAULT_PASSTHROUGH.iter().map(|s| s.to_string()).collect(),
        };
        let env_passthrough = if docker {
            BTreeMap::new()
        } else {
            all()
                .into_iter()
                .filter(|(k, _)| passthrough_names.iter().any(|n| n.eq_ignore_ascii_case(k)))
                .collect()
        };
        let docker_images = all()
            .into_iter()
            .filter_map(|(k, v)| k.strip_prefix("LPM_DOCKER_IMAGE_").map(|e| (e.to_lowercase(), v)))
            .filter(|(_, v)| !v.trim().is_empty())
            .collect();
        let dev_cors_origin = if cfg!(debug_assertions) {
            get("LPM_DEV_CORS_ORIGIN").filter(|s| !s.is_empty())
        } else {
            None
        };
        Ok(Self {
            host,
            port,
            port_explicit,
            allowed_hosts: get("LPM_ALLOWED_HOSTS")
                .unwrap_or_default()
                .split(',')
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty())
                .collect(),
            runtime,
            data_dir,
            database_url,
            workspace_roots,
            host_workspace_path,
            container_workspace_path: PathBuf::from(
                get("LPM_CONTAINER_WORKSPACE_PATH").unwrap_or_else(|| "/workspace".into()),
            ),
            port_range,
            scan_depth,
            stop_on_exit: parse_bool("LPM_STOP_ON_EXIT", get("LPM_STOP_ON_EXIT"), true)?,
            max_running_services: parse("LPM_MAX_RUNNING_SERVICES", get("LPM_MAX_RUNNING_SERVICES"), 20)?,
            stop_grace: Duration::from_secs(parse("LPM_STOP_GRACE_SECS", get("LPM_STOP_GRACE_SECS"), 10u64)?),
            startup_timeout_secs: parse(
                "LPM_STARTUP_TIMEOUT_SECS",
                get("LPM_STARTUP_TIMEOUT_SECS"),
                if docker { 120 } else { 60 },
            )?,
            health_interval_secs: parse("LPM_HEALTH_INTERVAL_SECS", get("LPM_HEALTH_INTERVAL_SECS"), 5)?,
            log_buffer_lines: parse("LPM_LOG_BUFFER_LINES", get("LPM_LOG_BUFFER_LINES"), 2000)?,
            log_file_max_bytes: parse(
                "LPM_LOG_FILE_MAX_BYTES",
                get("LPM_LOG_FILE_MAX_BYTES"),
                5 * 1024 * 1024,
            )?,
            log_file_keep: parse("LPM_LOG_FILE_KEEP", get("LPM_LOG_FILE_KEEP"), 3)?,
            log_level: get("LPM_LOG_LEVEL").filter(|s| !s.is_empty()).unwrap_or_else(|| {
                if docker {
                    "info".into()
                } else {
                    "info,lpm=debug".into()
                }
            }),
            log_format,
            api_token,
            web_dir: get("LPM_WEB_DIR").filter(|s| !s.is_empty()).map(PathBuf::from),
            dev_cors_origin,
            docker_host: get("LPM_DOCKER_HOST").filter(|s| !s.is_empty()),
            docker_network: get("LPM_DOCKER_NETWORK")
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "lpm-net".into()),
            docker_images,
            env_passthrough,
            home_dir: if docker {
                None
            } else {
                get(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
            },
        })
    }
}
