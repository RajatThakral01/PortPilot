//! Install token: 32 random bytes (hex), stored in `<data_dir>/token`.

use std::io;
use std::path::Path;

use rand::RngCore;

/// Returns the override, or the stored token, or creates a new one.
pub fn load_or_create(data_dir: &Path, override_token: Option<&str>) -> io::Result<String> {
    if let Some(t) = override_token {
        return Ok(t.to_string());
    }
    let path = data_dir.join("token");
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let t = existing.trim().to_string();
        if t.len() >= 32 {
            return Ok(t);
        }
    }
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    std::fs::create_dir_all(data_dir)?;
    std::fs::write(&path, &token)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(token)
}
