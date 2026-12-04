//! Program resolution: relative paths, Python virtualenvs,
//! PATH lookup with Windows shims (`npm.cmd`, `mvnw.cmd`, …).

use std::path::{Path, PathBuf};

use lpm_application::ports::RuntimeError;

fn exists_file(p: &Path) -> bool {
    p.is_file()
}

/// Windows extensions tried for relative programs.
const WIN_EXTS: &[&str] = &["cmd", "bat", "exe"];

/// Resolves `program` to an absolute executable path.
pub fn resolve_program(program: &str, cwd: &Path, path_env: Option<&str>) -> Result<PathBuf, RuntimeError> {
    let not_found = || RuntimeError::ProgramNotFound(program.to_string());
    if program.trim().is_empty() {
        return Err(not_found());
    }
    // Relative or absolute path: ./mvnw, bin/rails, C:\tools\x.exe
    if program.contains('/') || program.contains('\\') {
        let p = Path::new(program);
        let base = if p.is_absolute() {
            p.to_path_buf()
        } else {
            cwd.join(p)
        };
        if cfg!(windows) {
            for ext in WIN_EXTS {
                let c = base.with_extension(ext);
                if exists_file(&c) {
                    return Ok(c);
                }
            }
        }
        if exists_file(&base) {
            return Ok(base);
        }
        return Err(not_found());
    }
    // Python: prefer a project virtualenv.
    if matches!(program, "python" | "python3") {
        for venv in [".venv", "venv", "env"] {
            let c = if cfg!(windows) {
                cwd.join(venv).join("Scripts").join("python.exe")
            } else {
                cwd.join(venv).join("bin").join("python")
            };
            if exists_file(&c) {
                return Ok(c);
            }
        }
    }
    let lookup = |name: &str| match path_env {
        Some(path) => which::which_in(name, Some(path), cwd).ok(),
        None => which::which(name).ok(),
    };
    if let Some(p) = lookup(program) {
        return Ok(p);
    }
    // python ↔ python3 / py fallbacks
    let alternatives: &[&str] = match program {
        "python" => &["python3", "py"],
        "python3" => &["python"],
        _ => &[],
    };
    alternatives.iter().find_map(|a| lookup(a)).ok_or_else(not_found)
}
