//! Lifecycle + supervisor tests (virtual time).
mod support;

use lpm_application::usecases::{LinkPatch, ServicePatch};
use lpm_application::ErrorKind;
use lpm_domain::link::LinkStatus;
use lpm_domain::service::RestartPolicy;
use lpm_domain::state::RuntimeState;
use support::*;

fn root(name: &str) -> String {
    if cfg!(windows) {
        format!("C:\\ws\\{name}")
    } else {
        format!("/ws/{name}")
    }
}

#[tokio::test(start_paused = true)]
async fn start_ready_stop_keeps_sticky_port() {
    let h = harness().await;
    let p = fullstack(&h, &root("shop")).await;
    let api = svc_id(&p, "api");
    let v = h.core.start_service(api).await.unwrap();
    assert_eq!(
        v.port,
        Some(3160),
        "framework default inside the range is preferred"
    );
    wait_state(&h, api, RuntimeState::Running).await;
    let v = h.core.stop_service(api, true, false).await.unwrap();
    assert_eq!(v.state, RuntimeState::Stopped);
    assert_eq!(v.port, Some(3160), "allocation is sticky after stop");
    h.core.start_service(api).await.unwrap();
    wait_state(&h, api, RuntimeState::Running).await;
    assert_eq!(h.core.get_service(api).await.unwrap().port, Some(3160));
    let runs = h.core.list_runs(api, 10).await.unwrap();
    assert_eq!(runs.len(), 2);
    assert!(runs[1].ended_at.is_some());
}

#[tokio::test(start_paused = true)]
async fn starting_twice_is_invalid_state() {
    let h = harness().await;
    let p = fullstack(&h, &root("shop")).await;
    let api = svc_id(&p, "api");
    h.core.start_service(api).await.unwrap();
    let err = h.core.start_service(api).await.unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidState);
    let err = h
        .core
        .stop_service(svc_id(&p, "web"), false, false)
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidState);
}

#[tokio::test(start_paused = true)]
async fn crash_restarts_with_backoff_then_stays_crashed() {
    let h = harness().await;
    let p = fullstack(&h, &root("shop")).await;
    let api = svc_id(&p, "api");
    let patch = ServicePatch {
        restart_policy: Some(RestartPolicy::OnFailure {
            max_retries: 2,
            backoff_ms: 100,
        }),
        ..Default::default()
    };
    h.core.update_service(api, patch, false).await.unwrap();
    for _ in 0..3 {
        h.runtime.push(Behavior::Crash {
            after_ms: 2_000,
            code: 1,
        });
    }
    h.core.start_service(api).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_secs(30)).await;
    let info = h.core.supervisor().info(api);
    assert_eq!(info.state, RuntimeState::Crashed);
    assert_eq!(info.restarts, 2);
    assert_eq!(info.last_exit_code, Some(1));
    assert_eq!(h.runtime.launches().len(), 3);
    // stop acknowledges the crash
    let v = h.core.stop_service(api, true, false).await.unwrap();
    assert_eq!(v.state, RuntimeState::Stopped);
}

#[tokio::test(start_paused = true)]
async fn never_ready_becomes_unhealthy() {
    let h = harness().await;
    let p = fullstack(&h, &root("shop")).await;
    let api = svc_id(&p, "api");
    h.runtime.push(Behavior::NeverListen);
    h.core.start_service(api).await.unwrap();
    wait_state(&h, api, RuntimeState::Unhealthy).await;
    assert!(h
        .core
        .supervisor()
        .info(api)
        .message
        .unwrap()
        .contains("not ready"));
}

fn listener(
    port: u16,
    pid: Option<u32>,
    cwd: Option<std::path::PathBuf>,
) -> lpm_application::ports::HostListener {
    lpm_application::ports::HostListener {
        port,
        addresses: vec!["127.0.0.1".into()],
        pid,
        process_name: Some("python.exe".into()),
        command: None,
        cwd,
        project_root: None,
        container: None,
    }
}

fn unhealthy_message(h: &Harness, id: lpm_domain::ids::ServiceId) -> String {
    h.core.supervisor().info(id).message.unwrap_or_default()
}

#[tokio::test(start_paused = true)]
async fn never_ready_names_the_port_the_process_really_uses() {
    let h = harness().await;
    let p = fullstack(&h, &root("shop")).await;
    let api = svc_id(&p, "api");
    // FakeRuntime gives every run pid 4242: that pid holds 3150 instead of LPM's port.
    *h.listeners.items.lock().unwrap() = vec![listener(3150, Some(4242), None)];
    h.runtime.push(Behavior::NeverListen);
    h.core.start_service(api).await.unwrap();
    wait_state(&h, api, RuntimeState::Unhealthy).await;
    let msg = unhealthy_message(&h, api);
    let assigned = h.core.get_service(api).await.unwrap().port.unwrap();
    assert!(msg.starts_with("not ready after"), "{msg}");
    assert!(
        msg.contains(&format!("it listens on 3150, not on {assigned}")),
        "{msg}"
    );
    assert!(msg.contains("{port}"), "tells how to fix it: {msg}");
}

#[tokio::test(start_paused = true)]
async fn wrong_port_found_by_working_folder_for_child_processes() {
    let h = harness().await;
    let p = fullstack(&h, &root("shop")).await;
    let api = svc_id(&p, "api");
    h.runtime.push(Behavior::NeverListen);
    h.core.start_service(api).await.unwrap();
    let wd = h.runtime.launches()[0].working_dir.clone();
    // A child (other pid) started in the service folder, reported with a trailing separator.
    let reported = std::path::PathBuf::from(format!("{}{}", wd.display(), std::path::MAIN_SEPARATOR));
    *h.listeners.items.lock().unwrap() = vec![
        listener(3101, Some(999), Some(reported)),
        listener(4000, Some(1), None),
    ];
    wait_state(&h, api, RuntimeState::Unhealthy).await;
    let msg = unhealthy_message(&h, api);
    assert!(msg.contains("it listens on 3101,"), "{msg}");
    assert!(!msg.contains("4000"), "unrelated listeners are ignored: {msg}");
}

#[tokio::test(start_paused = true)]
async fn never_ready_without_other_listeners_keeps_plain_message() {
    let h = harness().await;
    let p = fullstack(&h, &root("shop")).await;
    let api = svc_id(&p, "api");
    *h.listeners.items.lock().unwrap() = vec![listener(4000, Some(1), None)];
    h.runtime.push(Behavior::NeverListen);
    h.core.start_service(api).await.unwrap();
    wait_state(&h, api, RuntimeState::Unhealthy).await;
    let msg = unhealthy_message(&h, api);
    assert!(msg.starts_with("not ready after"), "{msg}");
    assert!(!msg.contains("listens on"), "{msg}");
}

#[tokio::test(start_paused = true)]
async fn port_conflict_at_spawn_retries_next_port() {
    let h = harness().await;
    let p = fullstack(&h, &root("shop")).await;
    let api = svc_id(&p, "api");
    h.runtime.push(Behavior::PortConflict);
    h.runtime.push(Behavior::Listen);
    let v = h.core.start_service(api).await.unwrap();
    assert_ne!(v.port, Some(3160));
    let blocked = h.core.ports_overview().await.unwrap().blocklist;
    assert!(blocked
        .iter()
        .any(|b| b.port == 3160 && b.reason == "bind_conflict"));
}

#[tokio::test(start_paused = true)]
async fn project_start_follows_links_and_injects_urls() {
    let h = harness().await;
    let p = fullstack(&h, &root("shop")).await;
    let (web, api) = (svc_id(&p, "web"), svc_id(&p, "api"));
    let link = h.core.list_links(p.id).await.unwrap().remove(0);
    assert_eq!(link.link.status, LinkStatus::Proposed);
    h.core
        .update_link(
            link.link.id,
            LinkPatch {
                status: Some(LinkStatus::Active),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    // accepting the link makes web depend on api
    assert_eq!(
        h.core.get_service(web).await.unwrap().service.depends_on,
        vec![api]
    );

    let order = h.core.start_project(p.id).await.unwrap();
    assert_eq!(order, vec![vec![api], vec![web]]);
    wait_state(&h, web, RuntimeState::Running).await;
    let launches = h.runtime.launches();
    assert_eq!(launches[0].service_id, api);
    assert_eq!(launches[1].service_id, web);
    assert_eq!(
        launches[1].env.get("VITE_API_URL").unwrap(),
        "http://localhost:3160/api"
    );
    assert_eq!(launches[1].env.get("PORT").unwrap(), "3150");
    assert_eq!(launches[1].env.get("BROWSER").unwrap(), "none");

    h.core.stop_project(p.id).await.unwrap();
    wait_state(&h, api, RuntimeState::Stopped).await;
    wait_state(&h, web, RuntimeState::Stopped).await;
}

#[tokio::test(start_paused = true)]
async fn failed_dependency_blocks_dependents() {
    let h = harness().await;
    let p = fullstack(&h, &root("shop")).await;
    let (web, api) = (svc_id(&p, "web"), svc_id(&p, "api"));
    let link = h.core.list_links(p.id).await.unwrap().remove(0);
    h.core
        .update_link(
            link.link.id,
            LinkPatch {
                status: Some(LinkStatus::Active),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let mut events = h.core.subscribe();
    h.runtime.push(Behavior::NeverListen);
    h.core.start_project(p.id).await.unwrap();
    wait_state(&h, api, RuntimeState::Unhealthy).await;
    tokio::time::sleep(std::time::Duration::from_secs(20)).await;
    assert_eq!(h.core.supervisor().info(web).state, RuntimeState::Stopped);
    let mut failed = false;
    while let Ok(e) = events.try_recv() {
        if let lpm_domain::event::DomainEvent::ProjectOperationFailed { .. } = e {
            failed = true;
        }
    }
    assert!(failed);
}

#[tokio::test(start_paused = true)]
async fn update_running_service_requires_restart_flag() {
    let h = harness().await;
    let p = fullstack(&h, &root("shop")).await;
    let api = svc_id(&p, "api");
    h.core.start_service(api).await.unwrap();
    wait_state(&h, api, RuntimeState::Running).await;
    let patch = ServicePatch {
        command: Some(lpm_domain::command::CommandSpec::new("node", ["x.js"])),
        ..Default::default()
    };
    let err = h
        .core
        .update_service(api, patch.clone(), false)
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert_eq!(err.details["requires_restart"], true);
    h.core.update_service(api, patch, true).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    wait_state(&h, api, RuntimeState::Running).await;
    assert_eq!(h.runtime.launches().last().unwrap().command.program, "node");
    // deleting a running service / project is refused
    assert_eq!(
        h.core.delete_service(api).await.unwrap_err().kind,
        ErrorKind::InvalidState
    );
    assert_eq!(
        h.core.delete_project(p.id).await.unwrap_err().kind,
        ErrorKind::InvalidState
    );
}

#[tokio::test(start_paused = true)]
async fn shutdown_stops_everything() {
    let h = harness().await;
    let p = fullstack(&h, &root("shop")).await;
    h.core.start_project(p.id).await.unwrap();
    for s in &p.services {
        wait_state(&h, s.service.id, RuntimeState::Running).await;
    }
    h.core.shutdown().await;
    for s in &p.services {
        assert_eq!(
            h.core.supervisor().info(s.service.id).state,
            RuntimeState::Stopped
        );
    }
    assert!(h.runtime.listening.lock().unwrap().is_empty());
}
