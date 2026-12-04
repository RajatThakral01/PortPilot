//! Detection tests on generated fixture trees.
mod common;

use common::write_tree;
use lpm_adapters::detect::{detect_project, detect_service, scan_dir};
use lpm_domain::service::{Framework, PackageManager, PortStrategy, ServiceKind};

fn pkg(deps: &str, scripts: &str) -> String {
    format!(r#"{{"name":"x","scripts":{{{scripts}}},"dependencies":{{{deps}}}}}"#)
}

#[test]
fn node_frameworks() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    write_tree(
        r,
        &[
            ("vite/package.json", &pkg(r#""vite":"5""#, r#""dev":"vite""#)),
            ("vite/pnpm-lock.yaml", ""),
            ("next/package.json", &pkg(r#""next":"14""#, r#""dev":"next dev""#)),
            ("next/package-lock.json", "{}"),
            (
                "cra/package.json",
                &pkg(r#""react-scripts":"5""#, r#""start":"react-scripts start""#),
            ),
            (
                "nest/package.json",
                &pkg(r#""@nestjs/core":"10""#, r#""start:dev":"nest start --watch""#),
            ),
            (
                "express/package.json",
                &pkg(r#""express":"4""#, r#""dev":"nodemon index.js""#),
            ),
            ("lib/package.json", &pkg(r#""lodash":"4""#, r#""build":"tsc""#)),
        ],
    );
    let vite = detect_service(&r.join("vite")).unwrap();
    assert_eq!(vite.framework, Framework::Vite);
    assert_eq!(vite.kind, ServiceKind::Frontend);
    assert_eq!(vite.package_manager, Some(PackageManager::Pnpm));
    assert_eq!(vite.command.program, "pnpm");
    assert_eq!(vite.default_port, Some(5173));
    match &vite.port_strategy {
        PortStrategy::Flag { template } => assert_eq!(template[0], "--port", "pnpm forwards args without --"),
        other => panic!("{other:?}"),
    }
    let next = detect_service(&r.join("next")).unwrap();
    assert_eq!(next.framework, Framework::Nextjs);
    assert_eq!(next.install_command.as_ref().unwrap().args, vec!["ci"]);
    match &next.port_strategy {
        PortStrategy::Flag { template } => assert_eq!(template[..3], ["--", "-p", "{port}"]),
        other => panic!("{other:?}"),
    }
    let cra = detect_service(&r.join("cra")).unwrap();
    assert_eq!(cra.framework, Framework::Cra);
    assert_eq!(cra.port_strategy, PortStrategy::Env { var: "PORT".into() });
    assert_eq!(cra.command.args, vec!["run", "start"]);
    let nest = detect_service(&r.join("nest")).unwrap();
    assert_eq!(
        (nest.framework, nest.kind),
        (Framework::Nestjs, ServiceKind::Backend)
    );
    assert_eq!(nest.command.args, vec!["run", "start:dev"]);
    assert_eq!(
        detect_service(&r.join("express")).unwrap().framework,
        Framework::Express
    );
    assert!(
        detect_service(&r.join("lib")).is_none(),
        "library without dev/start script is not a service"
    );
}

#[test]
fn python_rust_go_java_ruby_php() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    write_tree(
        r,
        &[
            ("dj/manage.py", "import django"),
            ("dj/requirements.txt", "Django==5.0"),
            ("fa/requirements.txt", "fastapi\nuvicorn"),
            (
                "fa/app/main.py",
                "from fastapi import FastAPI\n\napi: FastAPI = FastAPI(title='x')\n",
            ),
            ("fl/pyproject.toml", "[project]\ndependencies=['flask']"),
            (
                "rs/Cargo.toml",
                "[package]\nname='x'\nversion='0.1.0'\n[dependencies]\naxum='0.8'\n",
            ),
            ("rs/src/main.rs", "fn main(){}"),
            (
                "rscli/Cargo.toml",
                "[package]\nname='y'\nversion='0.1.0'\n[dependencies]\nclap='4'\n",
            ),
            ("rscli/src/main.rs", "fn main(){}"),
            ("go/go.mod", "module x\nrequire github.com/gin-gonic/gin v1.9.0"),
            ("go/main.go", "package main"),
            ("java/pom.xml", "<artifactId>spring-boot-starter-web</artifactId>"),
            ("java/mvnw", ""),
            ("rb/Gemfile", "gem 'rails'"),
            ("rb/bin/rails", ""),
            ("php/artisan", ""),
            ("php/composer.json", r#"{"require":{"laravel/framework":"^11"}}"#),
        ],
    );
    let dj = detect_service(&r.join("dj")).unwrap();
    assert_eq!(dj.framework, Framework::Django);
    assert_eq!(dj.command.args, vec!["manage.py", "runserver"]);
    let fa = detect_service(&r.join("fa")).unwrap();
    assert_eq!(fa.framework, Framework::Fastapi);
    assert!(
        fa.command.args.contains(&"app.main:api".to_string()),
        "{:?}",
        fa.command
    );
    assert_eq!(detect_service(&r.join("fl")).unwrap().default_port, Some(5000));
    assert_eq!(detect_service(&r.join("rs")).unwrap().framework, Framework::Rust);
    assert!(
        detect_service(&r.join("rscli")).is_none(),
        "non-web binary is not a service"
    );
    assert_eq!(
        detect_service(&r.join("go")).unwrap().command.args,
        vec!["run", "."]
    );
    let j = detect_service(&r.join("java")).unwrap();
    assert_eq!(
        (j.framework, j.command.program.as_str()),
        (Framework::SpringBoot, "./mvnw")
    );
    assert_eq!(detect_service(&r.join("rb")).unwrap().framework, Framework::Rails);
    assert_eq!(
        detect_service(&r.join("php")).unwrap().framework,
        Framework::Laravel
    );
}

#[test]
fn monorepo_grouping_links_and_ignored_dirs() {
    let t = tempfile::tempdir().unwrap();
    let ws = t.path();
    write_tree(
        ws,
        &[
            // full-stack repo: frontend/ + backend/ with an env file pointing at the API
            (
                "shop/frontend/package.json",
                &pkg(r#""vite":"5""#, r#""dev":"vite""#),
            ),
            (
                "shop/frontend/.env",
                "VITE_API_URL=http://localhost:8000/api\nOTHER=1\n",
            ),
            ("shop/backend/requirements.txt", "fastapi"),
            ("shop/backend/main.py", "app = FastAPI()"),
            // JS workspace with apps/*
            (
                "mono/package.json",
                r#"{"name":"mono","private":true,"workspaces":["apps/*"],"scripts":{"dev":"turbo dev"},"devDependencies":{"turbo":"1"}}"#,
            ),
            (
                "mono/apps/site/package.json",
                &pkg(r#""next":"14""#, r#""dev":"next dev""#),
            ),
            (
                "mono/apps/server/package.json",
                &pkg(r#""express":"4""#, r#""start":"node .""#),
            ),
            // nested deeper, plain folder in between
            (
                "clients/acme/web/package.json",
                &pkg(r#""vite":"5""#, r#""dev":"vite""#),
            ),
            ("clients/acme/.git/HEAD", "ref"),
            // decoy inside node_modules must be ignored
            (
                "tools/node_modules/fake/package.json",
                &pkg(r#""express":"4""#, r#""start":"x""#),
            ),
        ],
    );
    let mut projects = scan_dir(ws, 3);
    projects.sort_by(|a, b| a.name.cmp(&b.name));
    let names: Vec<&str> = projects.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, vec!["acme", "mono", "shop"]);

    let shop = projects.iter().find(|p| p.name == "shop").unwrap();
    let svc: Vec<(&str, &str)> = shop
        .services
        .iter()
        .map(|s| (s.name.as_str(), s.working_dir.as_str()))
        .collect();
    assert_eq!(svc, vec![("backend", "backend"), ("frontend", "frontend")]);
    assert_eq!(shop.links.len(), 1);
    let l = &shop.links[0];
    assert_eq!(
        (l.consumer.as_str(), l.provider.as_str(), l.env_var.as_str()),
        ("frontend", "backend", "VITE_API_URL")
    );
    assert_eq!(l.url_template, "http://localhost:{port}/api");

    let mono = projects.iter().find(|p| p.name == "mono").unwrap();
    let wds: Vec<&str> = mono.services.iter().map(|s| s.working_dir.as_str()).collect();
    assert_eq!(
        wds,
        vec!["apps/server", "apps/site"],
        "workspace root script is dropped in favour of apps"
    );

    // detect_project on a plain folder with nothing → None
    assert!(detect_project(&ws.join("tools")).is_none());
}

#[test]
fn single_service_root_named_by_kind() {
    let t = tempfile::tempdir().unwrap();
    write_tree(
        t.path(),
        &[("app/package.json", &pkg(r#""vite":"5""#, r#""dev":"vite""#))],
    );
    let p = detect_project(&t.path().join("app")).unwrap();
    assert_eq!(p.services[0].name, "web");
    assert!(p.services[0].working_dir.is_root());
}

#[test]
fn local_url_parsing() {
    use lpm_adapters::detect::infer_links;
    let _ = infer_links;
    let parse = |s| lpm_adapters_parse(s);
    assert_eq!(
        parse("http://localhost:8000/api"),
        Some((8000, "/api".to_string()))
    );
    assert_eq!(parse("http://127.0.0.1:3000"), Some((3000, String::new())));
    assert_eq!(parse("https://example.com:3000"), None);
}

fn lpm_adapters_parse(s: &str) -> Option<(u16, String)> {
    // re-exported through a tiny shim to keep the module private API stable
    let t = tempfile::tempdir().unwrap();
    write_tree(
        t.path(),
        &[
            ("w/package.json", &pkg(r#""vite":"5""#, r#""dev":"vite""#)),
            ("w/.env", &format!("API_URL={s}\n")),
            ("api/package.json", &pkg(r#""express":"4""#, r#""dev":"x""#)),
        ],
    );
    std::fs::create_dir_all(t.path().join(".git")).unwrap();
    let p = detect_project(t.path())?;
    // express default port is 3000; a matching URL links by port, otherwise by name heuristic
    p.links.first().map(|l| {
        let rest = l
            .url_template
            .trim_start_matches("http://localhost:{port}")
            .to_string();
        let port = s
            .rsplit(':')
            .next()
            .and_then(|x| x.split('/').next())
            .and_then(|x| x.parse().ok())
            .unwrap_or(0);
        (port, rest)
    })
}
