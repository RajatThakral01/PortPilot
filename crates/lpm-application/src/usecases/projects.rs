//! Project use cases: list, get, register, update, delete.

use std::collections::HashMap;
use std::path::Path;

use lpm_domain::event::DomainEvent;
use lpm_domain::ids::{ProjectId, ServiceId};
use lpm_domain::project::Project;
use lpm_domain::service::Service;

use super::{ProjectPatch, RegisterProjectInput};
use crate::core::Core;
use crate::error::{AppError, AppResult, ErrorKind};
use crate::views::{ProjectView, ServiceView};

impl Core {
    /// Allocations keyed by service.
    pub(crate) async fn allocation_map(&self) -> AppResult<HashMap<ServiceId, u16>> {
        Ok(self
            .p
            .registry
            .list()
            .await?
            .into_iter()
            .map(|a| (a.service_id, a.port))
            .collect())
    }

    pub(crate) fn view_service(&self, s: Service, allocs: &HashMap<ServiceId, u16>) -> ServiceView {
        let info = self.sup.info(s.id);
        let alloc = allocs.get(&s.id).copied();
        ServiceView::new(s, info, alloc)
    }

    pub(crate) fn view_project(&self, mut p: Project, allocs: &HashMap<ServiceId, u16>) -> ProjectView {
        let services = std::mem::take(&mut p.services)
            .into_iter()
            .map(|s| self.view_service(s, allocs))
            .collect();
        ProjectView::new(p, services)
    }

    /// Lists projects, optionally filtered by status, tag and a name/path query.
    pub async fn list_projects(
        &self,
        status: Option<&str>,
        tag: Option<&str>,
        q: Option<&str>,
    ) -> AppResult<Vec<ProjectView>> {
        let allocs = self.allocation_map().await?;
        let q = q.map(str::to_lowercase);
        let views = self
            .p
            .projects
            .list()
            .await?
            .into_iter()
            .filter(|p| tag.is_none_or(|t| p.tags.iter().any(|x| x == t)))
            .filter(|p| {
                q.as_ref().is_none_or(|q| {
                    p.name.to_lowercase().contains(q)
                        || p.root_path.to_string_lossy().to_lowercase().contains(q)
                })
            })
            .map(|p| self.view_project(p, &allocs))
            .filter(|v| {
                status.is_none_or(|s| {
                    serde_json::to_value(v.status)
                        .ok()
                        .and_then(|x| x.as_str().map(|x| x == s))
                        == Some(true)
                })
            })
            .collect();
        Ok(views)
    }

    /// One project.
    pub async fn get_project(&self, id: ProjectId) -> AppResult<ProjectView> {
        let p = self.load_project(id).await?;
        Ok(self.view_project(p, &self.allocation_map().await?))
    }

    /// Registers a project by path.
    pub async fn register_project(&self, input: RegisterProjectInput) -> AppResult<ProjectView> {
        let raw = input.root_path.trim();
        if raw.is_empty() {
            return Err(AppError::validation("root_path", "must not be empty"));
        }
        let path = Path::new(raw);
        if !path.is_absolute() {
            return Err(AppError::validation("root_path", "must be an absolute path"));
        }
        let root = self.p.detector.canonicalize_dir(path).await?;
        self.check_path_allowed(&root)?;
        if self.p.projects.find_by_path(&root).await?.is_some() {
            return Err(AppError::conflict(format!(
                "project at {} already exists",
                root.display()
            )));
        }
        let detected = self.p.detector.detect_at(&root).await?;
        let (name, detected) = match detected {
            Some(d) if !d.services.is_empty() => (d.name.clone(), Some(d)),
            _ if input.allow_empty => {
                (root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "project".into()), None)
            }
            _ => {
                return Err(AppError::new(ErrorKind::ValidationError, "no runnable services detected at this path")
                    .with_details(serde_json::json!({ "no_run_command": true, "fields": { "root_path": "nothing detected (set allow_empty to create anyway)" } })))
            }
        };
        let roots = self.p.settings.list_roots().await?;
        let ws = roots
            .iter()
            .find(|r| lpm_domain::path::is_within(&r.path, &root))
            .map(|r| r.id);
        let now = lpm_domain::now();
        let mut project = Project {
            id: ProjectId::new(),
            name: input.name.filter(|n| !n.trim().is_empty()).unwrap_or(name),
            root_path: root,
            workspace_root_id: ws,
            tags: vec![],
            auto_detected: false,
            missing: false,
            services: vec![],
            created_at: now,
            updated_at: now,
            last_scanned_at: Some(now),
        };
        project.validate()?;
        self.p.projects.save(&project).await?;
        if let Some(d) = detected {
            self.insert_detected(&mut project, &d).await?;
        }
        self.publish(DomainEvent::ProjectUpdated {
            project_id: project.id,
        });
        self.get_project(project.id).await
    }

    /// Updates name/tags.
    pub async fn update_project(&self, id: ProjectId, patch: ProjectPatch) -> AppResult<ProjectView> {
        let mut p = self.load_project(id).await?;
        if let Some(n) = patch.name {
            p.name = n.trim().to_string();
        }
        if let Some(t) = patch.tags {
            let mut t: Vec<String> = t.into_iter().map(|x| x.trim().to_string()).collect();
            t.dedup();
            p.tags = t;
        }
        p.validate()?;
        p.updated_at = lpm_domain::now();
        self.p.projects.save(&p).await?;
        self.publish(DomainEvent::ProjectUpdated { project_id: id });
        self.get_project(id).await
    }

    /// Deletes a project (must be fully stopped). Files on disk are untouched.
    pub async fn delete_project(&self, id: ProjectId) -> AppResult<()> {
        let p = self.load_project(id).await?;
        if p.services.iter().any(|s| self.sup.info(s.id).state.is_active()) {
            return Err(AppError::invalid_state(
                "stop all services before deleting the project",
            ));
        }
        for s in &p.services {
            if let Some(port) = self.p.registry.release(s.id).await? {
                self.publish(DomainEvent::PortReleased {
                    port,
                    service_id: s.id,
                });
            }
            self.sup.forget(s.id);
        }
        self.p.projects.delete(id).await?;
        self.publish(DomainEvent::ProjectUpdated { project_id: id });
        Ok(())
    }
}
