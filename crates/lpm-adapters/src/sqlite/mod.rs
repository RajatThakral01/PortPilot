//! SQLite persistence (sqlx). One [`SqliteStore`] implements every
//! repository port plus the [`lpm_application::ports::PortRegistry`].

mod config_change_repo;
mod link_repo;
mod pool;
mod port_registry;
mod project_repo;
mod run_repo;
mod service_repo;
mod settings_repo;

pub use pool::connect;

use lpm_application::error::{AppError, AppResult};
use sqlx::SqlitePool;
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

/// SQLite-backed store.
#[derive(Clone)]
pub struct SqliteStore {
    pub(crate) pool: SqlitePool,
}

impl SqliteStore {
    /// Wraps an open, migrated pool.
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// Underlying pool.
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }
}

/// Maps sqlx errors: unique violations → CONFLICT, everything else → INTERNAL.
pub(crate) fn db_err(e: sqlx::Error) -> AppError {
    if let sqlx::Error::Database(d) = &e {
        if d.is_unique_violation() {
            return AppError::conflict(format!("already exists ({})", d.message()));
        }
        if d.is_foreign_key_violation() {
            return AppError::validation("reference", "referenced entity does not exist");
        }
        if d.is_check_violation() {
            return AppError::validation("value", d.message().to_string());
        }
    }
    tracing::error!(error = %e, "database error");
    AppError::internal("database error")
}

pub(crate) fn ts(t: OffsetDateTime) -> String {
    t.to_offset(time::UtcOffset::UTC)
        .format(&Rfc3339)
        .unwrap_or_default()
}

pub(crate) fn parse_ts(s: &str) -> AppResult<OffsetDateTime> {
    OffsetDateTime::parse(s, &Rfc3339).map_err(|_| AppError::internal(format!("bad timestamp in db: {s}")))
}

pub(crate) fn parse_ts_opt(s: Option<String>) -> AppResult<Option<OffsetDateTime>> {
    s.map(|s| parse_ts(&s)).transpose()
}

pub(crate) fn to_json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "null".into())
}

pub(crate) fn from_json<T: serde::de::DeserializeOwned>(s: &str) -> AppResult<T> {
    serde_json::from_str(s).map_err(|e| AppError::internal(format!("bad json in db: {e}")))
}

pub(crate) fn parse_id<T: std::str::FromStr>(s: &str) -> AppResult<T> {
    s.parse()
        .map_err(|_| AppError::internal(format!("bad id in db: {s}")))
}
