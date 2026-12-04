//! `PortRegistry` for SQLite: uniqueness enforced by `PRIMARY KEY(port)` and
//! `UNIQUE(service_id)`.

use async_trait::async_trait;
use lpm_application::error::AppResult;
use lpm_application::ports::PortRegistry;
use lpm_domain::allocation::{BlockedPort, PortAllocation};
use lpm_domain::ids::ServiceId;
use sqlx::sqlite::SqliteRow;
use sqlx::Row;

use super::*;

fn row_to_alloc(r: &SqliteRow) -> AppResult<PortAllocation> {
    Ok(PortAllocation {
        port: r.get::<i64, _>("port") as u16,
        service_id: parse_id(&r.get::<String, _>("service_id"))?,
        pinned: r.get::<i64, _>("pinned") != 0,
        allocated_at: parse_ts(&r.get::<String, _>("allocated_at"))?,
        last_used_at: parse_ts_opt(r.get("last_used_at"))?,
    })
}

#[async_trait]
impl PortRegistry for SqliteStore {
    async fn get_for_service(&self, service_id: ServiceId) -> AppResult<Option<PortAllocation>> {
        let row = sqlx::query("SELECT * FROM port_allocations WHERE service_id = ?")
            .bind(service_id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        row.as_ref().map(row_to_alloc).transpose()
    }

    async fn get_by_port(&self, port: u16) -> AppResult<Option<PortAllocation>> {
        let row = sqlx::query("SELECT * FROM port_allocations WHERE port = ?")
            .bind(port as i64)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        row.as_ref().map(row_to_alloc).transpose()
    }

    async fn list(&self) -> AppResult<Vec<PortAllocation>> {
        let rows = sqlx::query("SELECT * FROM port_allocations ORDER BY port")
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?;
        rows.iter().map(row_to_alloc).collect()
    }

    async fn try_reserve(&self, port: u16, service_id: ServiceId, pinned: bool) -> AppResult<bool> {
        let sid = service_id.to_string();
        let mut conn = self.pool.acquire().await.map_err(db_err)?;
        // IMMEDIATE takes the write lock up front: concurrent reservations queue
        // on busy_timeout instead of failing on a read→write lock upgrade.
        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *conn)
            .await
            .map_err(db_err)?;
        let result: Result<bool, sqlx::Error> = async {
            let holder: Option<String> = sqlx::query_scalar("SELECT service_id FROM port_allocations WHERE port = ?")
                .bind(port as i64)
                .fetch_optional(&mut *conn)
                .await?;
            match holder {
                Some(h) if h != sid => Ok(false),
                Some(_) => {
                    sqlx::query("UPDATE port_allocations SET pinned = ? WHERE port = ?")
                        .bind(pinned as i64)
                        .bind(port as i64)
                        .execute(&mut *conn)
                        .await?;
                    Ok(true)
                }
                None => {
                    sqlx::query("DELETE FROM port_allocations WHERE service_id = ?").bind(&sid).execute(&mut *conn).await?;
                    sqlx::query("INSERT INTO port_allocations (port, service_id, pinned, allocated_at) VALUES (?, ?, ?, ?)")
                        .bind(port as i64)
                        .bind(&sid)
                        .bind(pinned as i64)
                        .bind(ts(lpm_domain::now()))
                        .execute(&mut *conn)
                        .await?;
                    Ok(true)
                }
            }
        }
        .await;
        match result {
            Ok(true) => {
                sqlx::query("COMMIT").execute(&mut *conn).await.map_err(db_err)?;
                Ok(true)
            }
            Ok(false) => {
                sqlx::query("ROLLBACK")
                    .execute(&mut *conn)
                    .await
                    .map_err(db_err)?;
                Ok(false)
            }
            Err(e) => {
                let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
                Err(db_err(e))
            }
        }
    }

    async fn release(&self, service_id: ServiceId) -> AppResult<Option<u16>> {
        let port: Option<i64> =
            sqlx::query_scalar("DELETE FROM port_allocations WHERE service_id = ? RETURNING port")
                .bind(service_id.to_string())
                .fetch_optional(&self.pool)
                .await
                .map_err(db_err)?;
        Ok(port.map(|p| p as u16))
    }

    async fn touch(&self, service_id: ServiceId) -> AppResult<()> {
        sqlx::query("UPDATE port_allocations SET last_used_at = ? WHERE service_id = ?")
            .bind(ts(lpm_domain::now()))
            .bind(service_id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn block(&self, e: &BlockedPort) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO port_blocklist (port, reason, expires_at, created_at) VALUES (?, ?, ?, ?)
             ON CONFLICT(port) DO UPDATE SET reason=excluded.reason, expires_at=excluded.expires_at",
        )
        .bind(e.port as i64)
        .bind(&e.reason)
        .bind(e.expires_at.map(ts))
        .bind(ts(lpm_domain::now()))
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn unblock(&self, port: u16) -> AppResult<bool> {
        let r = sqlx::query("DELETE FROM port_blocklist WHERE port = ?")
            .bind(port as i64)
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(r.rows_affected() > 0)
    }

    async fn blocklist(&self) -> AppResult<Vec<BlockedPort>> {
        let rows = sqlx::query(
            "SELECT * FROM port_blocklist WHERE expires_at IS NULL OR expires_at > ? ORDER BY port",
        )
        .bind(ts(lpm_domain::now()))
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        rows.iter()
            .map(|r| {
                Ok(BlockedPort {
                    port: r.get::<i64, _>("port") as u16,
                    reason: r.get("reason"),
                    expires_at: parse_ts_opt(r.get("expires_at"))?,
                })
            })
            .collect()
    }
}
