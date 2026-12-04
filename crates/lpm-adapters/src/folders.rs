//! Local folder browser for the folder picker.

use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use lpm_application::error::{AppError, AppResult};
use lpm_application::ports::{FolderBrowser, FolderEntry, FolderHint, Place};

/// Files/folders that mark a project root.
const PROJECT_MARKERS: &[&str] = &[
    "package.json",
    "Cargo.toml",
    "pyproject.toml",
    "requirements.txt",
    "manage.py",
    "go.mod",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "Gemfile",
    "composer.json",
    ".git",
];

/// Folders never descended into while searching (huge or system-owned).
const SKIP: &[&str] = &[
    "node_modules",
    ".git",
    "target",
    "dist",
    "build",
    ".next",
    ".venv",
    "venv",
    "__pycache__",
    ".cache",
    ".npm",
    ".cargo",
    ".rustup",
    ".gradle",
    ".m2",
    "appdata",
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "$recycle.bin",
    "system volume information",
    "library",
    "proc",
    "sys",
    "dev",
];

/// Max folder depth below each search root.
const MAX_DEPTH: usize = 7;
/// Stop after this many matches.
const MAX_MATCHES: usize = 10;

fn key(name: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) {
        name.to_lowercase()
    } else {
        name.to_string()
    }
}

fn is_hidden(name: &str) -> bool {
    name.starts_with('.') || name.starts_with('$')
}

fn is_project(dir: &Path) -> bool {
    PROJECT_MARKERS.iter().any(|m| dir.join(m).exists())
}

/// Lists direct sub-folders (hidden ones omitted), sorted case-insensitively.
pub fn list_dir(dir: &Path) -> std::io::Result<Vec<FolderEntry>> {
    let mut out: Vec<FolderEntry> = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            (!is_hidden(&name)).then(|| {
                let path = e.path();
                FolderEntry {
                    is_project: is_project(&path),
                    name,
                    path,
                }
            })
        })
        .take(2000)
        .collect();
    out.sort_by_key(|e| e.name.to_lowercase());
    Ok(out)
}

/// True if `dir` contains every name in `entries`.
fn contains_all(dir: &Path, entries: &[String]) -> bool {
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };
    let names: HashSet<String> = rd
        .filter_map(Result::ok)
        .map(|e| key(&e.file_name().to_string_lossy()))
        .collect();
    entries.iter().all(|e| names.contains(&key(e)))
}

/// Breadth-first search below all `roots` at once for folders named
/// `hint.name` that contain all of `hint.entries`. Stops after the shallowest
/// level with a match, or on the depth, time or match-count limit.
pub fn find_folders(hint: &FolderHint, roots: &[PathBuf], budget: Duration) -> Vec<PathBuf> {
    let deadline = Instant::now() + budget;
    let want = key(&hint.name);
    let mut seen: HashSet<String> = HashSet::new();
    let mut found = Vec::new();
    let mut found_depth = usize::MAX;
    let mut queue: VecDeque<(PathBuf, usize)> = roots.iter().map(|r| (r.clone(), 0)).collect();
    {
        while let Some((dir, depth)) = queue.pop_front() {
            if Instant::now() > deadline || found.len() >= MAX_MATCHES || depth > found_depth {
                return found;
            }
            if !seen.insert(key(&dir.to_string_lossy())) {
                continue;
            }
            let matches_name = dir
                .file_name()
                .map(|n| key(&n.to_string_lossy()) == want)
                .unwrap_or(false);
            if matches_name && contains_all(&dir, &hint.entries) {
                // Canonical like every other project path (resolves macOS
                // /var -> /private/var and Windows 8.3 names like RUNNER~1).
                found.push(
                    dunce::canonicalize(&dir).unwrap_or_else(|_| dunce::simplified(&dir).to_path_buf()),
                );
                found_depth = depth;
            }
            if depth >= MAX_DEPTH {
                continue;
            }
            let Ok(rd) = fs::read_dir(&dir) else {
                continue;
            };
            for e in rd.filter_map(Result::ok) {
                let Ok(t) = e.file_type() else {
                    continue;
                };
                if !t.is_dir() || t.is_symlink() {
                    continue;
                }
                let name = e.file_name().to_string_lossy().to_string();
                let k = key(&name);
                // A skipped folder is still visited if it is the one we want.
                if k != want && (SKIP.contains(&k.as_str()) || is_hidden(&name)) {
                    continue;
                }
                queue.push_back((e.path(), depth + 1));
            }
        }
    }
    found
}

/// Folder browser over the local file system.
pub struct LocalFolderBrowser {
    home: Option<PathBuf>,
}

impl LocalFolderBrowser {
    /// `home` is the user's home folder (none in Docker mode).
    pub fn new(home: Option<PathBuf>) -> Self {
        Self { home }
    }
}

fn places_blocking(home: Option<PathBuf>) -> Vec<Place> {
    let mut out = Vec::new();
    if let Some(h) = home.filter(|h| h.is_dir()) {
        out.push(Place {
            label: "Home".into(),
            path: h.clone(),
        });
        for sub in [
            "Desktop",
            "Documents",
            "Downloads",
            "source",
            "code",
            "projects",
            "dev",
        ] {
            let p = h.join(sub);
            if p.is_dir() {
                out.push(Place {
                    label: sub.to_string(),
                    path: p,
                });
            }
        }
    }
    if cfg!(windows) {
        for letter in b'C'..=b'Z' {
            let p = PathBuf::from(format!("{}:\\", letter as char));
            if p.is_dir() {
                out.push(Place {
                    label: format!("Drive {}:", letter as char),
                    path: p,
                });
            }
        }
    } else {
        out.push(Place {
            label: "Computer (/)".into(),
            path: PathBuf::from("/"),
        });
        if cfg!(target_os = "macos") && Path::new("/Volumes").is_dir() {
            out.push(Place {
                label: "Volumes".into(),
                path: PathBuf::from("/Volumes"),
            });
        }
    }
    out
}

#[async_trait]
impl FolderBrowser for LocalFolderBrowser {
    async fn places(&self) -> Vec<Place> {
        let home = self.home.clone();
        tokio::task::spawn_blocking(move || places_blocking(home))
            .await
            .unwrap_or_default()
    }

    async fn list(&self, dir: &Path) -> AppResult<Vec<FolderEntry>> {
        let dir = dir.to_path_buf();
        tokio::task::spawn_blocking(move || list_dir(&dir))
            .await
            .map_err(|e| AppError::internal(e.to_string()))?
            .map_err(|e| AppError::validation("path", format!("cannot read folder: {e}")))
    }

    async fn find(&self, hint: &FolderHint, roots: &[PathBuf], budget: Duration) -> Vec<PathBuf> {
        let (hint, roots) = (hint.clone(), roots.to_vec());
        tokio::task::spawn_blocking(move || find_folders(&hint, &roots, budget))
            .await
            .unwrap_or_default()
    }
}
