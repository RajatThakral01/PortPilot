//! Folder picker (browse + locate a folder chosen in the browser's own dialog)
//! and "run a folder" (register if needed, then start).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lpm_domain::command::CommandSpec;
use lpm_domain::ids::{ProjectId, ServiceId};
use lpm_domain::path::is_within;
use lpm_domain::service::ServiceKind;
use serde::{Deserialize, Serialize};

use crate::core::Core;
use crate::error::{AppError, AppResult, ErrorKind};
use crate::ports::{FolderEntry, FolderHint, Place};
use crate::usecases::{RegisterProjectInput, ServiceInput, ServicePatch};
use crate::views::ProjectView;

/// How long a folder lookup may search the disk.
pub const FIND_BUDGET: Duration = Duration::from_secs(6);

/// Name of the service that runs a command the user typed.
pub const COMMAND_SERVICE: &str = "app";

/// `POST /runner/folder` body.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunFolder {
    /// Absolute folder path.
    pub path: String,
    /// Command line to run instead of the detected services.
    #[serde(default)]
    pub command: Option<String>,
    /// Port the command listens on (pinned).
    #[serde(default)]
    pub port: Option<u16>,
}

/// Error for a folder with nothing to run and no command given.
pub fn no_run_command(root: &Path) -> AppError {
    AppError::new(
        ErrorKind::ValidationError,
        format!(
            "PortPilot can't tell how to start {}; type the command that runs it",
            root.display()
        ),
    )
    .with_details(serde_json::json!({
        "no_run_command": true,
        "fields": { "command": "type the command that starts the app" }
    }))
}

/// Adds `service_id` to a PORT_IN_USE error's details.
fn with_service(mut e: AppError, id: ServiceId) -> AppError {
    if e.kind == ErrorKind::PortInUse {
        if let Some(d) = e.details.as_object_mut() {
            d.insert("service_id".into(), serde_json::json!(id));
        }
    }
    e
}

const SEPARATORS: [char; 2] = ['/', '\\'];

/// `GET /fs/folders` body.
#[derive(Debug, Clone, Serialize)]
pub struct FolderListing {
    /// Folder being listed (`None` = start page with places only).
    pub path: Option<PathBuf>,
    /// Parent folder, if the caller may go up.
    pub parent: Option<PathBuf>,
    /// Sub-folders.
    pub entries: Vec<FolderEntry>,
    /// Starting points.
    pub places: Vec<Place>,
    /// Browsing is limited to workspace folders.
    pub restricted: bool,
}

/// `POST /fs/resolve` body.
#[derive(Debug, Clone, Serialize)]
pub struct FolderMatches {
    /// Absolute paths of matching folders (best first).
    pub matches: Vec<PathBuf>,
}

fn place(p: &Path) -> Place {
    Place {
        label: p.display().to_string(),
        path: p.to_path_buf(),
    }
}

impl Core {
    /// Folders that may be browsed: `None` = anywhere (native mode); Docker
    /// mode is limited to the mounted workspace roots.
    fn folder_bases(&self) -> Option<Vec<PathBuf>> {
        self.opts.allowed_roots.clone()
    }

    async fn workspace_places(&self) -> AppResult<Vec<Place>> {
        Ok(self
            .p
            .settings
            .list_roots()
            .await?
            .iter()
            .map(|r| Place {
                label: format!("Workspace: {}", r.path.display()),
                path: r.path.clone(),
            })
            .collect())
    }

    /// Lists sub-folders of `path` (or just the starting places).
    pub async fn browse_folders(&self, path: Option<String>) -> AppResult<FolderListing> {
        let bases = self.folder_bases();
        let places = match &bases {
            None => {
                let mut p = self.workspace_places().await?;
                p.extend(self.p.folders.places().await);
                p
            }
            Some(b) => b.iter().map(|p| place(p)).collect(),
        };
        let restricted = bases.is_some();
        let Some(raw) = path.map(|p| p.trim().to_string()).filter(|p| !p.is_empty()) else {
            return Ok(FolderListing {
                path: None,
                parent: None,
                entries: vec![],
                places,
                restricted,
            });
        };
        let raw = Path::new(&raw);
        if !raw.is_absolute() {
            return Err(AppError::validation("path", "must be an absolute path"));
        }
        let dir = self.p.detector.canonicalize_dir(raw).await?;
        let allowed = |p: &Path| {
            bases
                .as_ref()
                .is_none_or(|b| b.iter().any(|base| is_within(base, p)))
        };
        if !allowed(&dir) {
            return Err(AppError::new(
                ErrorKind::PathNotAllowed,
                "you can only browse inside the workspace folders",
            ));
        }
        let parent = dir.parent().filter(|p| allowed(p)).map(Path::to_path_buf);
        let entries = self.p.folders.list(&dir).await?;
        Ok(FolderListing {
            path: Some(dir),
            parent,
            entries,
            places,
            restricted,
        })
    }

    /// Finds the folder the user picked in the browser's own folder dialog.
    pub async fn resolve_folder(&self, mut hint: FolderHint) -> AppResult<FolderMatches> {
        hint.name = hint.name.trim().to_string();
        if hint.name.is_empty() || hint.name.contains(SEPARATORS) || hint.name == ".." {
            return Err(AppError::validation("name", "must be a folder name"));
        }
        hint.entries.retain(|e| !e.is_empty() && !e.contains(SEPARATORS));
        hint.entries.truncate(200);
        let roots: Vec<PathBuf> = match self.folder_bases() {
            Some(b) => b,
            None => {
                let mut r: Vec<PathBuf> = self
                    .workspace_places()
                    .await?
                    .into_iter()
                    .map(|p| p.path)
                    .collect();
                r.extend(self.p.folders.places().await.into_iter().map(|p| p.path));
                r
            }
        };
        let mut matches = self.p.folders.find(&hint, &roots, FIND_BUDGET).await;
        matches.retain(|m| self.check_path_allowed(m).is_ok());
        matches.dedup();
        Ok(FolderMatches { matches })
    }

    /// "Run a folder": registers the folder as a project if needed, then starts it.
    ///
    /// With `run.command` the folder runs that command (saved as the project's
    /// `app` service, so later starts reuse it), even when PortPilot detects nothing.
    /// `run.port` pins the port the command listens on. Without a command and
    /// with nothing runnable, fails with `VALIDATION_ERROR` and
    /// `details.no_run_command = true` so the UI can ask for one.
    pub async fn run_folder(self: &Arc<Self>, run: RunFolder) -> AppResult<ProjectView> {
        let raw = run.path.trim();
        if raw.is_empty() || !Path::new(raw).is_absolute() {
            return Err(AppError::validation("path", "must be an absolute path"));
        }
        let command = match run.command.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
            Some(line) => Some(CommandSpec::parse_line(line)?),
            None => None,
        };
        let root = self.p.detector.canonicalize_dir(Path::new(raw)).await?;
        let id = match self.p.projects.find_by_path(&root).await? {
            Some(p) => p.id,
            None => {
                self.register_project(RegisterProjectInput {
                    root_path: root.display().to_string(),
                    name: None,
                    allow_empty: command.is_some(),
                })
                .await?
                .id
            }
        };
        match command {
            Some(cmd) => {
                let sid = self.upsert_command_service(id, cmd, run.port).await?;
                // A running `app` is restarted by the update itself.
                if !self.sup.info(sid).state.is_active() {
                    self.start_service(sid).await?;
                }
            }
            None => {
                let project = self.load_project(id).await?;
                if project.services.iter().all(|s| s.missing) {
                    return Err(no_run_command(&root));
                }
                self.start_project(id).await?;
            }
        }
        self.get_project(id).await
    }

    /// Creates or updates the project's `app` service to run `cmd`, and pins
    /// `port` (PORT_IN_USE with the holder's port and the service id if busy).
    async fn upsert_command_service(
        self: &Arc<Self>,
        project_id: ProjectId,
        cmd: CommandSpec,
        port: Option<u16>,
    ) -> AppResult<ServiceId> {
        let existing = self
            .p
            .services
            .list_by_project(project_id)
            .await?
            .into_iter()
            .find(|s| s.name == COMMAND_SERVICE);
        let id = match existing {
            Some(s) => {
                // A port can only be pinned while the service is stopped. Check
                // the port first, so a busy port leaves the running service
                // alone; then stop it (`run_folder` starts it again).
                if let Some(p) = port {
                    let info = self.sup.info(s.id);
                    if info.state.is_active() && info.port != Some(p) {
                        self.check_port_for(s.id, p)
                            .await
                            .map_err(|e| with_service(e, s.id))?;
                        self.stop_service(s.id, true, false).await?;
                    }
                }
                let patch = ServicePatch {
                    command: Some(cmd),
                    preferred_port: Some(None),
                    ..ServicePatch::default()
                };
                self.update_service(s.id, patch, true).await?.service.id
            }
            None => {
                self.create_service(
                    project_id,
                    ServiceInput {
                        name: COMMAND_SERVICE.into(),
                        kind: ServiceKind::Other,
                        command: cmd,
                        framework: None,
                        working_dir: None,
                        install_command: None,
                        package_manager: None,
                        port_strategy: None,
                        default_port: None,
                        preferred_port: None,
                        health_check: None,
                        restart_policy: None,
                        env: None,
                        depends_on: None,
                        env_file_sync: None,
                        docker_image: None,
                        auto_start: None,
                        protected: None,
                    },
                )
                .await?
                .service
                .id
            }
        };
        if let Some(p) = port {
            self.pin_port(id, p).await.map_err(|e| with_service(e, id))?;
        }
        Ok(id)
    }
}
