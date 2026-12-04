//! Port traits (driven side of the hexagon). Adapters implement these.

pub mod config_writer;
pub mod detector;
pub mod events;
pub mod folders;
pub mod health;
pub mod killer;
pub mod listeners;
pub mod logs;
pub mod port_probe;
pub mod port_registry;
pub mod repositories;
pub mod runtime;

pub use config_writer::{AppliedWrite, ConfigChange, ConfigFileWriter};
pub use detector::{DetectedLink, DetectedProject, DetectedService, ProjectDetector};
pub use events::EventPublisher;
pub use folders::{FolderBrowser, FolderEntry, FolderHint, Place};
pub use health::{HealthChecker, HealthResult};
pub use killer::{KilledProcess, ProcessKiller};
pub use listeners::{HostListener, ListenerScanner};
pub use logs::LogStore;
pub use port_probe::{PortProbe, ProbeResult};
pub use port_registry::PortRegistry;
pub use repositories::{
    ConfigChangeRepository, LinkRepository, ProjectRepository, RunRepository, ServiceRepository,
    SettingsRepository,
};
pub use runtime::{
    OutputLine, ProcessExit, ResourceUsage, RunHandle, RuntimeError, ServiceLaunch, ServiceRuntime,
    StartedProcess,
};
