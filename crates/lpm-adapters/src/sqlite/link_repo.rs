//! `LinkRepository` for SQLite.

use async_trait::async_trait;
use lpm_application::error::AppResult;
use lpm_application::ports::LinkRepository;
use lpm_domain::ids::{LinkId, ProjectId};
use lpm_domain::link::{LinkStatus, ServiceLink};
use sqlx::sqlite::SqliteRow;
use sqlx::Row;

use super::*;

fn status_str(s: LinkStatus) -> &'static str {
    match s {
        LinkStatus::Proposed => "proposed",
        LinkStatus::Active => "active",
        LinkStatus::Ignored => "ignored",
    }
}

fn row_to_link(r: &SqliteRow) -> AppResult<ServiceLink> {
    let status = match r.get::<String, _>("status").as_str() {
        "active" => LinkStatus::Active,
        "ignored" => LinkStatus::Ignored,
        _ => LinkStatus::Proposed,
    };
    Ok(ServiceLink {
        id: parse_id(&r.get::<String, _>("id"))?,
        project_id: parse_id(&r.get::<String, _>("project_id"))?,
        consumer_service_id: parse_id(&r.get::<String, _>("consumer_service_id"))?,
        provider_service_id: parse_id(&r.get::<String, _>("provider_service_id"))?,
        env_var: r.get("env_var"),
        url_template: r.get("url_template"),
        status,
        created_at: parse_ts(&r.get::<String, _>("created_at"))?,
    })
}

#[async_trait]
impl LinkRepository for SqliteStore {
    async fn list_by_project(&self, project_id: ProjectId) -> AppResult<Vec<ServiceLink>> {
        let rows = sqlx::query("SELECT * FROM service_links WHERE project_id = ? ORDER BY created_at")
            .bind(project_id.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?;
        rows.iter().map(row_to_link).collect()
    }

    async fn get(&self, id: LinkId) -> AppResult<Option<ServiceLink>> {
        let row = sqlx::query("SELECT * FROM service_links WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        row.as_ref().map(row_to_link).transpose()
    }

    async fn save(&self, l: &ServiceLink) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO service_links (id, project_id, consumer_service_id, provider_service_id, env_var, url_template, status, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET env_var=excluded.env_var, url_template=excluded.url_template, status=excluded.status",
        )
        .bind(l.id.to_string())
        .bind(l.project_id.to_string())
        .bind(l.consumer_service_id.to_string())
        .bind(l.provider_service_id.to_string())
        .bind(&l.env_var)
        .bind(&l.url_template)
        .bind(status_str(l.status))
        .bind(ts(l.created_at))
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn delete(&self, id: LinkId) -> AppResult<()> {
        sqlx::query("DELETE FROM service_links WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }
}
