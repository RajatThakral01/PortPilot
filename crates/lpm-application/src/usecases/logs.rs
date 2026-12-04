//! Logs and run history.

use lpm_domain::event::LogLine;
use lpm_domain::ids::{RunId, ServiceId};
use lpm_domain::run::RunRecord;

use crate::core::Core;
use crate::error::{AppError, AppResult};

impl Core {
    /// Last `tail` lines (1..=5000), optionally filtered.
    pub async fn tail_logs(&self, id: ServiceId, tail: usize, q: Option<&str>) -> AppResult<Vec<LogLine>> {
        self.load_service(id).await?;
        let q = q.filter(|q| !q.is_empty());
        Ok(self.p.logs.tail(id, tail.clamp(1, 5000), q))
    }

    /// Run history (newest first).
    pub async fn list_runs(&self, id: ServiceId, limit: u32) -> AppResult<Vec<RunRecord>> {
        self.load_service(id).await?;
        self.p.runs.list_by_service(id, limit.clamp(1, 50)).await
    }

    /// Full log file of a run (default: latest). Returns `(file name, content)`.
    pub async fn download_log(&self, id: ServiceId, run_id: Option<RunId>) -> AppResult<(String, String)> {
        let s = self.load_service(id).await?;
        let run = match run_id {
            Some(r) => self.p.runs.get(r).await?.filter(|r| r.service_id == id),
            None => self.p.runs.list_by_service(id, 1).await?.into_iter().next(),
        }
        .ok_or_else(|| AppError::not_found("run", run_id.map_or("latest".into(), |r| r.to_string())))?;
        let path = run
            .log_path
            .clone()
            .ok_or_else(|| AppError::not_found("log file for run", run.id))?;
        let content = self
            .p
            .logs
            .read_run_file(&path)
            .ok_or_else(|| AppError::not_found("log file for run", run.id))?;
        Ok((format!("{}-{}.log", s.name, run.id), content))
    }
}
