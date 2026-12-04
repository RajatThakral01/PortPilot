//! `RunRepository` for SQLite (keeps the last 50 runs per service).

use async_trait::async_trait;
use lpm_application::error::AppResult;
use lpm_application::ports::RunRepository;
use lpm_domain::ids::{RunId, ServiceId};
use lpm_domain::run::{EndReason, RunRecord};
use sqlx::sqlite::SqliteRow;
use sqlx::Row;
use time::OffsetDateTime;

use super::*;

const RETAIN: i64 = 50;

fn row_to_run(r: &SqliteRow) -> AppResult<RunRecord> {
    Ok(RunRecord {
        id: parse_id(&r.get::<String, _>("id"))?,
        service_id: parse_id(&r.get::<String, _>("service_id"))?,
        runtime: r.get("runtime"),
        port: r.get::<i64, _>("port") as u16,
        pid: r.get::<Option<i64>, _>("pid").map(|p| p as u32),
        process_start_time: r.get::<Option<i64>, _>("process_start_time").map(|p| p as u64),
        container_id: r.get("container_id"),
        command: from_json(&r.get::<String, _>("command"))?,
        log_path: r.get("log_path"),
        started_at: parse_ts(&r.get::<String, _>("started_at"))?,
        ended_at: parse_ts_opt(r.get("ended_at"))?,
        exit_code: r.get::<Option<i64>, _>("exit_code").map(|c| c as i32),
        end_reason: r
            .get::<Option<String>, _>("end_reason")
            .and_then(|s| EndReason::parse(&s)),
    })
}

#[async_trait]
impl RunRepository for SqliteStore {
    async fn create(&self, run: &RunRecord) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO runs (id, service_id, runtime, port, pid, process_start_time, container_id, command, log_path, started_at, ended_at, exit_code, end_reason)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(run.id.to_string())
        .bind(run.service_id.to_string())
        .bind(&run.runtime)
        .bind(run.port as i64)
        .bind(run.pid.map(i64::from))
        .bind(run.process_start_time.map(|t| t as i64))
        .bind(&run.container_id)
        .bind(to_json(&run.command))
        .bind(&run.log_path)
        .bind(ts(run.started_at))
        .bind(run.ended_at.map(ts))
        .bind(run.exit_code.map(i64::from))
        .bind(run.end_reason.map(|r| r.as_str()))
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        sqlx::query(
            "DELETE FROM runs WHERE service_id = ? AND id NOT IN (SELECT id FROM runs WHERE service_id = ? ORDER BY started_at DESC LIMIT ?)",
        )
        .bind(run.service_id.to_string())
        .bind(run.service_id.to_string())
        .bind(RETAIN)
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn finish(
        &self,
        id: RunId,
        ended_at: OffsetDateTime,
        exit_code: Option<i32>,
        reason: EndReason,
    ) -> AppResult<()> {
        sqlx::query(
            "UPDATE runs SET ended_at = ?, exit_code = ?, end_reason = ? WHERE id = ? AND ended_at IS NULL",
        )
        .bind(ts(ended_at))
        .bind(exit_code.map(i64::from))
        .bind(reason.as_str())
        .bind(id.to_string())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn open_runs(&self) -> AppResult<Vec<RunRecord>> {
        let rows = sqlx::query("SELECT * FROM runs WHERE ended_at IS NULL ORDER BY started_at")
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?;
        rows.iter().map(row_to_run).collect()
    }

    async fn list_by_service(&self, service_id: ServiceId, limit: u32) -> AppResult<Vec<RunRecord>> {
        let rows =
            sqlx::query("SELECT * FROM runs WHERE service_id = ? ORDER BY started_at DESC, id DESC LIMIT ?")
                .bind(service_id.to_string())
                .bind(limit as i64)
                .fetch_all(&self.pool)
                .await
                .map_err(db_err)?;
        rows.iter().map(row_to_run).collect()
    }

    async fn get(&self, id: RunId) -> AppResult<Option<RunRecord>> {
        let row = sqlx::query("SELECT * FROM runs WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        row.as_ref().map(row_to_run).transpose()
    }
}
