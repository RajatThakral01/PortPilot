//! Log store port.

use lpm_domain::event::{LogLine, LogStream};
use lpm_domain::ids::{RunId, ServiceId};

/// In-memory ring buffer per service plus per-run log files.
pub trait LogStore: Send + Sync {
    /// Appends a line (assigns seq + timestamp) and writes it to the current run file.
    fn push(&self, service_id: ServiceId, stream: LogStream, text: String) -> LogLine;
    /// Last `n` lines, optionally filtered by a case-insensitive substring.
    fn tail(&self, service_id: ServiceId, n: usize, filter: Option<&str>) -> Vec<LogLine>;
    /// Opens the log file of a new run; returns its path.
    fn begin_run(&self, service_id: ServiceId, run_id: RunId) -> Option<String>;
    /// Closes the current run file.
    fn end_run(&self, service_id: ServiceId);
    /// Reads a run log file (current + rotated parts, oldest first).
    fn read_run_file(&self, path: &str) -> Option<String>;
    /// Changes the ring buffer capacity.
    fn set_capacity(&self, lines: usize);
}
