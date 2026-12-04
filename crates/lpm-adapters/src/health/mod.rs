//! TCP / HTTP health checks over plain sockets (dev servers speak HTTP/1.1).

use std::time::{Duration, Instant};

use async_trait::async_trait;
use lpm_application::ports::{HealthChecker, HealthResult};
use lpm_domain::service::{HealthCheck, HealthKind};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Probes services with a TCP connect or a minimal HTTP GET.
/// For `127.0.0.1` it falls back to `[::1]` (dev servers bound to `localhost`
/// may listen on IPv6 only).
#[derive(Debug, Default, Clone)]
pub struct NetHealthChecker;

async fn connect(host: &str, port: u16, timeout: Duration) -> Result<TcpStream, String> {
    let mut hosts = vec![host.to_string()];
    if host == "127.0.0.1" || host == "localhost" {
        hosts = vec!["127.0.0.1".into(), "::1".into()];
    }
    let mut last = String::from("connection failed");
    for h in hosts {
        let addr = if h.contains(':') {
            format!("[{h}]:{port}")
        } else {
            format!("{h}:{port}")
        };
        match tokio::time::timeout(timeout, TcpStream::connect(&addr)).await {
            Ok(Ok(s)) => return Ok(s),
            Ok(Err(e)) => last = e.to_string(),
            Err(_) => last = "timeout".into(),
        }
    }
    Err(last)
}

/// Parses the status code from an HTTP/1.x status line.
pub fn parse_status(buf: &[u8]) -> Option<u16> {
    let line = std::str::from_utf8(buf).ok()?.lines().next()?;
    let mut parts = line.split_whitespace();
    let proto = parts.next()?;
    if !proto.starts_with("HTTP/") {
        return None;
    }
    parts.next()?.parse().ok()
}

async fn http_get(stream: &mut TcpStream, host: &str, port: u16, path: &str) -> Result<u16, String> {
    let req = format!("GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nUser-Agent: lpm-health\r\nAccept: */*\r\nConnection: close\r\n\r\n");
    stream
        .write_all(req.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 512];
    let mut read = 0;
    while read < 16 {
        let n = stream.read(&mut buf[read..]).await.map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        read += n;
    }
    parse_status(&buf[..read]).ok_or_else(|| "invalid HTTP response".to_string())
}

#[async_trait]
impl HealthChecker for NetHealthChecker {
    async fn check(&self, host: &str, port: u16, check: &HealthCheck) -> HealthResult {
        let start = Instant::now();
        let timeout = Duration::from_secs(check.timeout_secs.max(1) as u64);
        let result: Result<(), String> = async {
            let mut s = connect(host, port, timeout).await?;
            if check.kind == HealthKind::Http {
                let path = check.path.as_deref().unwrap_or("/");
                let code = tokio::time::timeout(timeout, http_get(&mut s, host, port, path))
                    .await
                    .map_err(|_| "timeout".to_string())??;
                if code >= 500 {
                    return Err(format!("HTTP {code}"));
                }
            }
            Ok(())
        }
        .await;
        let latency_ms = start.elapsed().as_millis() as u64;
        match result {
            Ok(()) => HealthResult {
                ok: true,
                latency_ms,
                error: None,
            },
            Err(e) => HealthResult {
                ok: false,
                latency_ms,
                error: Some(e),
            },
        }
    }
}
