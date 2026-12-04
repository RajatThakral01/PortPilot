//! Default images and per-ecosystem container conventions (deps volume, env).

use std::collections::BTreeMap;

use lpm_domain::command::CommandSpec;
use lpm_domain::service::Ecosystem;

/// Key used in `LPM_DOCKER_IMAGE_<KEY>` overrides.
pub fn ecosystem_key(e: Ecosystem) -> &'static str {
    match e {
        Ecosystem::Node => "node",
        Ecosystem::Python => "python",
        Ecosystem::Rust => "rust",
        Ecosystem::Go => "go",
        Ecosystem::Java => "java",
        Ecosystem::Ruby => "ruby",
        Ecosystem::Php => "php",
        Ecosystem::Other => "other",
    }
}

/// Default image for an ecosystem.
pub fn default_image(e: Ecosystem) -> &'static str {
    match e {
        Ecosystem::Node => "node:22-bookworm-slim",
        Ecosystem::Python => "python:3.12-slim",
        Ecosystem::Rust => "rust:1-slim",
        Ecosystem::Go => "golang:1.23",
        Ecosystem::Java => "eclipse-temurin:21-jdk",
        Ecosystem::Ruby => "ruby:3.3",
        Ecosystem::Php => "php:8.3-cli",
        Ecosystem::Other => "debian:bookworm-slim",
    }
}

/// Picks the image: service override > config override > bun special case > default.
pub fn select_image(
    service_image: Option<&str>,
    overrides: &BTreeMap<String, String>,
    e: Ecosystem,
    program: &str,
) -> String {
    if let Some(i) = service_image.filter(|i| !i.trim().is_empty()) {
        return i.to_string();
    }
    if let Some(i) = overrides.get(ecosystem_key(e)) {
        return i.clone();
    }
    if program == "bun" {
        return "oven/bun:1".into();
    }
    default_image(e).to_string()
}

/// Rewrites commands for the container images (pnpm runs through corepack).
pub fn container_command(c: &CommandSpec) -> Vec<String> {
    let mut out = Vec::with_capacity(c.args.len() + 2);
    if c.program == "pnpm" {
        out.push("corepack".to_string());
        out.push("pnpm".to_string());
    } else {
        out.push(c.program.clone());
    }
    out.extend(c.args.iter().cloned());
    out
}

/// Where the persistent per-service deps volume is mounted, plus env vars
/// that point toolchains at it.
pub fn deps_layout(e: Ecosystem, container_workdir: &str) -> (String, Vec<(String, String)>) {
    match e {
        Ecosystem::Node => (
            format!("{}/node_modules", container_workdir.trim_end_matches('/')),
            vec![],
        ),
        Ecosystem::Python => (
            "/deps".into(),
            vec![
                ("PYTHONUSERBASE".into(), "/deps".into()),
                ("PIP_USER".into(), "1".into()),
                ("PATH".into(), "/deps/bin:/usr/local/bin:/usr/bin:/bin".into()),
            ],
        ),
        Ecosystem::Rust => (
            "/deps".into(),
            vec![
                ("CARGO_TARGET_DIR".into(), "/deps/target".into()),
                ("CARGO_HOME".into(), "/deps/cargo".into()),
            ],
        ),
        Ecosystem::Go => (
            "/deps".into(),
            vec![
                ("GOPATH".into(), "/deps/go".into()),
                ("GOCACHE".into(), "/deps/cache".into()),
            ],
        ),
        Ecosystem::Java => (
            "/deps".into(),
            vec![
                ("MAVEN_OPTS".into(), "-Dmaven.repo.local=/deps/m2".into()),
                ("GRADLE_USER_HOME".into(), "/deps/gradle".into()),
            ],
        ),
        Ecosystem::Ruby => (
            "/deps".into(),
            vec![("BUNDLE_PATH".into(), "/deps/bundle".into())],
        ),
        Ecosystem::Php | Ecosystem::Other => ("/deps".into(), vec![]),
    }
}

/// Lockfiles whose content decides whether the install step must re-run.
pub const LOCKFILES: &[&str] = &[
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lockb",
    "bun.lock",
    "package.json",
    "requirements.txt",
    "poetry.lock",
    "uv.lock",
    "Gemfile.lock",
    "composer.lock",
];
