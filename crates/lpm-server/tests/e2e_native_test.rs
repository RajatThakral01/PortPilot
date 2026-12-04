//! End-to-end backend check: boot the real server, register
//! a project whose service is `lpm-testbin`, start it over HTTP, observe the
//! WebSocket state change, hit the service, stop it, verify the port is free.
use std::collections::HashMap;
use std::time::Duration;

use futures::{SinkExt, StreamExt};
use lpm_server::config::Config;
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

const TOKEN: &str = "e2e-token-e2e-token-e2e-token-e2e-0";

fn testbin() -> std::path::PathBuf {
    let name = if cfg!(windows) {
        "lpm-testbin.exe"
    } else {
        "lpm-testbin"
    };
    let find = || {
        std::env::current_exe()
            .unwrap()
            .ancestors()
            .map(|a| a.join(name))
            .find(|p| p.is_file())
    };
    if let Some(p) = find() {
        return p;
    }
    #[allow(clippy::disallowed_methods)]
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    assert!(std::process::Command::new(cargo)
        .args(["build", "-p", "lpm-testbin"])
        .status()
        .unwrap()
        .success());
    find().unwrap()
}

async fn http(method: &str, port: u16, path: &str, body: Option<Value>) -> (u16, Value) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let body = body.map(|b| b.to_string()).unwrap_or_default();
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-LPM-Token: {TOKEN}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    let text = String::from_utf8_lossy(&buf).to_string();
    let status: u16 = text.split_whitespace().nth(1).unwrap().parse().unwrap();
    let body = text.split("\r\n\r\n").nth(1).unwrap_or("");
    // chunked bodies: take the JSON between the first '{' and the last '}'
    let json = match (body.find('{'), body.rfind('}')) {
        (Some(a), Some(b)) => serde_json::from_str(&body[a..=b]).unwrap_or(Value::Null),
        _ => Value::Null,
    };
    (status, json)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn full_stack_native_flow() {
    let data = tempfile::tempdir().unwrap();
    let proj = data.path().join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut env: HashMap<String, String> = HashMap::new();
    env.insert("LPM_DATA_DIR".into(), data.path().join("d").display().to_string());
    env.insert("LPM_PORT".into(), port.to_string());
    env.insert("LPM_API_TOKEN".into(), TOKEN.into());
    env.insert("LPM_STOP_GRACE_SECS".into(), "1".into());
    #[allow(clippy::disallowed_methods)]
    for k in ["PATH", "SYSTEMROOT", "TEMP", "TMP"] {
        if let Ok(v) = std::env::var(k) {
            env.insert(k.into(), v);
        }
    }
    let all: Vec<(String, String)> = env.clone().into_iter().collect();
    let config = Config::from_lookup(&|k| env.get(k).cloned(), &|| all.clone()).unwrap();
    let app = lpm_server::bootstrap::build(&config).await.unwrap();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(lpm_server::serve(listener, app, async {
        let _ = stop_rx.await;
    }));

    // project + service
    let (s, p) = http(
        "POST",
        port,
        "/api/v1/projects",
        Some(json!({ "root_path": proj.display().to_string(), "allow_empty": true })),
    )
    .await;
    assert_eq!(s, 201, "{p}");
    let pid = p["id"].as_str().unwrap().to_string();
    let svc = json!({
        "name": "api", "kind": "backend",
        "command": { "program": testbin().display().to_string(), "args": [] },
        "port_strategy": { "type": "env", "var": "PORT" },
        "health_check": { "type": "http", "path": "/health", "interval_secs": 1, "timeout_secs": 1, "startup_timeout_secs": 20 }
    });
    let (s, sv) = http(
        "POST",
        port,
        &format!("/api/v1/projects/{pid}/services"),
        Some(svc),
    )
    .await;
    assert_eq!(s, 201, "{sv}");
    let sid = sv["id"].as_str().unwrap().to_string();

    // websocket
    let mut req = format!("ws://127.0.0.1:{port}/api/v1/events")
        .into_client_request()
        .unwrap();
    req.headers_mut()
        .insert("Origin", format!("http://127.0.0.1:{port}").parse().unwrap());
    let (mut ws, _) = tokio_tungstenite::connect_async(req).await.unwrap();
    ws.send(Message::Text(
        json!({ "type": "auth", "token": TOKEN }).to_string().into(),
    ))
    .await
    .unwrap();
    let hello = ws.next().await.unwrap().unwrap();
    assert!(hello.to_text().unwrap().contains("hello"));
    ws.send(Message::Text(
        json!({ "type": "subscribe_logs", "service_ids": [sid] })
            .to_string()
            .into(),
    ))
    .await
    .unwrap();

    // start
    let (s, started) = http("POST", port, &format!("/api/v1/services/{sid}/start"), None).await;
    assert_eq!(s, 202, "{started}");
    let svc_port = started["port"].as_u64().unwrap() as u16;
    assert!((3100..=3999).contains(&svc_port));

    let mut running = false;
    let mut got_log = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while tokio::time::Instant::now() < deadline && !(running && got_log) {
        let Ok(Some(Ok(msg))) = tokio::time::timeout(Duration::from_secs(5), ws.next()).await else {
            continue;
        };
        let v: Value = serde_json::from_str(msg.to_text().unwrap_or("{}")).unwrap_or(Value::Null);
        if v["type"] == "service.state_changed" && v["data"]["to"] == "running" {
            running = true;
        }
        if v["type"] == "service.log" && v["data"]["lines"].to_string().contains("listening on") {
            got_log = true;
        }
    }
    assert!(running, "WS reported running");
    assert!(got_log, "WS streamed logs");

    // the service answers on its allocated port
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", svc_port))
        .await
        .unwrap();
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    s.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").await.unwrap();
    let mut b = [0u8; 64];
    let n = s.read(&mut b).await.unwrap();
    assert!(String::from_utf8_lossy(&b[..n]).starts_with("HTTP/1.1 200"));

    // unauthenticated WS is rejected
    let req = format!("ws://127.0.0.1:{port}/api/v1/events")
        .into_client_request()
        .unwrap();
    let (mut bad, _) = tokio_tungstenite::connect_async(req).await.unwrap();
    bad.send(Message::Text(
        json!({ "type": "auth", "token": "wrong" }).to_string().into(),
    ))
    .await
    .unwrap();
    match bad.next().await {
        Some(Ok(Message::Close(Some(f)))) => assert_eq!(u16::from(f.code), 4401),
        other => panic!("expected close 4401, got {other:?}"),
    }

    // stop via project, port gets freed
    let (s, _) = http("POST", port, &format!("/api/v1/projects/{pid}/stop"), None).await;
    assert_eq!(s, 202);
    let mut stopped = false;
    for _ in 0..100 {
        let (_, v) = http("GET", port, &format!("/api/v1/services/{sid}"), None).await;
        if v["state"] == "stopped" {
            stopped = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(stopped);
    assert!(
        std::net::TcpListener::bind(("127.0.0.1", svc_port)).is_ok(),
        "port free after stop"
    );
    let (_, runs) = http("GET", port, &format!("/api/v1/services/{sid}/runs"), None).await;
    assert_eq!(runs["items"][0]["end_reason"], "stopped");

    let _ = stop_tx.send(());
    tokio::time::timeout(Duration::from_secs(20), server)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}
