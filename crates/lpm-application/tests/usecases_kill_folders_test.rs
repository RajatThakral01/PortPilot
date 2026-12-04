//! Kill switch, "Stop all", the folder picker and "run a folder".
mod support;

use std::path::PathBuf;

use lpm_application::ports::{DetectedProject, FolderHint, HostListener};
use lpm_application::usecases::folders::{RunFolder, COMMAND_SERVICE};
use lpm_application::usecases::kill::StopAllInput;
use lpm_application::usecases::ServicePatch;
use lpm_application::ErrorKind;
use lpm_domain::service::{Framework, ServiceKind};
use lpm_domain::state::RuntimeState;
use support::*;

fn root(name: &str) -> String {
    if cfg!(windows) {
        format!("C:\\ws\\{name}")
    } else {
        format!("/ws/{name}")
    }
}

fn run(name: &str) -> RunFolder {
    RunFolder {
        path: root(name),
        ..RunFolder::default()
    }
}

fn detected(h: &Harness, name: &str) {
    h.detector.projects.lock().unwrap().push(DetectedProject {
        root_path: PathBuf::from(root(name)),
        name: name.into(),
        services: vec![detected_service(
            "api",
            ServiceKind::Backend,
            Framework::Express,
            "",
            3170,
        )],
        links: vec![],
    });
}

fn listener(port: u16, pid: u32, folder: Option<String>) -> HostListener {
    HostListener {
        port,
        addresses: vec!["127.0.0.1".into()],
        pid: Some(pid),
        process_name: Some("node".into()),
        command: Some("node server.js --token=secret".into()),
        cwd: folder.clone().map(PathBuf::from),
        project_root: folder.map(PathBuf::from),
        container: None,
    }
}

fn stop() -> StopAllInput {
    StopAllInput {
        confirm: "STOP".into(),
        include_protected: vec![],
    }
}

#[tokio::test(start_paused = true)]
async fn kill_switch_safety_rules() {
    let h = harness().await;
    let mut container = listener(7000, 999, None);
    container.container = Some("db".into());
    *h.listeners.items.lock().unwrap() = vec![
        listener(445, 4, None),
        listener(80, 555, None),
        listener(4500, 777, Some(root("mine"))),
        listener(5000, 888, None),
        listener(6000, std::process::id(), None),
        container,
    ];
    let refused = |port| {
        let core = h.core.clone();
        async move { core.kill_port(port, false).await.unwrap_err().kind }
    };
    assert_eq!(refused(445).await, ErrorKind::Forbidden, "system pid");
    assert_eq!(
        refused(80).await,
        ErrorKind::Forbidden,
        "privileged port: OS service"
    );
    assert_eq!(refused(6000).await, ErrorKind::Forbidden, "PortPilot itself");
    assert_eq!(refused(7000).await, ErrorKind::Forbidden, "unmanaged container");
    assert_eq!(refused(9999).await, ErrorKind::NotFound);

    let r = h.core.kill_port(4500, false).await.unwrap();
    assert_eq!((r.method, r.pid), ("process", Some(777)));
    let r = h.core.kill_port(5000, true).await.unwrap();
    assert_eq!(r.pid, Some(888), "processes outside projects too");
    assert_eq!(*h.killer.killed.lock().unwrap(), vec![777, 888]);

    // The single local user sees every command line and folder.
    let seen = h.core.scan_listeners().await.unwrap();
    let l = seen.items.iter().find(|l| l.listener.port == 4500).unwrap();
    assert!(l.listener.command.is_some() && l.listener.cwd.is_some());
}

#[tokio::test(start_paused = true)]
async fn kill_on_a_portpilot_port_stops_the_service_and_stop_all_stops_everything() {
    let h = harness().await;
    detected(&h, "mine");
    let mine = h
        .core
        .register_project(lpm_application::usecases::RegisterProjectInput {
            root_path: root("mine"),
            name: None,
            allow_empty: false,
        })
        .await
        .unwrap();
    let shop = fullstack(&h, &root("shop")).await;
    let my_api = mine.services[0].service.id;
    h.core.start_service(my_api).await.unwrap();
    for s in &shop.services {
        h.core.start_service(s.service.id).await.unwrap();
    }
    wait_state(&h, my_api, RuntimeState::Running).await;

    let port = h.core.supervisor().info(my_api).port.unwrap();
    *h.listeners.items.lock().unwrap() = vec![listener(port, 4242, Some(root("mine")))];
    let r = h.core.kill_port(port, false).await.unwrap();
    assert_eq!(r.method, "lpm_service");
    assert_eq!(h.core.supervisor().info(my_api).state, RuntimeState::Stopped);
    assert!(
        h.killer.killed.lock().unwrap().is_empty(),
        "went through PortPilot, not a raw kill"
    );

    h.core.start_service(my_api).await.unwrap();
    let r = h.core.emergency_stop(stop()).await.unwrap();
    assert_eq!(r.stopped, 3);
    assert!(h.core.supervisor().active_services().is_empty());
}

#[tokio::test(start_paused = true)]
async fn stop_all_needs_confirmation_and_spares_protected_services() {
    let h = harness().await;
    let p = fullstack(&h, &root("shop")).await;
    let id = |n: &str| {
        p.services
            .iter()
            .find(|s| s.service.name == n)
            .unwrap()
            .service
            .id
    };
    let (web, api) = (id("web"), id("api"));
    let patch = ServicePatch {
        protected: Some(true),
        ..Default::default()
    };
    h.core.update_service(api, patch, false).await.unwrap();
    for s in [api, web] {
        h.core.start_service(s).await.unwrap();
        wait_state(&h, s, RuntimeState::Running).await;
    }

    let e = h.core.emergency_stop(StopAllInput::default()).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::ValidationError);
    assert!(
        h.core.supervisor().info(web).state.is_active(),
        "nothing stops without STOP"
    );

    let r = h.core.emergency_stop(stop()).await.unwrap();
    assert_eq!(r.stopped, 1);
    assert_eq!(r.skipped_protected, vec!["shop/api".to_string()]);
    assert!(r.still_running.is_empty());
    assert_eq!(h.core.supervisor().info(web).state, RuntimeState::Stopped);
    assert!(
        h.core.supervisor().info(api).state.is_active(),
        "protected service keeps running"
    );

    let r = h
        .core
        .emergency_stop(StopAllInput {
            confirm: "STOP".into(),
            include_protected: vec![api],
        })
        .await
        .unwrap();
    assert_eq!((r.stopped, r.skipped_protected.len()), (1, 0));
    assert!(h.core.supervisor().active_services().is_empty());
}

#[tokio::test(start_paused = true)]
async fn folder_picker_and_run_folder() {
    let h = harness().await;
    // Native mode: anywhere, starting at the machine's places.
    let start = h.core.browse_folders(None).await.unwrap();
    assert!(!start.restricted && start.places.iter().any(|p| p.label == "Home"));
    let l = h.core.browse_folders(Some(root("ws-x"))).await.unwrap();
    assert_eq!(l.entries[0].name, "app");
    assert!(l.parent.is_some());
    assert_eq!(
        h.core
            .browse_folders(Some("relative".into()))
            .await
            .unwrap_err()
            .kind,
        ErrorKind::ValidationError
    );

    let ws = if cfg!(windows) {
        "C:\\ws".to_string()
    } else {
        "/ws".to_string()
    };
    h.core.add_workspace_root(&ws).await.unwrap();
    let start = h.core.browse_folders(None).await.unwrap();
    assert!(start.places.iter().any(|p| p.path.as_os_str() == ws.as_str()));

    // Resolve the folder picked in the browser dialog: workspace roots and
    // the machine's places are searched.
    *h.folders.found.lock().unwrap() = vec![PathBuf::from(root("mine"))];
    let hint = |n: &str| FolderHint {
        name: n.into(),
        entries: vec!["package.json".into(), "../x".into()],
    };
    let m = h.core.resolve_folder(hint("mine")).await.unwrap();
    assert_eq!(m.matches, vec![PathBuf::from(root("mine"))]);
    let searched = h.folders.searched.lock().unwrap().last().unwrap().clone();
    assert!(searched.contains(&PathBuf::from(&ws)) && searched.len() > 1);
    assert_eq!(
        h.core.resolve_folder(hint("..")).await.unwrap_err().kind,
        ErrorKind::ValidationError
    );

    // Run a folder: registers it once, starts it, and reuses it next time.
    detected(&h, "mine");
    let p = h.core.run_folder(run("mine")).await.unwrap();
    let api = p.services[0].service.id;
    wait_state(&h, api, RuntimeState::Running).await;
    h.core.stop_service(api, true, false).await.unwrap();
    let again = h.core.run_folder(run("mine")).await.unwrap();
    assert_eq!(again.id, p.id);
    wait_state(&h, api, RuntimeState::Running).await;
}

#[tokio::test(start_paused = true)]
async fn run_folder_with_own_command() {
    let h = harness().await;
    // Nothing detected and no command: the UI is told to ask for one.
    let e = h.core.run_folder(run("plain")).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::ValidationError);
    assert_eq!(e.details["no_run_command"], true);

    // With a command: registered anyway, `app` service created and started.
    let with = |cmd: &str, port: Option<u16>| RunFolder {
        path: root("plain"),
        command: Some(cmd.into()),
        port,
    };
    let p = h
        .core
        .run_folder(with(r#"python "serve it.py""#, None))
        .await
        .unwrap();
    assert_eq!(p.services.len(), 1);
    let app = &p.services[0].service;
    assert_eq!(app.name, COMMAND_SERVICE);
    assert_eq!(app.command.program, "python");
    assert_eq!(app.command.args, vec!["serve it.py".to_string()]);
    wait_state(&h, app.id, RuntimeState::Running).await;

    // Same folder again with another command and a pinned port: the `app`
    // service is updated, not duplicated.
    h.core.stop_service(app.id, true, false).await.unwrap();
    wait_state(&h, app.id, RuntimeState::Stopped).await;
    let p2 = h
        .core
        .run_folder(with("node server.js", Some(3555)))
        .await
        .unwrap();
    assert_eq!(p2.id, p.id);
    assert_eq!(p2.services.len(), 1);
    assert_eq!(p2.services[0].service.command.program, "node");
    assert_eq!(p2.services[0].service.preferred_port, Some(3555));
    wait_state(&h, app.id, RuntimeState::Running).await;

    // While it runs: a new command with a new port stops it, pins the port
    // and starts it again (no "stop the service first" error).
    let p3 = h
        .core
        .run_folder(with("node server.js --again", Some(3577)))
        .await
        .unwrap();
    assert_eq!(p3.services.len(), 1);
    assert_eq!(p3.services[0].service.preferred_port, Some(3577));
    assert_eq!(
        p3.services[0].service.command.args,
        vec!["server.js".to_string(), "--again".to_string()]
    );
    wait_state(&h, app.id, RuntimeState::Running).await;

    // While it runs, a busy port is refused *before* anything stops.
    h.probe.external.lock().unwrap().insert(3588);
    let e = h
        .core
        .run_folder(with("node server.js", Some(3588)))
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::PortInUse);
    assert_eq!(e.details["service_id"], serde_json::json!(app.id));
    wait_state(&h, app.id, RuntimeState::Running).await;

    // A pinned port held by another program: PORT_IN_USE naming the service.
    h.core.stop_service(app.id, true, false).await.unwrap();
    wait_state(&h, app.id, RuntimeState::Stopped).await;
    h.probe.external.lock().unwrap().insert(3666);
    let e = h
        .core
        .run_folder(with("node server.js", Some(3666)))
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::PortInUse);
    assert_eq!(e.details["port"], 3666);
    assert_eq!(e.details["service_id"], serde_json::json!(app.id));

    // Bad command lines are rejected before anything runs.
    assert_eq!(
        h.core
            .run_folder(with(r#"python "oops"#, None))
            .await
            .unwrap_err()
            .kind,
        ErrorKind::ValidationError
    );
}

#[test]
fn os_processes_are_recognised() {
    use lpm_application::usecases::listeners::is_os_process;
    for n in [
        "svchost.exe",
        "SVCHOST.EXE",
        "lsass.exe",
        "launchd",
        "systemd",
        "sshd",
    ] {
        assert!(is_os_process(n), "{n}");
    }
    for n in ["node.exe", "python", "vite", "svchost-dev.exe", ""] {
        assert!(!is_os_process(n), "{n}");
    }
}

#[tokio::test(start_paused = true)]
async fn os_processes_on_high_ports_are_not_killed() {
    let h = harness().await;
    let mut svc = listener(5040, 11904, None);
    svc.process_name = Some("svchost.exe".into());
    *h.listeners.items.lock().unwrap() = vec![svc];
    let seen = h.core.scan_listeners().await.unwrap();
    assert!(seen.items[0].system, "marked as system in the ports list");
    let e = h.core.kill_port(5040, false).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::Forbidden);
    assert!(h.killer.killed.lock().unwrap().is_empty());
}
