//! Native runtime + probe + health against real processes (`lpm-testbin`).
mod common;

use std::time::Duration;

use lpm_adapters::health::NetHealthChecker;
use lpm_adapters::ports::native_probe::probe_sync;
use lpm_adapters::runtime::native::NativeRuntime;
use lpm_application::ports::*;
use lpm_domain::command::CommandSpec;
use lpm_domain::env::EnvMap;
use lpm_domain::event::LogStream;
use lpm_domain::ids::{ProjectId, RunId, ServiceId};
use lpm_domain::service::{Ecosystem, HealthCheck, HealthKind};

fn launch(args: &[&str], port: u16) -> ServiceLaunch {
    let bin = common::testbin();
    let mut env = EnvMap::new();
    env.insert("PORT".into(), port.to_string());
    #[allow(clippy::disallowed_methods)]
    for k in ["SYSTEMROOT", "PATH", "TEMP", "TMP"] {
        if let Ok(v) = std::env::var(k) {
            env.insert(k.into(), v);
        }
    }
    ServiceLaunch {
        service_id: ServiceId::new(),
        project_id: ProjectId::new(),
        run_id: RunId::new(),
        service_name: "t".into(),
        project_root: std::env::temp_dir(),
        working_dir: std::env::temp_dir(),
        command: CommandSpec::new(bin.display().to_string(), args.iter().map(|s| s.to_string())),
        install_command: None,
        env,
        port: Some(port),
        ecosystem: Ecosystem::Other,
        docker_image: None,
    }
}

async fn wait_until(mut f: impl FnMut() -> bool, secs: u64) -> bool {
    for _ in 0..(secs * 20) {
        if f() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

#[tokio::test]
async fn start_health_logs_stop_frees_port() {
    let rt = NativeRuntime::new();
    let port = common::free_port();
    let mut p = rt.start(launch(&[], port)).await.unwrap();
    assert!(p.handle.pid.is_some());
    assert!(
        wait_until(|| probe_sync(port) == ProbeResult::InUse, 10).await,
        "testbin should listen"
    );

    let hc = HealthCheck {
        kind: HealthKind::Http,
        path: Some("/health".into()),
        ..HealthCheck::default()
    };
    let r = NetHealthChecker.check("127.0.0.1", port, &hc).await;
    assert!(r.ok, "{r:?}");

    let mut lines = vec![];
    while let Ok(Some(l)) = tokio::time::timeout(Duration::from_secs(3), p.output.recv()).await {
        lines.push(l);
        if lines.iter().any(|l: &OutputLine| l.stream == LogStream::Stderr)
            && lines.iter().any(|l| l.text.contains("request"))
        {
            break;
        }
    }
    assert!(lines
        .iter()
        .any(|l| l.stream == LogStream::Stdout && l.text == format!("listening on {port}")));
    let err = lines.iter().find(|l| l.stream == LogStream::Stderr).unwrap();
    assert_eq!(err.text, "colored stderr line", "ANSI codes stripped");

    assert!(rt.is_alive(&p.handle).await);
    assert!(rt.usage(&p.handle).await.is_some());
    rt.stop(&p.handle, Duration::from_secs(3)).await.unwrap();
    let exit = tokio::time::timeout(Duration::from_secs(10), p.exit)
        .await
        .unwrap()
        .unwrap();
    let _ = exit.code;
    assert!(!rt.is_alive(&p.handle).await);
    assert!(
        wait_until(|| probe_sync(port) == ProbeResult::Free, 10).await,
        "port freed after stop"
    );
}

#[tokio::test]
async fn stop_kills_whole_process_tree() {
    let rt = NativeRuntime::new();
    let port = common::free_pair();
    let mut p = rt
        .start(launch(&["--spawn-child", "--ignore-sigterm"], port))
        .await
        .unwrap();
    let mut seen = vec![];
    while let Ok(Some(l)) = tokio::time::timeout(Duration::from_secs(3), p.output.recv()).await {
        seen.push(l.text);
        if seen.iter().filter(|t| t.starts_with("listening on")).count() == 2 {
            break;
        }
    }
    assert!(
        wait_until(
            || probe_sync(port) == ProbeResult::InUse && probe_sync(port + 1) == ProbeResult::InUse,
            10
        )
        .await,
        "both listening; output: {seen:?}"
    );
    rt.stop(&p.handle, Duration::from_millis(500)).await.unwrap();
    assert!(
        wait_until(
            || probe_sync(port) == ProbeResult::Free && probe_sync(port + 1) == ProbeResult::Free,
            10
        )
        .await,
        "parent and grandchild must both be gone"
    );
}

#[tokio::test]
async fn crash_reports_exit_code() {
    let rt = NativeRuntime::new();
    let p = rt
        .start(launch(&["--crash-after", "300"], common::free_port()))
        .await
        .unwrap();
    let exit = tokio::time::timeout(Duration::from_secs(10), p.exit)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(exit.code, Some(3));
}

#[tokio::test]
async fn missing_program_and_dir_are_reported() {
    let rt = NativeRuntime::new();
    let mut l = launch(&[], common::free_port());
    l.command.program = "definitely-not-a-real-program-xyz".into();
    assert!(matches!(
        rt.start(l).await.unwrap_err(),
        RuntimeError::ProgramNotFound(_)
    ));
    let mut l = launch(&[], common::free_port());
    l.working_dir = std::env::temp_dir().join("lpm-does-not-exist-123");
    assert!(matches!(
        rt.start(l).await.unwrap_err(),
        RuntimeError::WorkingDirMissing(_)
    ));
}

#[tokio::test]
async fn adopt_requires_matching_start_time() {
    let rt = NativeRuntime::new();
    let p = rt.start(launch(&[], common::free_port())).await.unwrap();
    let mut run = lpm_domain::run::RunRecord {
        id: RunId::new(),
        service_id: p.handle.service_id,
        runtime: "native".into(),
        port: 0,
        pid: p.handle.pid,
        process_start_time: p.handle.process_start_time,
        container_id: None,
        command: CommandSpec::default(),
        log_path: None,
        started_at: lpm_domain::now(),
        ended_at: None,
        exit_code: None,
        end_reason: None,
    };
    let other = NativeRuntime::new();
    assert!(other.adopt(&run).await.is_some());
    run.process_start_time = Some(1);
    assert!(
        NativeRuntime::new().adopt(&run).await.is_none(),
        "pid reuse guard"
    );
    rt.stop(&p.handle, Duration::ZERO).await.unwrap();
}

#[test]
fn probe_detects_listener() {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    assert_eq!(probe_sync(port), ProbeResult::InUse);
    drop(l);
    assert_eq!(probe_sync(port), ProbeResult::Free);
}

#[test]
fn http_status_parsing() {
    assert_eq!(
        lpm_adapters::health::parse_status(b"HTTP/1.1 404 Not Found\r\n"),
        Some(404)
    );
    assert_eq!(lpm_adapters::health::parse_status(b"garbage"), None);
}
