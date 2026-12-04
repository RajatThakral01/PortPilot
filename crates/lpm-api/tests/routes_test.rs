//! API tests via `tower::ServiceExt::oneshot` against real adapters.
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use lpm_adapters::config::EnvFileWriter;
use lpm_adapters::detect::FsProjectDetector;
use lpm_adapters::events::BroadcastEventBus;
use lpm_adapters::health::NetHealthChecker;
use lpm_adapters::logs::FileLogStore;
use lpm_adapters::ports::NativePortProbe;
use lpm_adapters::runtime::native::NativeRuntime;
use lpm_adapters::sqlite::{connect, SqliteStore};
use lpm_api::AppState;
use lpm_application::{Core, CoreOptions, Ports};
use serde_json::{json, Value};
use tower::ServiceExt;

const TOKEN: &str = "test-token-test-token-test-token-0";
const HOST: &str = "127.0.0.1:7878";

struct Ctx {
    app: axum::Router,
    dir: tempfile::TempDir,
}

async fn ctx(web: bool) -> Ctx {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}?mode=rwc", dir.path().join("t.db").display()).replace('\\', "/");
    let store = Arc::new(SqliteStore::new(connect(&url).await.unwrap()));
    let ports = Ports {
        projects: store.clone(),
        services: store.clone(),
        links: store.clone(),
        runs: store.clone(),
        settings: store.clone(),
        config_changes: store.clone(),
        registry: store.clone(),
        probe: Arc::new(NativePortProbe),
        detector: Arc::new(FsProjectDetector),
        runtime: Arc::new(NativeRuntime::new()),
        logs: Arc::new(FileLogStore::new(None, 100, 1 << 20, 1)),
        health: Arc::new(NetHealthChecker),
        config_writer: Arc::new(EnvFileWriter),
        events: Arc::new(BroadcastEventBus::default()),
        listeners: Arc::new(lpm_adapters::ports::NativeListenerScanner::default()),
        killer: Arc::new(lpm_adapters::killer::SysinfoProcessKiller),
        folders: Arc::new(lpm_adapters::folders::LocalFolderBrowser::new(None)),
    };
    let core = Core::new(ports, CoreOptions::default()).await.unwrap();
    let web_dir = web.then(|| {
        let w = dir.path().join("web");
        std::fs::create_dir_all(w.join("assets")).unwrap();
        std::fs::write(
            w.join("index.html"),
            "<meta name=\"lpm-token\" content=\"__LPM_TOKEN__\">",
        )
        .unwrap();
        std::fs::write(w.join("assets/app.js"), "console.log(1)").unwrap();
        w
    });
    let state = AppState {
        core,
        token: Arc::new(TOKEN.into()),
        allowed_hosts: Arc::new(AppState::default_hosts(7878, &[])),
        web_dir,
        dev_cors_origin: None,
        shutdown: tokio::sync::watch::channel(false).1,
        version: "test",
        stop_server: Arc::new(tokio::sync::Notify::new()),
    };
    Ctx {
        app: lpm_api::router(state),
        dir,
    }
}

async fn call(
    app: &axum::Router,
    method: &str,
    path: &str,
    body: Option<Value>,
    headers: &[(&str, &str)],
) -> (StatusCode, Value, String) {
    let mut b = Request::builder().method(method).uri(path).header("host", HOST);
    if !headers.iter().any(|(k, _)| *k == "x-lpm-token") {
        b = b.header("x-lpm-token", TOKEN);
    }
    for (k, v) in headers {
        b = b.header(*k, *v);
    }
    let req = match body {
        Some(v) => b
            .header("content-type", "application/json")
            .body(Body::from(v.to_string()))
            .unwrap(),
        None => b.body(Body::empty()).unwrap(),
    };
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8_lossy(&bytes).to_string();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null), text)
}

fn node_project(root: &std::path::Path) -> String {
    let p = root.join("proj");
    std::fs::create_dir_all(p.join(".git")).unwrap();
    std::fs::write(
        p.join("package.json"),
        r#"{"name":"p","scripts":{"dev":"node x.js"},"dependencies":{"express":"4"}}"#,
    )
    .unwrap();
    p.display().to_string()
}

#[tokio::test]
async fn security_rules() {
    let c = ctx(true).await;
    // health without token
    let req = Request::get("/healthz")
        .header("host", HOST)
        .body(Body::empty())
        .unwrap();
    assert_eq!(c.app.clone().oneshot(req).await.unwrap().status(), StatusCode::OK);
    // missing token
    let req = Request::get("/api/v1/projects")
        .header("host", HOST)
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        c.app.clone().oneshot(req).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    // wrong token
    let (s, _, _) = call(
        &c.app,
        "GET",
        "/api/v1/projects",
        None,
        &[("x-lpm-token", "nope")],
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    // DNS rebinding: foreign Host, even for static files
    let req = Request::get("/")
        .header("host", "evil.example:7878")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        c.app.clone().oneshot(req).await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    // CSRF: foreign Origin on a mutation
    let (s, v, _) = call(
        &c.app,
        "POST",
        "/api/v1/workspace/scan",
        None,
        &[("origin", "http://evil.example")],
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    assert_eq!(v["error"]["code"], "FORBIDDEN_ORIGIN");
    // same-origin mutation passes the guard (fails later: no roots → 422)
    let (s, _, _) = call(
        &c.app,
        "POST",
        "/api/v1/workspace/scan",
        None,
        &[("origin", "http://127.0.0.1:7878")],
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn static_ui_and_api_404() {
    let c = ctx(true).await;
    let req = Request::get("/projects/123")
        .header("host", HOST)
        .body(Body::empty())
        .unwrap();
    let resp = c.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.headers()["cache-control"], "no-store");
    let html = String::from_utf8(resp.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(
        html.contains(TOKEN) && !html.contains("__LPM_TOKEN__"),
        "SPA route serves index with token"
    );
    let req = Request::get("/assets/app.js")
        .header("host", HOST)
        .body(Body::empty())
        .unwrap();
    let resp = c.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(resp.headers()["cache-control"]
        .to_str()
        .unwrap()
        .contains("immutable"));
    let req = Request::get("/assets/../../etc/passwd.txt")
        .header("host", HOST)
        .body(Body::empty())
        .unwrap();
    assert_ne!(c.app.clone().oneshot(req).await.unwrap().status(), StatusCode::OK);
    let (s, v, _) = call(&c.app, "GET", "/api/v1/nope", None, &[]).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(v["error"]["code"], "NOT_FOUND");
}

#[tokio::test]
async fn project_and_service_crud() {
    let c = ctx(false).await;
    let root = node_project(c.dir.path());
    let (s, p, t) = call(
        &c.app,
        "POST",
        "/api/v1/projects",
        Some(json!({ "root_path": root })),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{t}");
    let pid = p["id"].as_str().unwrap().to_string();
    assert_eq!(p["services"][0]["framework"], "express");
    assert_eq!(p["services"][0]["state"], "stopped");
    let (s, _, _) = call(
        &c.app,
        "POST",
        "/api/v1/projects",
        Some(json!({ "root_path": root })),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT);
    let (s, v, _) = call(
        &c.app,
        "POST",
        "/api/v1/projects",
        Some(json!({ "root_path": "relative" })),
        &[],
    )
    .await;
    assert_eq!(
        (s, v["error"]["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("VALIDATION_ERROR"))
    );

    let (s, list, _) = call(&c.app, "GET", "/api/v1/projects?q=proj", None, &[]).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    let (s, v, _) = call(
        &c.app,
        "PATCH",
        &format!("/api/v1/projects/{pid}"),
        Some(json!({ "name": "Renamed", "tags": ["a"] })),
        &[],
    )
    .await;
    assert_eq!((s, v["name"].as_str()), (StatusCode::OK, Some("Renamed")));
    let (s, _, _) = call(&c.app, "GET", "/api/v1/projects/not-a-uuid", None, &[]).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = call(
        &c.app,
        "GET",
        "/api/v1/projects/01a2196b-0876-752b-9799-09a2fe3e8a90",
        None,
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // services
    let body = json!({ "name": "worker", "kind": "worker", "command": { "program": "node", "args": ["w.js"] }, "port_strategy": { "type": "none" } });
    let (s, w, t) = call(
        &c.app,
        "POST",
        &format!("/api/v1/projects/{pid}/services"),
        Some(body),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{t}");
    assert!(w["url"].is_null());
    let wid = w["id"].as_str().unwrap();
    let (s, _, _) = call(
        &c.app,
        "PATCH",
        &format!("/api/v1/services/{wid}"),
        Some(json!({ "bogus": 1 })),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let (s, v, _) = call(
        &c.app,
        "PATCH",
        &format!("/api/v1/services/{wid}"),
        Some(json!({ "docker_image": null, "env": [{ "key": "A", "value": "1" }] })),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["user_modified"], true);
    let (s, v, _) = call(&c.app, "POST", &format!("/api/v1/services/{wid}/stop"), None, &[]).await;
    assert_eq!(
        (s, v["error"]["code"].as_str()),
        (StatusCode::CONFLICT, Some("INVALID_STATE"))
    );
    let (s, v, _) = call(
        &c.app,
        "GET",
        &format!("/api/v1/services/{wid}/logs?tail=5"),
        None,
        &[],
    )
    .await;
    assert_eq!(
        (s, v["lines"].as_array().map(Vec::len)),
        (StatusCode::OK, Some(0))
    );
    let (s, _, _) = call(&c.app, "DELETE", &format!("/api/v1/services/{wid}"), None, &[]).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, _, _) = call(&c.app, "DELETE", &format!("/api/v1/projects/{pid}"), None, &[]).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn ports_settings_links() {
    let c = ctx(false).await;
    // A port the OS just handed out and released is free (a fixed one may be
    // taken on CI machines).
    let free = std::net::TcpListener::bind("0.0.0.0:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let (s, v, _) = call(
        &c.app,
        "GET",
        &format!("/api/v1/ports/check?port={free}"),
        None,
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["probe"], "free");
    let (s, _, _) = call(&c.app, "GET", "/api/v1/ports/check?port=abc", None, &[]).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = call(
        &c.app,
        "POST",
        "/api/v1/ports/blocklist",
        Some(json!({ "port": 3555, "reason": "mine" })),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let (_, v, _) = call(&c.app, "GET", "/api/v1/ports", None, &[]).await;
    assert_eq!(v["blocklist"][0]["port"], 3555);
    let (s, _, _) = call(&c.app, "DELETE", "/api/v1/ports/blocklist/3555", None, &[]).await;
    assert_eq!(s, StatusCode::NO_CONTENT);

    let (s, v, _) = call(
        &c.app,
        "PATCH",
        "/api/v1/settings",
        Some(json!({ "port_range": { "start": 5000, "end": 4000 } })),
        &[],
    )
    .await;
    assert_eq!(
        (s, v["error"]["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("VALIDATION_ERROR"))
    );
    let (s, v, _) = call(
        &c.app,
        "PATCH",
        "/api/v1/settings",
        Some(json!({ "theme": "dark" })),
        &[],
    )
    .await;
    assert_eq!(
        (s, v["theme"].as_str(), v["runtime"].as_str()),
        (StatusCode::OK, Some("dark"), Some("native"))
    );
    let root = c.dir.path().display().to_string();
    let (s, r, _) = call(
        &c.app,
        "POST",
        "/api/v1/settings/workspace-roots",
        Some(json!({ "path": root })),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let (s, _, _) = call(
        &c.app,
        "POST",
        "/api/v1/settings/workspace-roots",
        Some(json!({ "path": root })),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT);
    let (s, _, _) = call(
        &c.app,
        "DELETE",
        &format!("/api/v1/settings/workspace-roots/{}", r["id"].as_str().unwrap()),
        None,
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::NO_CONTENT);

    // link between two services of a registered project
    let proj = node_project(c.dir.path());
    let (_, p, _) = call(
        &c.app,
        "POST",
        "/api/v1/projects",
        Some(json!({ "root_path": proj })),
        &[],
    )
    .await;
    let pid = p["id"].as_str().unwrap();
    let api_id = p["services"][0]["id"].as_str().unwrap().to_string();
    let body =
        json!({ "name": "web", "kind": "frontend", "command": { "program": "node", "args": ["w.js"] } });
    let (_, w, _) = call(
        &c.app,
        "POST",
        &format!("/api/v1/projects/{pid}/services"),
        Some(body),
        &[],
    )
    .await;
    let link = json!({ "consumer_service_id": w["id"], "provider_service_id": api_id, "env_var": "API_URL" });
    let (s, l, t) = call(
        &c.app,
        "POST",
        &format!("/api/v1/projects/{pid}/links"),
        Some(link.clone()),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{t}");
    assert_eq!(l["status"], "active");
    let (s, _, _) = call(
        &c.app,
        "POST",
        &format!("/api/v1/projects/{pid}/links"),
        Some(link),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT);
    let (_, env, _) = call(
        &c.app,
        "GET",
        &format!("/api/v1/services/{}/env", w["id"].as_str().unwrap()),
        None,
        &[],
    )
    .await;
    assert!(env["computed"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["key"] == "API_URL" && e["source"] == "link"));
    let (s, pv, t) = call(
        &c.app,
        "POST",
        &format!("/api/v1/services/{}/config/preview", w["id"].as_str().unwrap()),
        None,
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{t}");
    assert_eq!(pv["changed"], true);
}

#[tokio::test]
async fn listeners_endpoint_lists_host_ports() {
    let c = ctx(false).await;
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let (s, v, t) = call(&c.app, "GET", "/api/v1/ports/listeners", None, &[]).await;
    assert_eq!(s, StatusCode::OK, "{t}");
    let items = v["items"].as_array().unwrap();
    let me = items.iter().find(|i| i["port"] == port).expect("own listener");
    assert_eq!(me["pid"], std::process::id());
    assert_eq!(me["managed_by"], Value::Null);
    assert!(v["scanned_at"].is_string());
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[tokio::test]
async fn check_port_folder_picker_and_runner_over_http() {
    let c = ctx(false).await;
    // Check port names the process that holds it (this test process).
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let (s, v, t) = call(
        &c.app,
        "GET",
        &format!("/api/v1/ports/check?port={port}"),
        None,
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{t}");
    assert_eq!(v["holder"]["pid"], std::process::id());
    assert!(
        v["summary"]
            .as_str()
            .unwrap()
            .contains(&format!("(pid {})", std::process::id())),
        "{t}"
    );
    drop(l);

    // Folder browser: start page, then a real folder.
    let (s, v, t) = call(&c.app, "GET", "/api/v1/fs/folders", None, &[]).await;
    assert_eq!(s, StatusCode::OK, "{t}");
    assert_eq!(v["path"], Value::Null);
    let proj = node_project(c.dir.path());
    let (s, v, t) = call(
        &c.app,
        "GET",
        &format!(
            "/api/v1/fs/folders?path={}",
            enc(&c.dir.path().display().to_string())
        ),
        None,
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{t}");
    let e = v["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "proj")
        .expect("proj listed");
    assert_eq!(e["is_project"], true);

    // Resolve validates the name; run-folder refuses folders with nothing runnable.
    let (s, _, _) = call(
        &c.app,
        "POST",
        "/api/v1/fs/resolve",
        Some(json!({ "name": "../x", "entries": [] })),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let empty = c.dir.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let (s, v, _) = call(
        &c.app,
        "POST",
        "/api/v1/runner/folder",
        Some(json!({ "path": empty.display().to_string() })),
        &[],
    )
    .await;
    assert_eq!(
        (s, v["error"]["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("VALIDATION_ERROR"))
    );
    let (s, v, t) = call(
        &c.app,
        "PATCH",
        "/api/v1/settings",
        Some(json!({ "theme": "dark" })),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{t}");
    let _ = (v, proj);

    // Protected flag round-trips through the service API.
    let (s, p, t) = call(
        &c.app,
        "POST",
        "/api/v1/projects",
        Some(json!({ "root_path": node_project_named(c.dir.path(), "guarded") })),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{t}");
    let sid = p["services"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(p["services"][0]["protected"], false);
    let (s, sv, t) = call(
        &c.app,
        "PATCH",
        &format!("/api/v1/services/{sid}"),
        Some(json!({ "protected": true })),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{t}");
    assert_eq!(sv["protected"], true);
}

fn node_project_named(root: &std::path::Path, name: &str) -> String {
    let p = root.join(name);
    std::fs::create_dir_all(&p).unwrap();
    std::fs::write(
        p.join("package.json"),
        r#"{"name":"g","scripts":{"dev":"node x.js"},"dependencies":{"express":"4"}}"#,
    )
    .unwrap();
    p.display().to_string()
}

#[tokio::test]
async fn single_user_settings_kill_and_stop_all_over_http() {
    let c = ctx(false).await;
    let same_origin = ("origin", "http://127.0.0.1:7878");

    // The install token alone gives full access: no sign-in, no roles.
    let (s, v, _) = call(
        &c.app,
        "PATCH",
        "/api/v1/settings",
        Some(json!({ "scan_depth": 4 })),
        &[same_origin],
    )
    .await;
    assert_eq!((s, v["scan_depth"].as_u64()), (StatusCode::OK, Some(4)));

    // Account, session and audit endpoints are gone.
    for (method, path) in [
        ("GET", "/api/v1/auth/status"),
        ("POST", "/api/v1/auth/login"),
        ("POST", "/api/v1/auth/setup"),
        ("GET", "/api/v1/users"),
        ("GET", "/api/v1/audit"),
    ] {
        let (s, _, _) = call(&c.app, method, path, None, &[same_origin]).await;
        assert!(
            s == StatusCode::NOT_FOUND || s == StatusCode::METHOD_NOT_ALLOWED,
            "{method} {path}: {s}"
        );
    }

    // Projects carry no owner.
    let ws = c.dir.path().join("ws");
    let root = node_project_named(&ws, "solo");
    let (s, p, t) = call(
        &c.app,
        "POST",
        "/api/v1/projects",
        Some(json!({ "root_path": root })),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{t}");
    assert!(p.get("owner_id").is_none() && p.get("owner_name").is_none());
    let (s, _, t) = call(
        &c.app,
        "PATCH",
        &format!("/api/v1/projects/{}", p["id"].as_str().unwrap()),
        Some(json!({ "owner_id": null })),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "owner_id is unknown: {t}");

    // Kill switch on a free port, Stop all with and without confirmation.
    let free = std::net::TcpListener::bind("0.0.0.0:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let (s, _, _) = call(&c.app, "POST", &format!("/api/v1/ports/{free}/kill"), None, &[]).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, v, _) = call(&c.app, "POST", "/api/v1/system/emergency-stop", None, &[]).await;
    assert_eq!(
        (s, v["error"]["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("VALIDATION_ERROR")),
        "Stop all without the STOP confirmation is refused"
    );
    let (s, v, t) = call(
        &c.app,
        "POST",
        "/api/v1/system/emergency-stop",
        Some(json!({ "confirm": "STOP" })),
        &[],
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{t}");
    assert_eq!(v["stopped"], 0);
    assert!(v.get("scope").is_none());
    assert!(v["skipped_protected"].is_array() && v["still_running"].is_array());

    // The kill switch keeps the CSRF guard.
    let (s, _, _) = call(
        &c.app,
        "POST",
        &format!("/api/v1/ports/{free}/kill"),
        None,
        &[("origin", "http://evil.example")],
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}
