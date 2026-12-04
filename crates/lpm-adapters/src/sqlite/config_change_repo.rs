//! `ConfigChangeRepository` for SQLite.

use async_trait::async_trait;
use lpm_application::error::AppResult;
use lpm_application::ports::{ConfigChange, ConfigChangeRepository};
use lpm_domain::ids::{ConfigChangeId, ServiceId};
use sqlx::sqlite::SqliteRow;
use sqlx::Row;
use time::OffsetDateTime;

use super::*;

fn row_to_change(r: &SqliteRow) -> AppResult<ConfigChange> {
    Ok(ConfigChange {
        id: parse_id(&r.get::<String, _>("id"))?,
        service_id: parse_id(&r.get::<String, _>("service_id"))?,
        file_path: r.get("file_path"),
        backup_path: r.get("backup_path"),
        content_hash_after: r.get("content_hash_after"),
        diff: r.get("diff"),
        applied_at: parse_ts(&r.get::<String, _>("applied_at"))?,
        reverted_at: parse_ts_opt(r.get("reverted_at"))?,
    })
}

#[async_trait]
impl ConfigChangeRepository for SqliteStore {
    async fn create(&self, c: &ConfigChange) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO config_changes (id, service_id, file_path, backup_path, content_hash_after, diff, applied_at, reverted_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(c.id.to_string())
        .bind(c.service_id.to_string())
        .bind(&c.file_path)
        .bind(&c.backup_path)
        .bind(&c.content_hash_after)
        .bind(&c.diff)
        .bind(ts(c.applied_at))
        .bind(c.reverted_at.map(ts))
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn get(&self, id: ConfigChangeId) -> AppResult<Option<ConfigChange>> {
        let row = sqlx::query("SELECT * FROM config_changes WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        row.as_ref().map(row_to_change).transpose()
    }

    async fn list_by_service(&self, service_id: ServiceId) -> AppResult<Vec<ConfigChange>> {
        let rows = sqlx::query(
            "SELECT * FROM config_changes WHERE service_id = ? ORDER BY applied_at DESC, id DESC",
        )
        .bind(service_id.to_string())
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        rows.iter().map(row_to_change).collect()
    }

    async fn mark_reverted(&self, id: ConfigChangeId, at: OffsetDateTime) -> AppResult<()> {
        sqlx::query("UPDATE config_changes SET reverted_at = ? WHERE id = ?")
            .bind(ts(at))
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }
}
