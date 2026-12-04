//! Docker adapter tests. Pure helpers always run; tests that need a Docker
//! daemon are `#[ignore]` (run with `cargo test -- --ignored` and Docker up).
#![cfg(feature = "docker")]

use std::collections::BTreeMap;
use std::path::Path;

use lpm_adapters::runtime::docker::images::{container_command, deps_layout, select_image};
use lpm_adapters::runtime::docker::path_mapper::PathMapper;
use lpm_domain::command::CommandSpec;
use lpm_domain::service::Ecosystem;

#[test]
fn path_mapping_unix_and_windows_hosts() {
    let m = PathMapper::new("/Users/me/code/", Path::new("/workspace"));
    assert_eq!(
        m.to_host(Path::new("/workspace/shop/web")).as_deref(),
        Some("/Users/me/code/shop/web")
    );
    assert_eq!(
        m.to_host(Path::new("/workspace")).as_deref(),
        Some("/Users/me/code")
    );
    assert_eq!(m.to_host(Path::new("/workspacex/a")), None);
    assert_eq!(m.to_host(Path::new("/etc")), None);
    assert_eq!(m.to_host(Path::new("/workspace/../etc")), None);
    let w = PathMapper::new("C:\\Users\\me\\code", Path::new("/workspace"));
    assert_eq!(
        w.to_host(Path::new("/workspace/shop")).as_deref(),
        Some("C:/Users/me/code/shop")
    );
}

#[test]
fn image_selection_and_commands() {
    let mut o = BTreeMap::new();
    assert_eq!(
        select_image(None, &o, Ecosystem::Node, "npm"),
        "node:22-bookworm-slim"
    );
    assert_eq!(select_image(None, &o, Ecosystem::Node, "bun"), "oven/bun:1");
    o.insert("python".to_string(), "python:3.11".to_string());
    assert_eq!(select_image(None, &o, Ecosystem::Python, "python"), "python:3.11");
    assert_eq!(
        select_image(Some("custom:1"), &o, Ecosystem::Python, "python"),
        "custom:1"
    );
    assert_eq!(
        container_command(&CommandSpec::new("pnpm", ["run", "dev"])),
        vec!["corepack", "pnpm", "run", "dev"]
    );
    assert_eq!(
        container_command(&CommandSpec::new("npm", ["run", "dev"])),
        vec!["npm", "run", "dev"]
    );
    let (target, env) = deps_layout(Ecosystem::Node, "/app/web");
    assert_eq!(target, "/app/web/node_modules");
    assert!(env.is_empty());
    let (target, env) = deps_layout(Ecosystem::Python, "/app");
    assert_eq!(target, "/deps");
    assert!(env.iter().any(|(k, v)| k == "PYTHONUSERBASE" && v == "/deps"));
}

#[tokio::test]
#[ignore = "requires a running Docker daemon"]
async fn docker_daemon_reachable() {
    let d = bollard::Docker::connect_with_local_defaults().unwrap();
    d.ping().await.expect("docker ping");
}
