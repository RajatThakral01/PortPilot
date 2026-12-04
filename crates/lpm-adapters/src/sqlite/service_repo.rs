//! `ServiceRepository` for SQLite (JSON columns + dependency edges).

use async_trait::async_trait;
use lpm_application::error::AppResult;
use lpm_application::ports::ServiceRepository;
use lpm_domain::ids::{ProjectId, ServiceId};
use lpm_domain::service::Service;
use sqlx::sqlite::SqliteRow;
use sqlx::Row;

use super::*;

fn enum_str<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|x| x.as_str().map(String::from))
        .unwrap_or_default()
}

fn str_enum<T: serde::de::DeserializeOwned>(s: &str) -> AppResult<T> {
    serde_json::from_value(serde_json::Value::String(s.to_string()))
        .map_err(|_| lpm_application::AppError::internal(format!("bad enum value in db: {s}")))
}

impl SqliteStore {
    async fn deps_of(&self, id: &str) -> AppResult<Vec<ServiceId>> {
        let rows = sqlx::query("SELECT depends_on_service_id FROM service_dependencies WHERE service_id = ? ORDER BY depends_on_service_id")
            .bind(id)
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?;
        rows.iter().map(|r| parse_id(&r.get::<String, _>(0))).collect()
    }

    async fn row_to_service(&self, r: &SqliteRow) -> AppResult<Service> {
        let id: String = r.get("id");
        let opt_json = |col: &str| -> AppResult<Option<String>> { Ok(r.get::<Option<String>, _>(col)) };
        Ok(Service {
            id: parse_id(&id)?,
            project_id: parse_id(&r.get::<String, _>("project_id"))?,
            name: r.get("name"),
            kind: str_enum(&r.get::<String, _>("kind"))?,
            framework: str_enum(&r.get::<String, _>("framework"))?,
            working_dir: lpm_domain::path::RelativePath::new(&r.get::<String, _>("working_dir"))
                .map_err(|e| lpm_application::AppError::internal(e.to_string()))?,
            command: from_json(&r.get::<String, _>("command"))?,
            install_command: opt_json("install_command")?.map(|s| from_json(&s)).transpose()?,
            package_manager: r
                .get::<Option<String>, _>("package_manager")
                .map(|s| str_enum(&s))
                .transpose()?,
            port_strategy: from_json(&r.get::<String, _>("port_strategy"))?,
            default_port: r.get::<Option<i64>, _>("default_port").map(|p| p as u16),
            preferred_port: r.get::<Option<i64>, _>("preferred_port").map(|p| p as u16),
            health_check: from_json(&r.get::<String, _>("health_check"))?,
            restart_policy: from_json(&r.get::<String, _>("restart_policy"))?,
            env: from_json(&r.get::<String, _>("env"))?,
            depends_on: self.deps_of(&id).await?,
            env_file_sync: opt_json("env_file_sync")?.map(|s| from_json(&s)).transpose()?,
            docker_image: r.get("docker_image"),
            auto_start: r.get::<i64, _>("auto_start") != 0,
            protected: r.get::<i64, _>("protected") != 0,
            user_modified: r.get::<i64, _>("user_modified") != 0,
            missing: r.get::<i64, _>("missing") != 0,
            confidence: r.get::<f64, _>("confidence") as f32,
            sort_order: r.get::<i64, _>("sort_order") as i32,
            created_at: parse_ts(&r.get::<String, _>("created_at"))?,
            updated_at: parse_ts(&r.get::<String, _>("updated_at"))?,
        })
    }
}

#[async_trait]
impl ServiceRepository for SqliteStore {
    async fn list_by_project(&self, project_id: ProjectId) -> AppResult<Vec<Service>> {
        let rows = sqlx::query("SELECT * FROM services WHERE project_id = ? ORDER BY sort_order, name")
            .bind(project_id.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?;
        let mut out = Vec::with_capacity(rows.len());
        for r in &rows {
            out.push(self.row_to_service(r).await?);
        }
        Ok(out)
    }

    async fn get(&self, id: ServiceId) -> AppResult<Option<Service>> {
        let row = sqlx::query("SELECT * FROM services WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        match row {
            Some(r) => Ok(Some(self.row_to_service(&r).await?)),
            None => Ok(None),
        }
    }

    async fn save(&self, s: &Service) -> AppResult<()> {
        let mut tx = self.pool.begin().await.map_err(db_err)?;
        sqlx::query(
            "INSERT INTO services (id, project_id, name, kind, framework, working_dir, command, install_command, package_manager,
               port_strategy, default_port, preferred_port, health_check, restart_policy, env, env_file_sync, docker_image,
               auto_start, user_modified, missing, confidence, sort_order, created_at, updated_at, protected)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, kind=excluded.kind, framework=excluded.framework,
               working_dir=excluded.working_dir, command=excluded.command, install_command=excluded.install_command,
               package_manager=excluded.package_manager, port_strategy=excluded.port_strategy, default_port=excluded.default_port,
               preferred_port=excluded.preferred_port, health_check=excluded.health_check, restart_policy=excluded.restart_policy,
               env=excluded.env, env_file_sync=excluded.env_file_sync, docker_image=excluded.docker_image,
               auto_start=excluded.auto_start, user_modified=excluded.user_modified, missing=excluded.missing,
               confidence=excluded.confidence, sort_order=excluded.sort_order, updated_at=excluded.updated_at,
               protected=excluded.protected",
        )
        .bind(s.id.to_string())
        .bind(s.project_id.to_string())
        .bind(&s.name)
        .bind(enum_str(&s.kind))
        .bind(enum_str(&s.framework))
        .bind(s.working_dir.as_str())
        .bind(to_json(&s.command))
        .bind(s.install_command.as_ref().map(to_json))
        .bind(s.package_manager.as_ref().map(enum_str))
        .bind(to_json(&s.port_strategy))
        .bind(s.default_port.map(i64::from))
        .bind(s.preferred_port.map(i64::from))
        .bind(to_json(&s.health_check))
        .bind(to_json(&s.restart_policy))
        .bind(to_json(&s.env))
        .bind(s.env_file_sync.as_ref().map(to_json))
        .bind(&s.docker_image)
        .bind(s.auto_start as i64)
        .bind(s.user_modified as i64)
        .bind(s.missing as i64)
        .bind(s.confidence as f64)
        .bind(s.sort_order as i64)
        .bind(ts(s.created_at))
        .bind(ts(s.updated_at))
        .bind(s.protected as i64)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
        sqlx::query("DELETE FROM service_dependencies WHERE service_id = ?")
            .bind(s.id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        for d in &s.depends_on {
            sqlx::query("INSERT OR IGNORE INTO service_dependencies (service_id, depends_on_service_id) VALUES (?, ?)")
                .bind(s.id.to_string())
                .bind(d.to_string())
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
        }
        tx.commit().await.map_err(db_err)?;
        Ok(())
    }

    async fn delete(&self, id: ServiceId) -> AppResult<()> {
        sqlx::query("DELETE FROM services WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }
}
