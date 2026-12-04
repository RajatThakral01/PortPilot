//! Response parsing is tolerant and the labels are short.
use lpm_tui::model::{Listener, ListenersOverview, Project};

#[test]
fn listener_parses_api_json_and_ignores_unknown_fields() {
    let v: ListenersOverview = serde_json::from_str(
        r#"{"items":[{"port":5173,"addresses":["127.0.0.1"],"pid":42,"process_name":"node.exe",
        "command":"node vite","cwd":"C:\\code\\shop\\web","project_root":"C:\\code\\shop\\",
        "container":null,"managed_by":null,"registered_project_id":null,"in_range":false,"system":false,
        "brand_new_field":1}],"scanned_at":"2026-01-01T00:00:00Z","range":{"start":3100,"end":3999}}"#,
    )
    .unwrap();
    let l = &v.items[0];
    assert_eq!((l.port, l.pid, l.process()), (5173, Some(42), "node.exe"));
    assert_eq!(l.place(), "shop");
}

#[test]
fn place_prefers_lpm_service_then_container_then_folder() {
    let mut l: Listener = serde_json::from_str(
        r#"{"port":1,"cwd":"/home/a/code/api","managed_by":{"project_id":"p","project_name":"shop","service_id":"s","service_name":"api"}}"#,
    )
    .unwrap();
    assert_eq!(l.place(), "shop › api");
    l.managed_by = None;
    l.container = Some("db".into());
    assert_eq!(l.place(), "container db");
    l.container = None;
    assert_eq!(l.place(), "api");
    l.cwd = None;
    assert_eq!(l.place(), "");
    assert_eq!(l.process(), "unknown");
}

#[test]
fn project_with_services_parses() {
    let p: Project = serde_json::from_str(
        r#"{"id":"p","name":"shop","root_path":"/c/shop","status":"running","services":[
        {"id":"s","name":"web","state":"running","port":3100,"url":"http://localhost:3100","command":{"program":"npm","args":[]}}]}"#,
    )
    .unwrap();
    assert_eq!(p.services[0].port, Some(3100));
    assert_eq!(p.services[0].url.as_deref(), Some("http://localhost:3100"));
}

#[test]
fn os_services_are_recognised_and_os_folders_hidden() {
    let svc: Listener =
        serde_json::from_str(r#"{"port":5040,"process_name":"svchost.exe","cwd":"C:\\WINDOWS\\system32"}"#)
            .unwrap();
    assert!(svc.is_os());
    assert_eq!(svc.place(), "");
    let root: Listener =
        serde_json::from_str(r#"{"port":42050,"process_name":"OneDrive.Sync.Service.exe","cwd":"C:\\"}"#)
            .unwrap();
    assert!(!root.is_os());
    assert_eq!(root.place(), "");
    let node: Listener =
        serde_json::from_str(r#"{"port":3000,"process_name":"node.exe","cwd":"C:\\code\\shop"}"#).unwrap();
    assert!(!node.is_os());
    assert_eq!(node.place(), "shop");
    let managed: Listener = serde_json::from_str(
        r#"{"port":3101,"process_name":"svchost.exe","managed_by":{"project_name":"p","service_name":"s"}}"#,
    )
    .unwrap();
    assert!(!managed.is_os(), "LPM services are never hidden");
}
