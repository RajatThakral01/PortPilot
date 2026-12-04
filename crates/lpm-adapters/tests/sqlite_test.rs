#![allow(clippy::field_reassign_with_default)]
//! SQLite adapter tests on a temp-file database (WAL exercised).
use std::path::PathBuf;
use std::sync::Arc;

use lpm_adapters::sqlite::{connect, SqliteStore};
use lpm_application::ports::*;
use lpm_application::{ErrorKind, Settings};
use lpm_domain::allocation::BlockedPort;
use lpm_domain::command::CommandSpec;
use lpm_domain::ids::*;
use lpm_domain::link::{LinkStatus, ServiceLink};
use lpm_domain::path::RelativePath;
use lpm_domain::project::{Project, WorkspaceRoot};
use lpm_domain::run::{EndReason, RunRecord};
use lpm_domain::service::*;

async fn store() -> (SqliteStore, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}?mode=rwc", dir.path().join("lpm.db").display()).replace('\\', "/");
    (SqliteStore::new(connect(&url).await.unwrap()), dir)
}

fn project(path: &str) -> Project {
    Project {
        id: ProjectId::new(),
        name: "shop".into(),
        root_path: PathBuf::from(path),
        workspace_root_id: None,
        tags: vec!["client".into()],
        auto_detected: true,
        missing: false,
        services: vec![],
        created_at: lpm_domain::now(),
        updated_at: lpm_domain::now(),
        last_scanned_at: Some(lpm_domain::now()),
    }
}

fn service(p: ProjectId, name: &str) -> Service {
    Service {
        id: ServiceId::new(),
        project_id: p,
        name: name.into(),
        kind: ServiceKind::Frontend,
        framework: Framework::Vite,
        working_dir: RelativePath::new("web").unwrap(),
        command: CommandSpec::new("npm", ["run", "dev"]),
        install_command: Some(CommandSpec::new("npm", ["ci"])),
        package_manager: Some(PackageManager::Npm),
        port_strategy: PortStrategy::Flag {
            template: vec!["--port".into(), "{port}".into()],
        },
        default_port: Some(5173),
        preferred_port: None,
        health_check: HealthCheck {
            kind: HealthKind::Http,
            path: Some("/health".into()),
            ..HealthCheck::default()
        },
        restart_policy: RestartPolicy::OnFailure {
            max_retries: 3,
            backoff_ms: 1000,
        },
        env: vec![EnvOverride {
            key: "A".into(),
            value: "b c".into(),
            force: true,
        }],
        depends_on: vec![],
        env_file_sync: Some(EnvFileSync {
            file: RelativePath::new(".env.local").unwrap(),
        }),
        docker_image: None,
        auto_start: true,
        protected: true,
        user_modified: false,
        missing: false,
        confidence: 0.75,
        sort_order: 1,
        created_at: lpm_domain::now(),
        updated_at: lpm_domain::now(),
    }
}

#[tokio::test]
async fn projects_services_links_roundtrip_and_cascade() {
    let (s, _d) = store().await;
    let p = project("/ws/shop");
    ProjectRepository::save(&s, &p).await.unwrap();
    let api = service(p.id, "api");
    let mut web = service(p.id, "web");
    web.depends_on = vec![api.id];
    ServiceRepository::save(&s, &api).await.unwrap();
    ServiceRepository::save(&s, &web).await.unwrap();

    let got = ProjectRepository::get(&s, p.id).await.unwrap().unwrap();
    assert_eq!(got.services.len(), 2);
    let got_web = got.services.iter().find(|x| x.name == "web").unwrap();
    assert_eq!(got_web.depends_on, vec![api.id]);
    assert_eq!(got_web.port_strategy, web.port_strategy);
    assert_eq!(got_web.env, web.env);
    assert_eq!(got_web.restart_policy, web.restart_policy);
    assert_eq!(got_web.env_file_sync, web.env_file_sync);
    assert!(ProjectRepository::find_by_path(&s, &PathBuf::from("/ws/shop/"))
        .await
        .unwrap()
        .is_some());

    // duplicate name → conflict
    let dup = service(p.id, "web");
    assert_eq!(
        ServiceRepository::save(&s, &dup).await.unwrap_err().kind,
        ErrorKind::Conflict
    );

    let link = ServiceLink {
        id: LinkId::new(),
        project_id: p.id,
        consumer_service_id: web.id,
        provider_service_id: api.id,
        env_var: "VITE_API_URL".into(),
        url_template: "http://localhost:{port}".into(),
        status: LinkStatus::Proposed,
        created_at: lpm_domain::now(),
    };
    LinkRepository::save(&s, &link).await.unwrap();
    let mut l2 = link.clone();
    l2.id = LinkId::new();
    assert_eq!(
        LinkRepository::save(&s, &l2).await.unwrap_err().kind,
        ErrorKind::Conflict
    );
    assert!(s.try_reserve(3101, web.id, false).await.unwrap());

    ProjectRepository::delete(&s, p.id).await.unwrap();
    assert!(ServiceRepository::get(&s, web.id).await.unwrap().is_none());
    assert!(LinkRepository::get(&s, link.id).await.unwrap().is_none());
    assert!(
        s.get_by_port(3101).await.unwrap().is_none(),
        "allocation cascades"
    );
}

#[tokio::test]
async fn port_registry_is_atomic() {
    let (s, _d) = store().await;
    let p = project("/ws/x");
    ProjectRepository::save(&s, &p).await.unwrap();
    let mut ids = vec![];
    for i in 0..10 {
        let sv = service(p.id, &format!("s{i}"));
        ServiceRepository::save(&s, &sv).await.unwrap();
        ids.push(sv.id);
    }
    let s = Arc::new(s);
    let handles: Vec<_> = ids
        .iter()
        .map(|id| {
            let s = s.clone();
            let id = *id;
            tokio::spawn(async move { s.try_reserve(3200, id, false).await.unwrap() })
        })
        .collect();
    let mut wins = 0;
    for h in handles {
        if h.await.unwrap() {
            wins += 1;
        }
    }
    assert_eq!(wins, 1);
    // moving a service keeps one row per service
    let holder = s.get_by_port(3200).await.unwrap().unwrap().service_id;
    assert!(s.try_reserve(3201, holder, true).await.unwrap());
    assert!(s.get_by_port(3200).await.unwrap().is_none());
    assert!(s.get_for_service(holder).await.unwrap().unwrap().pinned);
    assert_eq!(s.release(holder).await.unwrap(), Some(3201));
    assert_eq!(PortRegistry::list(&*s).await.unwrap().len(), 0);
}

#[tokio::test]
async fn blocklist_ttl_runs_settings_roots_changes() {
    let (s, _d) = store().await;
    s.block(&BlockedPort {
        port: 3300,
        reason: "user".into(),
        expires_at: None,
    })
    .await
    .unwrap();
    s.block(&BlockedPort {
        port: 3301,
        reason: "x".into(),
        expires_at: Some(lpm_domain::now() - time::Duration::minutes(1)),
    })
    .await
    .unwrap();
    let b = s.blocklist().await.unwrap();
    assert_eq!(b.len(), 1);
    assert!(s.unblock(3300).await.unwrap());

    assert!(SettingsRepository::load(&s).await.unwrap().is_none());
    let mut st = Settings::default();
    st.scan_depth = 5;
    s.store(&st).await.unwrap();
    assert_eq!(SettingsRepository::load(&s).await.unwrap().unwrap().scan_depth, 5);
    let root = WorkspaceRoot {
        id: WorkspaceRootId::new(),
        path: PathBuf::from("/ws"),
    };
    s.add_root(&root).await.unwrap();
    let again = WorkspaceRoot {
        id: WorkspaceRootId::new(),
        path: PathBuf::from("/ws/"),
    };
    assert_eq!(s.add_root(&again).await.unwrap_err().kind, ErrorKind::Conflict);
    assert!(s.remove_root(root.id).await.unwrap());

    let p = project("/ws/r");
    ProjectRepository::save(&s, &p).await.unwrap();
    let sv = service(p.id, "web");
    ServiceRepository::save(&s, &sv).await.unwrap();
    let run = RunRecord {
        id: RunId::new(),
        service_id: sv.id,
        runtime: "native".into(),
        port: 3101,
        pid: Some(1234),
        process_start_time: Some(99),
        container_id: None,
        command: CommandSpec::new("npm", ["run", "dev"]),
        log_path: None,
        started_at: lpm_domain::now(),
        ended_at: None,
        exit_code: None,
        end_reason: None,
    };
    RunRepository::create(&s, &run).await.unwrap();
    assert_eq!(s.open_runs().await.unwrap().len(), 1);
    s.finish(run.id, lpm_domain::now(), Some(0), EndReason::Stopped)
        .await
        .unwrap();
    assert!(s.open_runs().await.unwrap().is_empty());
    let r = RunRepository::get(&s, run.id).await.unwrap().unwrap();
    assert_eq!(r.end_reason, Some(EndReason::Stopped));
    assert_eq!(r.process_start_time, Some(99));

    let c = ConfigChange {
        id: ConfigChangeId::new(),
        service_id: sv.id,
        file_path: "/ws/r/.env.local".into(),
        backup_path: None,
        content_hash_after: "abc".into(),
        diff: "+X=1".into(),
        applied_at: lpm_domain::now(),
        reverted_at: None,
    };
    ConfigChangeRepository::create(&s, &c).await.unwrap();
    s.mark_reverted(c.id, lpm_domain::now()).await.unwrap();
    let got = ConfigChangeRepository::get(&s, c.id).await.unwrap().unwrap();
    assert!(got.reverted_at.is_some());
    assert_eq!(got.content_hash_after, "abc");
}
