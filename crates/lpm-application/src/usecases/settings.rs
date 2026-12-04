//! Settings and workspace roots.

use std::path::{Path, PathBuf};

use lpm_domain::ids::WorkspaceRootId;
use lpm_domain::project::WorkspaceRoot;

use crate::core::Core;
use crate::error::{AppError, AppResult};
use crate::settings::SettingsPatch;
use crate::views::SettingsView;

impl Core {
    /// Settings + roots + runtime.
    pub async fn get_settings(&self) -> AppResult<SettingsView> {
        Ok(SettingsView {
            settings: self.settings(),
            workspace_roots: self.p.settings.list_roots().await?,
            runtime: self.runtime_kind(),
        })
    }

    /// Validates, persists and applies a settings patch.
    pub async fn update_settings(&self, patch: SettingsPatch) -> AppResult<SettingsView> {
        let new = self.settings().apply(patch)?;
        self.p.settings.store(&new).await?;
        self.p.logs.set_capacity(new.log_buffer_lines as usize);
        self.set_settings(new);
        self.get_settings().await
    }

    /// Adds a workspace root (absolute, existing directory, allowed).
    pub async fn add_workspace_root(&self, path: &str) -> AppResult<WorkspaceRoot> {
        let p = Path::new(path.trim());
        if !p.is_absolute() {
            return Err(AppError::validation("path", "must be an absolute path"));
        }
        let canonical = self.p.detector.canonicalize_dir(p).await?;
        self.check_path_allowed(&canonical)?;
        let root = WorkspaceRoot {
            id: WorkspaceRootId::new(),
            path: canonical,
        };
        self.p.settings.add_root(&root).await?;
        Ok(root)
    }

    /// Removes a workspace root.
    pub async fn remove_workspace_root(&self, id: WorkspaceRootId) -> AppResult<()> {
        if !self.p.settings.remove_root(id).await? {
            return Err(AppError::not_found("workspace root", id));
        }
        Ok(())
    }

    /// Seeds roots from configuration on first start (only when none exist).
    pub async fn seed_workspace_roots(&self, paths: &[PathBuf]) -> AppResult<usize> {
        if !self.p.settings.list_roots().await?.is_empty() {
            return Ok(0);
        }
        let mut n = 0;
        for p in paths {
            match self.add_workspace_root(&p.to_string_lossy()).await {
                Ok(_) => n += 1,
                Err(e) => tracing::warn!(path = %p.display(), error = %e, "cannot seed workspace root"),
            }
        }
        Ok(n)
    }
}
