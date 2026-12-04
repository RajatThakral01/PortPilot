//! Service CRUD use cases.

use std::collections::BTreeMap;
use std::sync::Arc;

use lpm_domain::event::DomainEvent;
use lpm_domain::graph::check_acyclic;
use lpm_domain::ids::{ProjectId, ServiceId};
use lpm_domain::path::RelativePath;
use lpm_domain::service::{Framework, PortStrategy, RestartPolicy, Service};
use serde_json::json;

use super::{ServiceInput, ServicePatch};
use crate::core::Core;
use crate::error::{AppError, AppResult};
use crate::views::ServiceView;

impl Core {
    /// Services of a project.
    pub async fn list_services(&self, project_id: ProjectId) -> AppResult<Vec<ServiceView>> {
        self.load_project(project_id).await?;
        let allocs = self.allocation_map().await?;
        Ok(self
            .p
            .services
            .list_by_project(project_id)
            .await?
            .into_iter()
            .map(|s| self.view_service(s, &allocs))
            .collect())
    }

    /// One service.
    pub async fn get_service(&self, id: ServiceId) -> AppResult<ServiceView> {
        let s = self.load_service(id).await?;
        let alloc = self.p.registry.get_for_service(id).await?.map(|a| a.port);
        Ok(ServiceView::new(s, self.sup.info(id), alloc))
    }

    /// Validates dependencies: same project and acyclic.
    async fn check_dependencies(&self, service: &Service) -> AppResult<()> {
        let siblings = self.p.services.list_by_project(service.project_id).await?;
        for d in &service.depends_on {
            if !siblings.iter().any(|s| s.id == *d) {
                return Err(AppError::validation(
                    "depends_on",
                    format!("service {d} is not part of this project"),
                ));
            }
        }
        let mut edges: BTreeMap<ServiceId, Vec<ServiceId>> =
            siblings.iter().map(|s| (s.id, s.depends_on.clone())).collect();
        edges.insert(service.id, service.depends_on.clone());
        check_acyclic(&edges)?;
        Ok(())
    }

    async fn check_name_unique(&self, service: &Service) -> AppResult<()> {
        let siblings = self.p.services.list_by_project(service.project_id).await?;
        if siblings
            .iter()
            .any(|s| s.id != service.id && s.name == service.name)
        {
            return Err(AppError::validation(
                "name",
                "a service with this name already exists in the project",
            ));
        }
        Ok(())
    }

    /// Creates a service manually.
    pub async fn create_service(&self, project_id: ProjectId, input: ServiceInput) -> AppResult<ServiceView> {
        let project = self.load_project(project_id).await?;
        let now = lpm_domain::now();
        let s = Service {
            id: ServiceId::new(),
            project_id,
            name: input.name.trim().to_string(),
            kind: input.kind,
            framework: input.framework.unwrap_or(Framework::Custom),
            working_dir: RelativePath::new(input.working_dir.as_deref().unwrap_or(""))
                .map_err(|e| AppError::validation("working_dir", e.to_string()))?,
            command: input.command,
            install_command: input.install_command,
            package_manager: input.package_manager,
            port_strategy: input
                .port_strategy
                .unwrap_or(PortStrategy::Env { var: "PORT".into() }),
            default_port: input.default_port,
            preferred_port: input.preferred_port,
            health_check: input
                .health_check
                .unwrap_or_else(|| self.settings().default_health_check),
            restart_policy: input.restart_policy.unwrap_or(RestartPolicy::Never),
            env: input.env.unwrap_or_default(),
            depends_on: input.depends_on.unwrap_or_default(),
            env_file_sync: input.env_file_sync,
            docker_image: input.docker_image,
            auto_start: input.auto_start.unwrap_or(false),
            protected: input.protected.unwrap_or(false),
            user_modified: true,
            missing: false,
            confidence: 1.0,
            sort_order: project.services.len() as i32,
            created_at: now,
            updated_at: now,
        };
        s.validate()?;
        self.check_name_unique(&s).await?;
        self.check_dependencies(&s).await?;
        self.p.services.save(&s).await?;
        if let Some(port) = s.preferred_port {
            if let Err(e) = self.pin_port(s.id, port).await {
                self.p.services.delete(s.id).await?;
                return Err(e);
            }
        }
        self.publish(DomainEvent::ProjectUpdated { project_id });
        self.get_service(s.id).await
    }

    /// Updates a service. If it is active and the change affects how it is
    /// launched, `apply_restart` must be set (otherwise 409 with
    /// `details.requires_restart = true`); the service is then restarted.
    pub async fn update_service(
        self: &Arc<Self>,
        id: ServiceId,
        patch: ServicePatch,
        apply_restart: bool,
    ) -> AppResult<ServiceView> {
        let old = self.load_service(id).await?;
        let active = self.sup.info(id).state.is_active();
        let needs_restart = active && patch.affects_launch();
        if needs_restart && !apply_restart {
            return Err(
                AppError::conflict("service is running; the change requires a restart")
                    .with_details(json!({ "requires_restart": true })),
            );
        }
        let mut s = old.clone();
        if let Some(v) = patch.name {
            s.name = v.trim().to_string();
        }
        if let Some(v) = patch.kind {
            s.kind = v;
        }
        if let Some(v) = patch.framework {
            s.framework = v;
        }
        if let Some(v) = patch.working_dir {
            s.working_dir =
                RelativePath::new(&v).map_err(|e| AppError::validation("working_dir", e.to_string()))?;
        }
        if let Some(v) = patch.command {
            s.command = v;
        }
        if let Some(v) = patch.install_command {
            s.install_command = v;
        }
        if let Some(v) = patch.package_manager {
            s.package_manager = v;
        }
        if let Some(v) = patch.port_strategy {
            s.port_strategy = v;
        }
        if let Some(v) = patch.preferred_port {
            s.preferred_port = v;
        }
        if let Some(v) = patch.health_check {
            s.health_check = v;
        }
        if let Some(v) = patch.restart_policy {
            s.restart_policy = v;
        }
        if let Some(v) = patch.env {
            s.env = v;
        }
        if let Some(v) = patch.depends_on {
            let mut v = v;
            v.dedup();
            s.depends_on = v;
        }
        if let Some(v) = patch.env_file_sync {
            s.env_file_sync = v;
        }
        if let Some(v) = patch.docker_image {
            s.docker_image = v.filter(|x| !x.trim().is_empty());
        }
        if let Some(v) = patch.auto_start {
            s.auto_start = v;
        }
        if let Some(v) = patch.protected {
            s.protected = v;
        }
        if let Some(v) = patch.sort_order {
            s.sort_order = v;
        }
        s.validate()?;
        self.check_name_unique(&s).await?;
        self.check_dependencies(&s).await?;
        if s.preferred_port != old.preferred_port {
            if let Some(port) = s.preferred_port {
                self.pin_port(id, port).await?;
            } else if let Some(a) = self.p.registry.get_for_service(id).await? {
                self.p.registry.try_reserve(a.port, id, false).await?;
            }
        }
        if s == old {
            return self.get_service(id).await;
        }
        s.user_modified = true;
        s.updated_at = lpm_domain::now();
        self.p.services.save(&s).await?;
        self.publish(DomainEvent::ProjectUpdated {
            project_id: s.project_id,
        });
        if needs_restart {
            let core = self.clone();
            tokio::spawn(async move {
                if let Err(e) = core.restart_service(id).await {
                    tracing::warn!(service = %id, error = %e, "restart after update failed");
                }
            });
        }
        self.get_service(id).await
    }

    /// Deletes a stopped service (releases its port).
    pub async fn delete_service(&self, id: ServiceId) -> AppResult<()> {
        let s = self.load_service(id).await?;
        if self.sup.info(id).state.is_active() {
            return Err(AppError::invalid_state("stop the service before deleting it"));
        }
        if let Some(port) = self.p.registry.release(id).await? {
            self.publish(DomainEvent::PortReleased { port, service_id: id });
        }
        // Remove the service from siblings' dependency lists.
        for mut sib in self.p.services.list_by_project(s.project_id).await? {
            if sib.depends_on.contains(&id) {
                sib.depends_on.retain(|d| *d != id);
                self.p.services.save(&sib).await?;
            }
        }
        self.p.services.delete(id).await?;
        self.sup.forget(id);
        self.publish(DomainEvent::ProjectUpdated {
            project_id: s.project_id,
        });
        Ok(())
    }
}
