//! Maps paths as LPM sees them (inside its container, e.g. `/workspace/shop`)
//! to host paths the Docker daemon can bind-mount (e.g. `C:/Users/me/code/shop`).

use std::path::Path;

/// Container ↔ host path mapping for the mounted workspace.
#[derive(Debug, Clone)]
pub struct PathMapper {
    host_root: String,
    container_root: String,
}

impl PathMapper {
    /// `host_root` is `LPM_HOST_WORKSPACE_PATH`, `container_root` the mount point.
    pub fn new(host_root: &str, container_root: &Path) -> Self {
        let host = host_root.trim().replace('\\', "/");
        let host = host.trim_end_matches('/').to_string();
        let container = container_root
            .to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_string();
        Self {
            host_root: host,
            container_root: container,
        }
    }

    /// Host path for a container path; `None` if it is outside the mount.
    pub fn to_host(&self, container_path: &Path) -> Option<String> {
        let p = container_path.to_string_lossy().replace('\\', "/");
        let rel = if p == self.container_root {
            ""
        } else {
            p.strip_prefix(&format!("{}/", self.container_root))?
        };
        if rel.split('/').any(|s| s == "..") {
            return None;
        }
        Some(if rel.is_empty() {
            self.host_root.clone()
        } else {
            format!("{}/{}", self.host_root, rel)
        })
    }
}
