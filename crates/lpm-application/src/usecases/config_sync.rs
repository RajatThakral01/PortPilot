//! Computed env view and opt-in env-file sync.

use std::path::PathBuf;

use lpm_domain::env::{is_secret_key, render_managed_block, EnvMap};
use lpm_domain::ids::{ConfigChangeId, ServiceId};
use lpm_domain::path::RelativePath;
use lpm_domain::project::Project;
use lpm_domain::service::Service;

use crate::core::Core;
use crate::error::{AppError, AppResult};
use crate::ports::ConfigChange;
use crate::views::{ConfigPreview, EnvEntry, EnvSource, EnvView};

/// Default env file for sync.
pub const DEFAULT_SYNC_FILE: &str = ".env.local";

fn mask(key: &str, value: &str) -> String {
    if is_secret_key(key) {
        "••••••".into()
    } else {
        value.to_string()
    }
}

impl Core {
    /// Env vars LPM computes for a service (without host passthrough).
    pub async fn service_env(&self, id: ServiceId) -> AppResult<EnvView> {
        let s = self.load_service(id).await?;
        let port = self.ensure_allocation(&s).await?;
        let c = self.computed_env(&s, port).await?;
        let mut computed: Vec<EnvEntry> = Vec::new();
        for (k, v) in &c.lpm {
            computed.push(EnvEntry {
                key: k.clone(),
                value: mask(k, v),
                source: EnvSource::Lpm,
            });
        }
        for (k, v) in &c.links {
            computed.push(EnvEntry {
                key: k.clone(),
                value: mask(k, v),
                source: EnvSource::Link,
            });
        }
        for o in &s.env {
            if !o.force && (c.lpm.contains_key(&o.key) || c.links.contains_key(&o.key)) {
                continue;
            }
            computed.retain(|e| e.key != o.key);
            computed.push(EnvEntry {
                key: o.key.clone(),
                value: mask(&o.key, &o.value),
                source: EnvSource::Override,
            });
        }
        computed.sort_by(|a, b| a.key.cmp(&b.key));
        Ok(EnvView { computed })
    }

    /// Resolves the env file to sync; only `.env*` files inside the service dir.
    fn sync_target(&self, project: &Project, s: &Service, file: Option<&str>) -> AppResult<PathBuf> {
        let rel = match file {
            Some(f) => RelativePath::new(f).map_err(|e| AppError::validation("file", e.to_string()))?,
            None => s
                .env_file_sync
                .as_ref()
                .map(|e| e.file.clone())
                .unwrap_or_else(|| RelativePath::new(DEFAULT_SYNC_FILE).expect("valid default")),
        };
        let name = rel.as_str().rsplit('/').next().unwrap_or("");
        if rel.is_root() || !name.starts_with(".env") {
            return Err(AppError::validation("file", "only .env* files can be synced"));
        }
        Ok(rel.join_to(&s.working_dir.join_to(&project.root_path)))
    }

    /// PORT + link variables that are written to env files.
    async fn sync_vars(&self, s: &Service) -> AppResult<EnvMap> {
        let port = self.ensure_allocation(s).await?;
        let c = self.computed_env(s, port).await?;
        let mut vars = c.links;
        if let (Some(p), Some(var)) = (port, s.port_strategy.env_var()) {
            vars.insert(var.to_string(), p.to_string());
        }
        Ok(vars)
    }

    async fn render(&self, path: &std::path::Path, vars: &EnvMap) -> AppResult<(String, String)> {
        let old = self.p.config_writer.read(path).await?.unwrap_or_default();
        let new = render_managed_block(&old, vars);
        Ok((old, new))
    }

    /// Diff of what `apply_config` would write.
    pub async fn preview_config(&self, id: ServiceId, file: Option<String>) -> AppResult<ConfigPreview> {
        let s = self.load_service(id).await?;
        let project = self.load_project(s.project_id).await?;
        let path = self.sync_target(&project, &s, file.as_deref())?;
        let vars = self.sync_vars(&s).await?;
        let (old, new) = self.render(&path, &vars).await?;
        let label = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        Ok(ConfigPreview {
            file: path.display().to_string(),
            diff: self.p.config_writer.diff(&old, &new, &label),
            changed: old != new,
        })
    }

    async fn write_change(
        &self,
        s: &Service,
        path: PathBuf,
        vars: &EnvMap,
    ) -> AppResult<Option<ConfigChange>> {
        let (old, new) = self.render(&path, vars).await?;
        if old == new {
            return Ok(None);
        }
        let id = ConfigChangeId::new();
        let backup_dir = self.opts.backups_dir.join(id.to_string());
        let label = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let diff = self.p.config_writer.diff(&old, &new, &label);
        let written = self.p.config_writer.write(&path, &new, &backup_dir).await?;
        let change = ConfigChange {
            id,
            service_id: s.id,
            file_path: path.display().to_string(),
            backup_path: written.backup_path,
            content_hash_after: written.hash_after,
            diff,
            applied_at: lpm_domain::now(),
            reverted_at: None,
        };
        self.p.config_changes.create(&change).await?;
        Ok(Some(change))
    }

    /// Writes the managed block (with backup) and records the change.
    pub async fn apply_config(&self, id: ServiceId, file: Option<String>) -> AppResult<ConfigChange> {
        let s = self.load_service(id).await?;
        let project = self.load_project(s.project_id).await?;
        let path = self.sync_target(&project, &s, file.as_deref())?;
        let vars = self.sync_vars(&s).await?;
        self.write_change(&s, path, &vars)
            .await?
            .ok_or_else(|| AppError::conflict("file is already up to date"))
    }

    /// Called at start when `env_file_sync` is configured.
    pub(crate) async fn sync_env_file_on_start(
        &self,
        project: &Project,
        s: &Service,
        vars: &EnvMap,
    ) -> AppResult<()> {
        let path = self.sync_target(project, s, None)?;
        self.write_change(s, path, vars).await.map(|_| ())
    }

    /// Changes of a service.
    pub async fn list_config_changes(&self, id: ServiceId) -> AppResult<Vec<ConfigChange>> {
        self.load_service(id).await?;
        self.p.config_changes.list_by_service(id).await
    }

    /// Restores the file as it was before the change.
    pub async fn revert_config(&self, change_id: ConfigChangeId, force: bool) -> AppResult<ConfigChange> {
        let mut change = self
            .p
            .config_changes
            .get(change_id)
            .await?
            .ok_or_else(|| AppError::not_found("config change", change_id))?;
        if change.reverted_at.is_some() {
            return Err(AppError::invalid_state("change was already reverted"));
        }
        let path = PathBuf::from(&change.file_path);
        let current = self.p.config_writer.hash(&path).await?;
        if current.as_deref() != Some(change.content_hash_after.as_str()) && !force {
            return Err(AppError::conflict(
                "the file changed since this change was applied (use force to revert anyway)",
            ));
        }
        self.p
            .config_writer
            .restore(&path, change.backup_path.as_ref().map(std::path::Path::new))
            .await?;
        let now = lpm_domain::now();
        self.p.config_changes.mark_reverted(change_id, now).await?;
        change.reverted_at = Some(now);
        Ok(change)
    }
}
