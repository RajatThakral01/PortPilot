//! Log store: in-memory ring buffer per service + rotating file per run.

use std::collections::{HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

use lpm_application::ports::LogStore;
use lpm_domain::event::{LogLine, LogStream};
use lpm_domain::ids::{RunId, ServiceId};
use time::format_description::well_known::Rfc3339;

/// Max characters kept per line (longer lines are truncated).
const MAX_LINE: usize = 8192;

struct ServiceLog {
    seq: u64,
    lines: VecDeque<LogLine>,
    file: Option<RunFile>,
}

struct RunFile {
    path: PathBuf,
    file: File,
    written: u64,
}

/// Ring buffer + per-run files under `<dir>/<service_id>/<run_id>.log`.
pub struct FileLogStore {
    dir: Option<PathBuf>,
    max_file_bytes: u64,
    keep_files: u32,
    capacity: Mutex<usize>,
    inner: Mutex<HashMap<ServiceId, ServiceLog>>,
}

impl FileLogStore {
    /// Creates a store. `dir = None` keeps logs in memory only.
    pub fn new(dir: Option<PathBuf>, capacity: usize, max_file_bytes: u64, keep_files: u32) -> Self {
        Self {
            dir,
            max_file_bytes: max_file_bytes.max(1024),
            keep_files,
            capacity: Mutex::new(capacity.max(1)),
            inner: Mutex::new(HashMap::new()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<ServiceId, ServiceLog>> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn rotate(&self, rf: &mut RunFile) {
        let base = rf.path.to_string_lossy().to_string();
        for i in (1..self.keep_files).rev() {
            let _ = fs::rename(format!("{base}.{i}"), format!("{base}.{}", i + 1));
        }
        if self.keep_files > 0 {
            let _ = fs::rename(&rf.path, format!("{base}.1"));
        }
        if let Ok(f) = File::create(&rf.path) {
            rf.file = f;
            rf.written = 0;
        }
    }
}

fn stream_tag(s: LogStream) -> &'static str {
    match s {
        LogStream::Stdout => "out",
        LogStream::Stderr => "err",
        LogStream::System => "lpm",
    }
}

impl LogStore for FileLogStore {
    fn push(&self, service_id: ServiceId, stream: LogStream, mut text: String) -> LogLine {
        if text.len() > MAX_LINE {
            let mut cut = MAX_LINE;
            while !text.is_char_boundary(cut) {
                cut -= 1;
            }
            text.truncate(cut);
            text.push('…');
        }
        let cap = *self.capacity.lock().unwrap_or_else(|p| p.into_inner());
        let mut map = self.lock();
        let log = map.entry(service_id).or_insert_with(|| ServiceLog {
            seq: 0,
            lines: VecDeque::new(),
            file: None,
        });
        log.seq += 1;
        let line = LogLine {
            seq: log.seq,
            ts: lpm_domain::now(),
            stream,
            text,
        };
        if let Some(rf) = log.file.as_mut() {
            let entry = format!(
                "{} [{}] {}\n",
                line.ts.format(&Rfc3339).unwrap_or_default(),
                stream_tag(stream),
                line.text
            );
            if rf.file.write_all(entry.as_bytes()).is_ok() {
                rf.written += entry.len() as u64;
            }
            if rf.written >= self.max_file_bytes {
                self.rotate(rf);
            }
        }
        log.lines.push_back(line.clone());
        while log.lines.len() > cap {
            log.lines.pop_front();
        }
        line
    }

    fn tail(&self, service_id: ServiceId, n: usize, filter: Option<&str>) -> Vec<LogLine> {
        let map = self.lock();
        let Some(log) = map.get(&service_id) else {
            return vec![];
        };
        let needle = filter.map(str::to_lowercase);
        let matching: Vec<&LogLine> = log
            .lines
            .iter()
            .filter(|l| needle.as_ref().is_none_or(|q| l.text.to_lowercase().contains(q)))
            .collect();
        matching[matching.len().saturating_sub(n)..]
            .iter()
            .map(|l| (*l).clone())
            .collect()
    }

    fn begin_run(&self, service_id: ServiceId, run_id: RunId) -> Option<String> {
        let dir = self.dir.as_ref()?.join(service_id.to_string());
        fs::create_dir_all(&dir).ok()?;
        let path = dir.join(format!("{run_id}.log"));
        let file = OpenOptions::new().create(true).append(true).open(&path).ok()?;
        let mut map = self.lock();
        let log = map.entry(service_id).or_insert_with(|| ServiceLog {
            seq: 0,
            lines: VecDeque::new(),
            file: None,
        });
        log.file = Some(RunFile {
            path: path.clone(),
            file,
            written: 0,
        });
        Some(path.to_string_lossy().to_string())
    }

    fn end_run(&self, service_id: ServiceId) {
        if let Some(log) = self.lock().get_mut(&service_id) {
            if let Some(mut rf) = log.file.take() {
                let _ = rf.file.flush();
            }
        }
    }

    fn read_run_file(&self, path: &str) -> Option<String> {
        // Only files inside our log directory may be read.
        let dir = self.dir.as_ref()?;
        let p = PathBuf::from(path);
        if !lpm_domain::path::is_within(dir, &p) {
            return None;
        }
        let mut out = String::new();
        for i in (1..=self.keep_files).rev() {
            if let Ok(s) = fs::read_to_string(format!("{path}.{i}")) {
                out.push_str(&s);
            }
        }
        out.push_str(&fs::read_to_string(&p).ok()?);
        Some(out)
    }

    fn set_capacity(&self, lines: usize) {
        *self.capacity.lock().unwrap_or_else(|p| p.into_inner()) = lines.max(1);
    }
}
