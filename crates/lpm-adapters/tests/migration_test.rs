//! Schema migrations: a database created by an older PortPilot (with the
//! removed multi-user tables) upgrades cleanly, and a fresh database ends up
//! with the same schema.
use std::path::{Path, PathBuf};
use std::str::FromStr;

use lpm_adapters::sqlite::{connect, SqliteStore};
use lpm_application::ports::*;
use lpm_domain::command::CommandSpec;
use lpm_domain::ids::ProjectId;
use lpm_domain::service::{HealthCheck, PortStrategy};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Row, SqlitePool};

fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap()
}

fn db_url(dir: &Path) -> String {
    format!("sqlite://{}?mode=rwc", dir.join("lpm.db").display()).replace('\\', "/")
}

/// Copies the migrations up to and including `last` into `dir`.
fn migrations_up_to(dir: &Path, last: u32) {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("migrations");
    std::fs::create_dir_all(dir).unwrap();
    for e in std::fs::read_dir(src).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        let version: u32 = name.split('_').next().unwrap().parse().unwrap();
        if version <= last {
            std::fs::copy(&p, dir.join(&name)).unwrap();
        }
    }
}

async fn table_names(pool: &SqlitePool) -> Vec<String> {
    sqlx::query("SELECT name FROM sqlite_master WHERE type IN ('table','index') ORDER BY name")
        .fetch_all(pool)
        .await
        .unwrap()
        .iter()
        .map(|r| r.get::<String, _>("name"))
        .collect()
}

async fn project_columns(pool: &SqlitePool) -> Vec<String> {
    sqlx::query("SELECT name FROM pragma_table_info('projects')")
        .fetch_all(pool)
        .await
        .unwrap()
        .iter()
        .map(|r| r.get::<String, _>("name"))
        .collect()
}

fn assert_single_user_schema(tables: &[String], columns: &[String]) {
    for gone in [
        "users",
        "sessions",
        "audit_log",
        "idx_sessions_user",
        "idx_audit_ts",
    ] {
        assert!(!tables.iter().any(|t| t == gone), "{gone} still exists");
    }
    for kept in [
        "projects",
        "services",
        "idx_services_project",
        "idx_links_project",
    ] {
        assert!(tables.iter().any(|t| t == kept), "{kept} missing");
    }
    assert!(!columns.iter().any(|c| c == "owner_id"));
    assert!(columns.iter().any(|c| c == "root_path_key"));
}

#[tokio::test]
async fn database_from_0003_upgrades_and_keeps_data() {
    let dir = tempfile::tempdir().unwrap();
    let url = db_url(dir.path());

    // An install from before the single-user change: migrations 0001..0003.
    let old = dir.path().join("old-migrations");
    migrations_up_to(&old, 3);
    let opts = SqliteConnectOptions::from_str(&url).unwrap().foreign_keys(true);
    let pool = SqlitePool::connect_with(opts).await.unwrap();
    sqlx::migrate::Migrator::new(old.as_path())
        .await
        .unwrap()
        .run(&pool)
        .await
        .unwrap();
    let pid = ProjectId::new().to_string();
    let sid = lpm_domain::ids::ServiceId::new().to_string();
    for sql in [
        "INSERT INTO users (id, username, password_hash, role, created_at) VALUES ('u1', 'alice', 'x', 'admin', 't')",
        "INSERT INTO sessions (token_hash, user_id, created_at, expires_at) VALUES ('h', 'u1', 't', 't')",
        "INSERT INTO audit_log (ts, action) VALUES ('t', 'kill_port')",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    sqlx::query(
        "INSERT INTO projects (id, name, root_path, root_path_key, tags, created_at, updated_at, owner_id)
         VALUES (?, 'shop', '/ws/shop', '/ws/shop', '[\"client\"]', '2024-01-01T00:00:00Z', '2024-01-01T00:00:00Z', 'u1')",
    )
    .bind(&pid)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO services (id, project_id, name, kind, framework, command, port_strategy, health_check, created_at, updated_at, protected)
         VALUES (?, ?, 'web', 'frontend', 'vite', ?, ?, ?, '2024-01-01T00:00:00Z', '2024-01-01T00:00:00Z', 1)",
    )
    .bind(&sid)
    .bind(&pid)
    .bind(json(&CommandSpec::new("npm", ["run", "dev"])))
    .bind(json(&PortStrategy::Env { var: "PORT".into() }))
    .bind(json(&HealthCheck::default()))
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    // Current PortPilot opens it: 0004 runs.
    let pool = connect(&url).await.unwrap();
    assert_single_user_schema(&table_names(&pool).await, &project_columns(&pool).await);
    let fk: Vec<_> = sqlx::query("PRAGMA foreign_key_check")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(fk.is_empty(), "foreign keys still consistent");

    // Rows survived (dropping the column and tables cascaded nothing).
    let store = SqliteStore::new(pool.clone());
    let p = ProjectRepository::get(&store, pid.parse().unwrap())
        .await
        .unwrap()
        .expect("project kept");
    assert_eq!(p.name, "shop");
    assert_eq!(p.tags, vec!["client".to_string()]);
    assert_eq!(p.services.len(), 1);
    assert!(p.services[0].protected);

    // The upgraded table is fully usable.
    let mut p2 = p.clone();
    p2.name = "shop-2".into();
    ProjectRepository::save(&store, &p2).await.unwrap();
    ProjectRepository::delete(&store, p.id).await.unwrap();
    assert!(ServiceRepository::get(&store, sid.parse().unwrap())
        .await
        .unwrap()
        .is_none());
    pool.close().await;

    // Reopening is a no-op (migration recorded once).
    let pool = connect(&url).await.unwrap();
    let n: i64 = sqlx::query("SELECT COUNT(*) AS n FROM _sqlx_migrations WHERE version = 4")
        .fetch_one(&pool)
        .await
        .unwrap()
        .get("n");
    assert_eq!(n, 1);
}

#[tokio::test]
async fn fresh_database_has_single_user_schema() {
    let dir = tempfile::tempdir().unwrap();
    let pool = connect(&db_url(dir.path())).await.unwrap();
    assert_single_user_schema(&table_names(&pool).await, &project_columns(&pool).await);
}
