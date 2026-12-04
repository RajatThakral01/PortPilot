//! `ProjectRepository` for SQLite.

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use lpm_application::error::AppResult;
use lpm_application::ports::{ProjectRepository, ServiceRepository};
use lpm_domain::ids::ProjectId;
use lpm_domain::path::path_key;
use lpm_domain::project::Project;
use sqlx::sqlite::SqliteRow;
use sqlx::Row;

use super::*;

fn row_to_project(r: &SqliteRow) -> AppResult<Project> {
    let id: String = r.get("id");
    let ws: Option<String> = r.get("workspace_root_id");
    Ok(Project {
        id: parse_id(&id)?,
        name: r.get("name"),
        root_path: PathBuf::from(r.get::<String, _>("root_path")),
        workspace_root_id: ws.map(|w| parse_id(&w)).transpose()?,
        tags: from_json(&r.get::<String, _>("tags"))?,
        auto_detected: r.get::<i64, _>("auto_detected") != 0,
        missing: r.get::<i64, _>("missing") != 0,
        services: vec![],
        created_at: parse_ts(&r.get::<String, _>("created_at"))?,
        updated_at: parse_ts(&r.get::<String, _>("updated_at"))?,
        last_scanned_at: parse_ts_opt(r.get("last_scanned_at"))?,
    })
}

impl SqliteStore {
    async fn with_services(&self, mut p: Project) -> AppResult<Project> {
        p.services = ServiceRepository::list_by_project(self, p.id).await?;
        Ok(p)
    }
}

#[async_trait]
impl ProjectRepository for SqliteStore {
    async fn list(&self) -> AppResult<Vec<Project>> {
        let rows = sqlx::query("SELECT * FROM projects ORDER BY name COLLATE NOCASE, created_at")
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?;
        let mut out = Vec::with_capacity(rows.len());
        for r in &rows {
            out.push(self.with_services(row_to_project(r)?).await?);
        }
        Ok(out)
    }

    async fn get(&self, id: ProjectId) -> AppResult<Option<Project>> {
        let row = sqlx::query("SELECT * FROM projects WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        match row {
            Some(r) => Ok(Some(self.with_services(row_to_project(&r)?).await?)),
            None => Ok(None),
        }
    }

    async fn find_by_path(&self, root: &Path) -> AppResult<Option<Project>> {
        let row = sqlx::query("SELECT * FROM projects WHERE root_path_key = ?")
            .bind(path_key(root))
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        match row {
            Some(r) => Ok(Some(self.with_services(row_to_project(&r)?).await?)),
            None => Ok(None),
        }
    }

    async fn save(&self, p: &Project) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO projects (id, name, root_path, root_path_key, workspace_root_id, tags, auto_detected, missing, created_at, updated_at, last_scanned_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, root_path=excluded.root_path, root_path_key=excluded.root_path_key,
               workspace_root_id=excluded.workspace_root_id, tags=excluded.tags, auto_detected=excluded.auto_detected,
               missing=excluded.missing, updated_at=excluded.updated_at, last_scanned_at=excluded.last_scanned_at",
        )
        .bind(p.id.to_string())
        .bind(&p.name)
        .bind(p.root_path.to_string_lossy().to_string())
        .bind(path_key(&p.root_path))
        .bind(p.workspace_root_id.map(|w| w.to_string()))
        .bind(to_json(&p.tags))
        .bind(p.auto_detected as i64)
        .bind(p.missing as i64)
        .bind(ts(p.created_at))
        .bind(ts(p.updated_at))
        .bind(p.last_scanned_at.map(ts))
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn delete(&self, id: ProjectId) -> AppResult<()> {
        sqlx::query("DELETE FROM projects WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }
}
