//! Env file writer: unified diffs, backups, atomic writes, sha256 hashes.

use std::path::Path;

use async_trait::async_trait;
use lpm_application::error::{AppError, AppResult};
use lpm_application::ports::{AppliedWrite, ConfigFileWriter};
use sha2::{Digest, Sha256};

/// Writes env files on the local filesystem.
#[derive(Debug, Default, Clone)]
pub struct EnvFileWriter;

fn io_err(path: &Path, e: std::io::Error) -> AppError {
    AppError::runtime(format!("{}: {e}", path.display()))
}

/// sha256 hex digest.
pub fn sha256_hex(data: &[u8]) -> String {
    let d = Sha256::digest(data);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

#[async_trait]
impl ConfigFileWriter for EnvFileWriter {
    async fn read(&self, path: &Path) -> AppResult<Option<String>> {
        match tokio::fs::read(path).await {
            Ok(b) => Ok(Some(String::from_utf8_lossy(&b).into_owned())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io_err(path, e)),
        }
    }

    fn diff(&self, old: &str, new: &str, label: &str) -> String {
        similar::TextDiff::from_lines(old, new)
            .unified_diff()
            .context_radius(3)
            .header(&format!("a/{label}"), &format!("b/{label}"))
            .to_string()
    }

    async fn write(&self, path: &Path, content: &str, backup_dir: &Path) -> AppResult<AppliedWrite> {
        let parent = path
            .parent()
            .ok_or_else(|| AppError::validation("file", "has no parent directory"))?;
        if !tokio::fs::try_exists(parent).await.unwrap_or(false) {
            return Err(AppError::validation(
                "file",
                format!("directory {} does not exist", parent.display()),
            ));
        }
        let backup_path = match tokio::fs::read(path).await {
            Ok(original) => {
                tokio::fs::create_dir_all(backup_dir)
                    .await
                    .map_err(|e| io_err(backup_dir, e))?;
                let name = path
                    .file_name()
                    .map(|n| n.to_os_string())
                    .unwrap_or_else(|| "file".into());
                let b = backup_dir.join(name);
                tokio::fs::write(&b, original).await.map_err(|e| io_err(&b, e))?;
                Some(b.to_string_lossy().to_string())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(io_err(path, e)),
        };
        // Atomic replace: write a temp file next to the target, then rename.
        let tmp = parent.join(format!(
            ".{}.lpm-tmp",
            path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()
        ));
        tokio::fs::write(&tmp, content.as_bytes())
            .await
            .map_err(|e| io_err(&tmp, e))?;
        tokio::fs::rename(&tmp, path).await.map_err(|e| io_err(path, e))?;
        Ok(AppliedWrite {
            backup_path,
            hash_after: sha256_hex(content.as_bytes()),
        })
    }

    async fn restore(&self, path: &Path, backup_path: Option<&Path>) -> AppResult<()> {
        match backup_path {
            Some(b) => {
                let data = tokio::fs::read(b).await.map_err(|e| io_err(b, e))?;
                let parent = path.parent().unwrap_or(Path::new("."));
                let tmp = parent.join(".lpm-restore-tmp");
                tokio::fs::write(&tmp, data).await.map_err(|e| io_err(&tmp, e))?;
                tokio::fs::rename(&tmp, path).await.map_err(|e| io_err(path, e))?;
            }
            None => match tokio::fs::remove_file(path).await {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(io_err(path, e)),
            },
        }
        Ok(())
    }

    async fn hash(&self, path: &Path) -> AppResult<Option<String>> {
        match tokio::fs::read(path).await {
            Ok(b) => Ok(Some(sha256_hex(&b))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io_err(path, e)),
        }
    }
}
