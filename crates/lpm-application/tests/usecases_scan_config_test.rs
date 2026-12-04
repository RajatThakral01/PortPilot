//! Scan merge and config sync use cases.
mod support;

use std::path::PathBuf;
use std::time::Duration;

use lpm_application::usecases::{LinkPatch, ServicePatch};
use lpm_application::views::{EnvSource, ScanStatus};
use lpm_application::ErrorKind;
use lpm_domain::command::CommandSpec;
use lpm_domain::link::LinkStatus;
use lpm_domain::service::{EnvOverride, Framework, ServiceKind};
use support::*;

fn root(name: &str) -> String {
    if cfg!(windows) {
        format!("C:\\ws\\{name}")
    } else {
        format!("/ws/{name}")
    }
}

async fn run_scan(h: &Harness) -> lpm_application::views::ScanResult {
    let id = h.core.start_scan(None, None).await.unwrap();
    for _ in 0..100 {
        let r = h.core.get_scan(&id).unwrap();
        if r.status == ScanStatus::Completed {
            return r;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("scan did not finish");
}

#[tokio::test(start_paused = true)]
async fn scan_creates_then_merges_without_clobbering_user_edits() {
    let h = harness().await;
    h.core.add_workspace_root(&root("")).await.unwrap();
    let dp = lpm_application::ports::DetectedProject {
        root_path: PathBuf::from(root("blog")),
        name: "blog".into(),
        services: vec![
            detected_service("web", ServiceKind::Frontend, Framework::Nextjs, "", 3000),
            detected_service("api", ServiceKind::Backend, Framework::Express, "server", 3001),
        ],
        links: vec![],
    };
    h.detector.projects.lock().unwrap().push(dp.clone());
    let r = run_scan(&h).await;
    assert_eq!(r.new_projects.len(), 1);
    let pid = r.new_projects[0];
    let p = h.core.get_project(pid).await.unwrap();
    assert_eq!(p.services.len(), 2);
    let web = svc_id(&p, "web");
    let api = svc_id(&p, "api");

    // user edits web; detection changes both commands; api disappears
    h.core
        .update_service(
            web,
            ServicePatch {
                command: Some(CommandSpec::new("pnpm", ["dev"])),
                ..Default::default()
            },
            false,
        )
        .await
        .unwrap();
    {
        let mut d = h.detector.projects.lock().unwrap();
        d[0].services[0].command = CommandSpec::new("yarn", ["dev"]);
        d[0].services.remove(1);
    }
    let r = run_scan(&h).await;
    assert!(r.new_projects.is_empty());
    let web_now = h.core.get_service(web).await.unwrap();
    assert_eq!(web_now.service.command.program, "pnpm", "user edit preserved");
    assert!(h.core.get_service(api).await.unwrap().service.missing);

    // project vanishes → flagged missing
    h.detector.projects.lock().unwrap().clear();
    let r = run_scan(&h).await;
    assert_eq!(r.missing_projects, vec![pid]);
    assert_eq!(
        h.core.start_service(web).await.unwrap_err().kind,
        ErrorKind::InvalidState
    );
}

#[tokio::test(start_paused = true)]
async fn register_rejects_duplicates_and_empty() {
    let h = harness().await;
    fullstack(&h, &root("shop")).await;
    let dup = h
        .core
        .register_project(lpm_application::usecases::RegisterProjectInput {
            root_path: root("shop"),
            name: None,
            allow_empty: false,
        })
        .await
        .unwrap_err();
    assert_eq!(dup.kind, ErrorKind::Conflict);
    let empty = h
        .core
        .register_project(lpm_application::usecases::RegisterProjectInput {
            root_path: root("nothing"),
            name: None,
            allow_empty: false,
        })
        .await
        .unwrap_err();
    assert_eq!(empty.kind, ErrorKind::ValidationError);
    let rel = h
        .core
        .register_project(lpm_application::usecases::RegisterProjectInput {
            root_path: "relative/path".into(),
            name: None,
            allow_empty: true,
        })
        .await
        .unwrap_err();
    assert_eq!(rel.kind, ErrorKind::ValidationError);
}

#[tokio::test(start_paused = true)]
async fn config_sync_preview_apply_revert() {
    let h = harness().await;
    let p = fullstack(&h, &root("shop")).await;
    let web = svc_id(&p, "web");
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

    let pv = h.core.preview_config(web, None).await.unwrap();
    assert!(pv.changed);
    assert!(pv.file.ends_with(".env.local"));
    let change = h.core.apply_config(web, None).await.unwrap();
    let path = PathBuf::from(&change.file_path);
    let content = h.files.files.lock().unwrap().get(&path).cloned().unwrap();
    assert!(content.contains("VITE_API_URL=http://localhost:3160/api"));
    assert!(content.contains("PORT=3150"));
    // unchanged second apply → conflict
    assert_eq!(
        h.core.apply_config(web, None).await.unwrap_err().kind,
        ErrorKind::Conflict
    );
    // only .env files
    assert_eq!(
        h.core
            .preview_config(web, Some("package.json".into()))
            .await
            .unwrap_err()
            .kind,
        ErrorKind::ValidationError
    );
    assert_eq!(
        h.core
            .preview_config(web, Some("../.env".into()))
            .await
            .unwrap_err()
            .kind,
        ErrorKind::ValidationError
    );

    // external edit blocks revert unless forced
    h.files
        .files
        .lock()
        .unwrap()
        .insert(path.clone(), "edited".into());
    assert_eq!(
        h.core.revert_config(change.id, false).await.unwrap_err().kind,
        ErrorKind::Conflict
    );
    h.core.revert_config(change.id, true).await.unwrap();
    assert!(
        !h.files.files.lock().unwrap().contains_key(&path),
        "file did not exist before → removed"
    );
    assert_eq!(
        h.core.revert_config(change.id, true).await.unwrap_err().kind,
        ErrorKind::InvalidState
    );
}

#[tokio::test(start_paused = true)]
async fn env_view_sources_and_masking() {
    let h = harness().await;
    let p = fullstack(&h, &root("shop")).await;
    let api = svc_id(&p, "api");
    let patch = ServicePatch {
        env: Some(vec![
            EnvOverride {
                key: "DB_PASSWORD".into(),
                value: "hunter2".into(),
                force: false,
            },
            EnvOverride {
                key: "PORT".into(),
                value: "1".into(),
                force: false,
            },
        ]),
        ..Default::default()
    };
    h.core.update_service(api, patch, false).await.unwrap();
    let env = h.core.service_env(api).await.unwrap().computed;
    let get = |k: &str| env.iter().find(|e| e.key == k).unwrap();
    assert_eq!(get("PORT").value, "3160");
    assert_eq!(get("PORT").source, EnvSource::Lpm);
    assert_eq!(get("DB_PASSWORD").source, EnvSource::Override);
    assert_ne!(get("DB_PASSWORD").value, "hunter2");
}

#[tokio::test(start_paused = true)]
async fn settings_validation() {
    let h = harness().await;
    let patch: lpm_application::SettingsPatch =
        serde_json::from_value(serde_json::json!({ "port_range": { "start": 5000, "end": 4000 } })).unwrap();
    assert_eq!(
        h.core.update_settings(patch).await.unwrap_err().kind,
        ErrorKind::ValidationError
    );
    let patch: lpm_application::SettingsPatch =
        serde_json::from_value(serde_json::json!({ "scan_depth": 4, "theme": "dark" })).unwrap();
    let s = h.core.update_settings(patch).await.unwrap();
    assert_eq!(s.settings.scan_depth, 4);
    assert!(
        serde_json::from_value::<lpm_application::SettingsPatch>(serde_json::json!({ "nope": 1 })).is_err()
    );
}

#[tokio::test(start_paused = true)]
async fn listeners_are_annotated_with_lpm_context() {
    let h = harness().await;
    let p = fullstack(&h, &root("shop")).await;
    let api = svc_id(&p, "api");
    h.core.start_service(api).await.unwrap();
    let mk = |port: u16, cwd: Option<String>| lpm_application::ports::HostListener {
        port,
        addresses: vec!["127.0.0.1".into()],
        pid: Some(1000),
        process_name: Some("node".into()),
        command: None,
        cwd: cwd.clone().map(PathBuf::from),
        project_root: cwd.map(PathBuf::from),
        container: None,
    };
    *h.listeners.items.lock().unwrap() = vec![
        mk(135, None),
        mk(3160, Some(root("shop"))),
        mk(
            5173,
            Some(format!("{}{}web", root("shop"), std::path::MAIN_SEPARATOR)),
        ),
        mk(8000, Some(root("other"))),
    ];
    let o = h.core.scan_listeners().await.unwrap();
    let get = |port| o.items.iter().find(|l| l.listener.port == port).unwrap();
    assert!(get(135).system);
    let managed = get(3160)
        .managed_by
        .as_ref()
        .expect("running LPM service owns 3160");
    assert_eq!(managed.service_name, "api");
    assert!(get(3160).in_range);
    assert_eq!(
        get(5173).registered_project_id,
        Some(p.id),
        "subfolder of a registered project"
    );
    assert!(get(8000).registered_project_id.is_none());
    assert!(get(8000).managed_by.is_none());
}
