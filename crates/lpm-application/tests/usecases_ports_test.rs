//! Port allocation use cases.
mod support;

use std::collections::HashSet;

use futures::future::join_all;
use lpm_application::usecases::{RegisterProjectInput, ServiceInput};
use lpm_application::ErrorKind;
use lpm_domain::command::CommandSpec;
use lpm_domain::service::ServiceKind;
use support::*;

fn root(name: &str) -> String {
    if cfg!(windows) {
        format!("C:\\ws\\{name}")
    } else {
        format!("/ws/{name}")
    }
}

async fn empty_project(h: &Harness) -> lpm_domain::ids::ProjectId {
    h.core
        .register_project(RegisterProjectInput {
            root_path: root("empty"),
            name: Some("empty".into()),
            allow_empty: true,
        })
        .await
        .unwrap()
        .id
}

fn input(name: &str) -> ServiceInput {
    serde_json::from_value(serde_json::json!({
        "name": name, "kind": "backend", "command": { "program": "node", "args": ["server.js"] }
    }))
    .unwrap()
}

#[tokio::test(start_paused = true)]
async fn externally_used_ports_are_skipped() {
    let h = harness().await;
    h.probe.external.lock().unwrap().insert(3160);
    let p = fullstack(&h, &root("shop")).await;
    let v = h.core.start_service(svc_id(&p, "api")).await.unwrap();
    assert_eq!(v.port, Some(3100));
}

#[tokio::test(start_paused = true)]
async fn pinning() {
    let h = harness().await;
    let p = fullstack(&h, &root("shop")).await;
    let api = svc_id(&p, "api");
    h.probe.external.lock().unwrap().insert(8000);
    let err = h.core.pin_port(api, 8000).await.unwrap_err();
    assert_eq!(err.kind, ErrorKind::PortInUse);
    let err = h.core.pin_port(api, 80).await.unwrap_err();
    assert_eq!(err.kind, ErrorKind::ValidationError);
    let a = h.core.pin_port(api, 8001).await.unwrap();
    assert!(a.pinned);
    assert_eq!(
        h.core.get_service(api).await.unwrap().service.preferred_port,
        Some(8001)
    );
    // another service cannot take it
    let web = svc_id(&p, "web");
    assert_eq!(
        h.core.pin_port(web, 8001).await.unwrap_err().kind,
        ErrorKind::PortInUse
    );
    // starting uses the pin
    assert_eq!(h.core.start_service(api).await.unwrap().port, Some(8001));
    // a pinned port taken externally makes the start fail (no silent fallback)
    h.core.stop_service(api, true, false).await.unwrap();
    h.probe.external.lock().unwrap().insert(8001);
    assert_eq!(
        h.core.start_service(api).await.unwrap_err().kind,
        ErrorKind::PortInUse
    );
    // reassign unpins and moves
    h.probe.external.lock().unwrap().remove(&8001);
    let a = h.core.reassign_port(api).await.unwrap();
    assert!(!a.pinned);
    assert_ne!(a.port, 8001);
    h.core.release_port(api).await.unwrap();
    assert!(h.core.get_service(api).await.unwrap().port.is_none());
}

#[tokio::test(start_paused = true)]
async fn range_exhaustion() {
    let h = harness_with((3100, 3101)).await;
    let pid = empty_project(&h).await;
    let mut ids = vec![];
    for n in ["a", "b", "c"] {
        ids.push(h.core.create_service(pid, input(n)).await.unwrap().service.id);
    }
    h.core.start_service(ids[0]).await.unwrap();
    h.core.start_service(ids[1]).await.unwrap();
    let err = h.core.start_service(ids[2]).await.unwrap_err();
    assert_eq!(err.kind, ErrorKind::PortRangeExhausted);
    assert_eq!(
        h.core.supervisor().info(ids[2]).state,
        lpm_domain::state::RuntimeState::Stopped
    );
}

#[tokio::test(start_paused = true)]
async fn concurrent_starts_never_share_ports() {
    let h = harness().await;
    let pid = empty_project(&h).await;
    let mut ids = vec![];
    for i in 0..20 {
        ids.push(
            h.core
                .create_service(pid, input(&format!("s{i}")))
                .await
                .unwrap()
                .service
                .id,
        );
    }
    let results = join_all(ids.iter().map(|id| h.core.start_service(*id))).await;
    let ports: Vec<u16> = results.into_iter().map(|r| r.unwrap().port.unwrap()).collect();
    let unique: HashSet<u16> = ports.iter().copied().collect();
    assert_eq!(unique.len(), 20);
}

#[tokio::test(start_paused = true)]
async fn check_and_blocklist() {
    let h = harness().await;
    let pid = empty_project(&h).await;
    let s = h.core.create_service(pid, input("x")).await.unwrap().service.id;
    h.core.block_port(3100, "mine".into()).await.unwrap();
    let c = h.core.check_port(3100).await.unwrap();
    assert!(c.blocked);
    assert_eq!(h.core.start_service(s).await.unwrap().port, Some(3101));
    h.core.unblock_port(3100).await.unwrap();
    assert_eq!(
        h.core.unblock_port(3100).await.unwrap_err().kind,
        ErrorKind::NotFound
    );
    let c = h.core.check_port(3101).await.unwrap();
    assert_eq!(c.allocated_to, Some(s));
    let _ = (ServiceKind::Backend, CommandSpec::default());
}

#[tokio::test(start_paused = true)]
async fn service_validation_errors() {
    let h = harness().await;
    let pid = empty_project(&h).await;
    let mut bad = input("Bad Name");
    assert_eq!(
        h.core.create_service(pid, bad.clone()).await.unwrap_err().kind,
        ErrorKind::ValidationError
    );
    bad.name = "ok".into();
    bad.working_dir = Some("../escape".into());
    assert_eq!(
        h.core.create_service(pid, bad).await.unwrap_err().kind,
        ErrorKind::ValidationError
    );
    let a = h.core.create_service(pid, input("a")).await.unwrap().service.id;
    let mut b = input("b");
    b.depends_on = Some(vec![a]);
    let b = h.core.create_service(pid, b).await.unwrap().service.id;
    let patch: lpm_application::usecases::ServicePatch =
        serde_json::from_value(serde_json::json!({ "depends_on": [b] })).unwrap();
    assert_eq!(
        h.core.update_service(a, patch, false).await.unwrap_err().kind,
        ErrorKind::DependencyCycle
    );
    assert_eq!(
        h.core.create_service(pid, input("a")).await.unwrap_err().kind,
        ErrorKind::ValidationError
    );
}

#[tokio::test(start_paused = true)]
async fn check_port_names_the_process_using_it() {
    use lpm_application::ports::HostListener;
    let h = harness().await;
    let free = h.core.check_port(3500).await.unwrap();
    assert!(free.holder.is_none());
    assert_eq!(free.summary, "Port 3500 is free");

    h.probe.external.lock().unwrap().insert(4000);
    *h.listeners.items.lock().unwrap() = vec![HostListener {
        port: 4000,
        addresses: vec!["0.0.0.0".into()],
        pid: Some(77),
        process_name: Some("node.exe".into()),
        command: None,
        cwd: Some(std::path::PathBuf::from("/code/shop")),
        project_root: Some(std::path::PathBuf::from("/code/shop")),
        container: None,
    }];
    h.core.block_port(4000, "mine".into()).await.unwrap();
    let c = h.core.check_port(4000).await.unwrap();
    assert_eq!(c.holder.as_ref().unwrap().listener.pid, Some(77));
    assert!(
        c.summary
            .starts_with("Port 4000 is in use by node.exe (pid 77) in "),
        "{}",
        c.summary
    );
    assert!(c.summary.ends_with(" · on the blocklist"), "{}", c.summary);

    let pid = empty_project(&h).await;
    let s = h.core.create_service(pid, input("api")).await.unwrap().service.id;
    let port = h.core.start_service(s).await.unwrap().port.unwrap();
    let c = h.core.check_port(port).await.unwrap();
    let owner = c.allocation.unwrap();
    assert_eq!(owner.service_name, "api");
    assert!(
        c.summary.contains("reserved for PortPilot service"),
        "{}",
        c.summary
    );
}
