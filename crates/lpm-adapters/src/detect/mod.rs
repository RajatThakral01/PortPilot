//! Filesystem project detection.
//!
//! The walker descends from a workspace root, skipping heavy/irrelevant
//! folders. A directory becomes a **project** when it looks like a repo
//! (`.git`, a service of its own, conventional sub-folders such as
//! `frontend/` + `backend/`, or a JS workspace) and at least one service is
//! detected in it or its direct children (plus `apps/*`, `packages/*`,
//! `services/*`). Projects are not searched further.

mod ecosystems;
mod links;

use std::fs;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use lpm_application::error::{AppError, AppResult};
use lpm_application::ports::{DetectedProject, DetectedService, ProjectDetector};
use lpm_domain::path::RelativePath;
use lpm_domain::service::{slugify, ServiceKind};

pub use ecosystems::detect_service;
pub use links::infer_links;

/// Directory names never descended into.
pub const IGNORED_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    "target",
    "dist",
    "build",
    ".venv",
    "venv",
    "env",
    "__pycache__",
    ".next",
    ".nuxt",
    "vendor",
    ".idea",
    ".vscode",
    "coverage",
    ".cache",
    ".turbo",
    ".svelte-kit",
    "out",
    "obj",
    ".gradle",
    ".mvn",
    ".pytest_cache",
    ".mypy_cache",
    ".tox",
    ".angular",
    "tmp",
    ".terraform",
];

/// Conventional service folder names inside a repo.
const GROUP_DIRS: &[&str] = &[
    "frontend",
    "backend",
    "client",
    "server",
    "web",
    "api",
    "app",
    "ui",
    "admin",
    "dashboard",
    "worker",
    "site",
    "www",
];

/// Folders whose children are services (monorepos).
const CONTAINER_DIRS: &[&str] = &["apps", "packages", "services"];

/// Detects projects on the local filesystem.
#[derive(Debug, Default, Clone)]
pub struct FsProjectDetector;

fn is_ignored(name: &str) -> bool {
    IGNORED_DIRS.contains(&name) || (name.starts_with('.') && name != ".")
}

/// Non-ignored, non-symlink subdirectories sorted by name.
fn subdirs(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(rd) = fs::read_dir(dir) else { return vec![] };
    let mut out: Vec<(String, PathBuf)> = rd
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_type()
                .map(|t| t.is_dir() && !t.is_symlink())
                .unwrap_or(false)
        })
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            (!is_ignored(&name)).then(|| (name, e.path()))
        })
        .collect();
    out.sort();
    out
}

fn is_js_workspace(dir: &Path) -> bool {
    if dir.join("pnpm-workspace.yaml").exists()
        || dir.join("turbo.json").exists()
        || dir.join("nx.json").exists()
    {
        return true;
    }
    fs::read_to_string(dir.join("package.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .is_some_and(|v| v.get("workspaces").is_some())
}

/// Detects a project rooted exactly at `dir` (no recursion beyond children).
pub fn detect_project(dir: &Path) -> Option<DetectedProject> {
    let own = detect_service(dir);
    let subs = subdirs(dir);
    let workspace = is_js_workspace(dir);
    let looks_like_repo = dir.join(".git").exists()
        || own.is_some()
        || workspace
        || subs
            .iter()
            .any(|(n, _)| GROUP_DIRS.contains(&n.to_lowercase().as_str()));
    if !looks_like_repo {
        return None;
    }
    let mut children: Vec<DetectedService> = Vec::new();
    for (name, path) in &subs {
        if CONTAINER_DIRS.contains(&name.as_str()) {
            for (gname, gpath) in subdirs(path) {
                if let Some(mut s) = detect_service(&gpath) {
                    s.working_dir = RelativePath::new(&format!("{name}/{gname}")).ok()?;
                    s.name = slugify(&gname);
                    children.push(s);
                }
            }
        } else if let Some(mut s) = detect_service(path) {
            s.working_dir = RelativePath::new(name).ok()?;
            s.name = slugify(name);
            children.push(s);
        }
    }
    let mut services = Vec::new();
    match own {
        // A JS workspace root script usually runs every child; prefer the children.
        Some(_) if workspace && !children.is_empty() => {}
        Some(mut s) => {
            s.working_dir = RelativePath::root();
            s.name = match s.kind {
                ServiceKind::Frontend => "web".into(),
                ServiceKind::Backend => "api".into(),
                _ => dir
                    .file_name()
                    .map(|n| slugify(&n.to_string_lossy()))
                    .unwrap_or_else(|| "app".into()),
            };
            services.push(s);
        }
        None => {}
    }
    services.extend(children);
    if services.is_empty() {
        return None;
    }
    // unique names
    let mut seen: Vec<String> = Vec::new();
    for s in &mut services {
        let base = s.name.clone();
        let mut n = 2;
        while seen.contains(&s.name) {
            s.name = format!("{base}-{n}");
            n += 1;
        }
        seen.push(s.name.clone());
    }
    let links = infer_links(dir, &services);
    Some(DetectedProject {
        root_path: dir.to_path_buf(),
        name: dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "project".into()),
        services,
        links,
    })
}

/// Walks `root` up to `depth` levels and returns all projects found.
pub fn scan_dir(root: &Path, depth: u8) -> Vec<DetectedProject> {
    let mut out = Vec::new();
    // The root itself is a project only if it has its own service or a .git dir.
    if detect_service(root).is_some() || root.join(".git").exists() {
        if let Some(p) = detect_project(root) {
            out.push(p);
            return out;
        }
    }
    walk(root, depth, &mut out);
    out
}

fn walk(dir: &Path, depth: u8, out: &mut Vec<DetectedProject>) {
    if depth == 0 {
        return;
    }
    for (_, child) in subdirs(dir) {
        match detect_project(&child) {
            Some(p) => out.push(p),
            None => walk(&child, depth - 1, out),
        }
    }
}

fn canonical(path: &Path) -> AppResult<PathBuf> {
    let p = dunce::canonicalize(path)
        .map_err(|_| AppError::validation("path", format!("{} does not exist", path.display())))?;
    if !p.is_dir() {
        return Err(AppError::validation(
            "path",
            format!("{} is not a directory", p.display()),
        ));
    }
    Ok(p)
}

#[async_trait]
impl ProjectDetector for FsProjectDetector {
    async fn scan(&self, root: &Path, depth: u8) -> AppResult<Vec<DetectedProject>> {
        let root = canonical(root)?;
        tokio::task::spawn_blocking(move || scan_dir(&root, depth))
            .await
            .map_err(|e| AppError::internal(format!("scan task failed: {e}")))
    }

    async fn detect_at(&self, path: &Path) -> AppResult<Option<DetectedProject>> {
        let p = canonical(path)?;
        tokio::task::spawn_blocking(move || {
            detect_project(&p).or_else(|| {
                // A bare folder with exactly one service still counts when registered explicitly.
                detect_service(&p).map(|mut s| {
                    s.working_dir = RelativePath::root();
                    DetectedProject {
                        name: p
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default(),
                        root_path: p.clone(),
                        services: vec![s],
                        links: vec![],
                    }
                })
            })
        })
        .await
        .map_err(|e| AppError::internal(format!("detect task failed: {e}")))
    }

    async fn canonicalize_dir(&self, path: &Path) -> AppResult<PathBuf> {
        let path = path.to_path_buf();
        tokio::task::spawn_blocking(move || canonical(&path))
            .await
            .map_err(|e| AppError::internal(e.to_string()))?
    }
}
