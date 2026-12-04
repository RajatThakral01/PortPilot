//! Configuration parsing and validation.
use std::collections::HashMap;

use lpm_server::config::{Config, LogFormat, RuntimeMode};

fn cfg(pairs: &[(&str, &str)]) -> Result<Config, lpm_server::config::ConfigError> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let all: Vec<(String, String)> = map.clone().into_iter().collect();
    Config::from_lookup(&|k| map.get(k).cloned(), &|| all.clone())
}

#[test]
fn native_defaults() {
    let c = cfg(&[
        ("PATH", "/bin"),
        ("SECRET_THING", "x"),
        ("LPM_DATA_DIR", "/tmp/lpm"),
    ])
    .unwrap();
    assert_eq!(c.runtime, RuntimeMode::Native);
    assert_eq!(c.port, 7878);
    assert!(c.host.is_loopback());
    assert_eq!((c.port_range.start, c.port_range.end), (3100, 3999));
    assert_eq!(c.log_format, LogFormat::Pretty);
    assert!(c.env_passthrough.contains_key("PATH"));
    assert!(
        !c.env_passthrough.contains_key("SECRET_THING"),
        "only allowlisted host vars pass through"
    );
    assert!(c.database_url.starts_with("sqlite:///tmp/lpm/lpm.db") || c.database_url.contains("lpm.db"));
}

#[test]
fn docker_defaults_and_requirements() {
    assert!(cfg(&[("LPM_RUNTIME", "docker")])
        .unwrap_err()
        .0
        .contains("LPM_HOST_WORKSPACE_PATH"));
    let c = cfg(&[
        ("LPM_RUNTIME", "docker"),
        ("LPM_HOST_WORKSPACE_PATH", "C:\\code"),
        ("LPM_DOCKER_IMAGE_NODE", "node:20"),
    ])
    .unwrap();
    assert_eq!(c.runtime, RuntimeMode::Docker);
    assert!(!c.host.is_loopback());
    assert_eq!(c.data_dir, std::path::PathBuf::from("/data"));
    assert_eq!(c.workspace_roots, vec![std::path::PathBuf::from("/workspace")]);
    assert_eq!(c.log_format, LogFormat::Json);
    assert_eq!(c.startup_timeout_secs, 120);
    assert_eq!(c.docker_images.get("node").map(String::as_str), Some("node:20"));
    assert!(c.env_passthrough.is_empty());
}

#[test]
fn validation_errors() {
    assert!(cfg(&[("LPM_PORT_RANGE_START", "5000"), ("LPM_PORT_RANGE_END", "4000")]).is_err());
    assert!(cfg(&[("LPM_PORT", "abc")]).is_err());
    assert!(cfg(&[("LPM_HOST", "0.0.0.0")])
        .unwrap_err()
        .0
        .contains("loopback"));
    assert!(cfg(&[("LPM_HOST", "0.0.0.0"), ("LPM_ALLOW_NON_LOOPBACK", "true")]).is_ok());
    assert!(cfg(&[("LPM_API_TOKEN", "short")]).is_err());
    assert!(cfg(&[("LPM_RUNTIME", "k8s")]).is_err());
    assert!(cfg(&[("LPM_SCAN_MAX_DEPTH", "9")]).is_err());
    assert!(cfg(&[("LPM_STOP_ON_EXIT", "maybe")]).is_err());
}

#[test]
fn token_file_is_created_once() {
    let d = tempfile::tempdir().unwrap();
    let a = lpm_server::config::token::load_or_create(d.path(), None).unwrap();
    let b = lpm_server::config::token::load_or_create(d.path(), None).unwrap();
    assert_eq!(a, b);
    assert_eq!(a.len(), 64);
    assert_eq!(
        lpm_server::config::token::load_or_create(d.path(), Some("x".repeat(32).as_str())).unwrap(),
        "x".repeat(32)
    );
}
