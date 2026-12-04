//! `SettingsRepository` for SQLite. Settings are one JSON document under
//! the key `settings`.

use std::path::PathBuf;

use async_trait::async_trait;
use lpm_application::error::{AppError, AppResult};
use lpm_application::ports::SettingsRepository;
use lpm_application::Settings;
use lpm_domain::ids::WorkspaceRootId;
use lpm_domain::path::path_key;
use lpm_domain::project::WorkspaceRoot;
use sqlx::Row;

use super::*;

const KEY: &str = "settings";

#[async_trait]
impl SettingsRepository for SqliteStore {
    async fn load(&self) -> AppResult<Option<Settings>> {
        let v: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
            .bind(KEY)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        match v {
            // Unknown/invalid stored settings fall back to defaults rather than failing startup.
            Some(s) => Ok(serde_json::from_str(&s).ok()),
            None => Ok(None),
        }
    }

    async fn store(&self, settings: &Settings) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO settings (key, value, updated_at) VALUES (?, ?, ?)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
        )
        .bind(KEY)
        .bind(to_json(settings))
        .bind(ts(lpm_domain::now()))
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn list_roots(&self) -> AppResult<Vec<WorkspaceRoot>> {
        let rows = sqlx::query("SELECT id, path FROM workspace_roots ORDER BY created_at")
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?;
        rows.iter()
            .map(|r| {
                Ok(WorkspaceRoot {
                    id: parse_id(&r.get::<String, _>("id"))?,
                    path: PathBuf::from(r.get::<String, _>("path")),
                })
            })
            .collect()
    }

    async fn add_root(&self, root: &WorkspaceRoot) -> AppResult<()> {
        sqlx::query("INSERT INTO workspace_roots (id, path, path_key, created_at) VALUES (?, ?, ?, ?)")
            .bind(root.id.to_string())
            .bind(root.path.to_string_lossy().to_string())
            .bind(path_key(&root.path))
            .bind(ts(lpm_domain::now()))
            .execute(&self.pool)
            .await
            .map_err(|e| match db_err(e) {
                c if c.kind == lpm_application::ErrorKind::Conflict => {
                    AppError::conflict("this workspace root already exists")
                }
                other => other,
            })?;
        Ok(())
    }

    async fn remove_root(&self, id: WorkspaceRootId) -> AppResult<bool> {
        let r = sqlx::query("DELETE FROM workspace_roots WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(r.rows_affected() > 0)
    }
}
