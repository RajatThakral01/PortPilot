//! Service link use cases.

use lpm_domain::event::DomainEvent;
use lpm_domain::ids::{LinkId, ProjectId, ServiceId};
use lpm_domain::link::{LinkStatus, ServiceLink, DEFAULT_URL_TEMPLATE};

use super::{LinkInput, LinkPatch};
use crate::core::Core;
use crate::error::{AppError, AppResult};
use crate::views::LinkView;

impl Core {
    async fn link_view(&self, link: ServiceLink) -> AppResult<LinkView> {
        let resolved_value = self
            .p
            .registry
            .get_for_service(link.provider_service_id)
            .await?
            .map(|a| link.resolve(a.port));
        Ok(LinkView { link, resolved_value })
    }

    /// Links of a project.
    pub async fn list_links(&self, project_id: ProjectId) -> AppResult<Vec<LinkView>> {
        self.load_project(project_id).await?;
        let mut out = Vec::new();
        for l in self.p.links.list_by_project(project_id).await? {
            out.push(self.link_view(l).await?);
        }
        Ok(out)
    }

    async fn ensure_in_project(&self, project_id: ProjectId, id: ServiceId, field: &str) -> AppResult<()> {
        let s = self.p.services.get(id).await?;
        if s.map(|s| s.project_id) != Some(project_id) {
            return Err(AppError::validation(field, "service is not part of this project"));
        }
        Ok(())
    }

    /// Adds the provider to the consumer's dependencies (if acyclic) when a link becomes active.
    async fn add_link_dependency(&self, link: &ServiceLink) -> AppResult<()> {
        let mut consumer = self.load_service(link.consumer_service_id).await?;
        if consumer.depends_on.contains(&link.provider_service_id) {
            return Ok(());
        }
        let siblings = self.p.services.list_by_project(consumer.project_id).await?;
        let mut edges: std::collections::BTreeMap<_, _> =
            siblings.iter().map(|s| (s.id, s.depends_on.clone())).collect();
        let mut deps = consumer.depends_on.clone();
        deps.push(link.provider_service_id);
        edges.insert(consumer.id, deps.clone());
        if lpm_domain::graph::check_acyclic(&edges).is_ok() {
            consumer.depends_on = deps;
            consumer.updated_at = lpm_domain::now();
            self.p.services.save(&consumer).await?;
        }
        Ok(())
    }

    /// Creates an active link.
    pub async fn create_link(&self, project_id: ProjectId, input: LinkInput) -> AppResult<LinkView> {
        self.load_project(project_id).await?;
        self.ensure_in_project(project_id, input.consumer_service_id, "consumer_service_id")
            .await?;
        self.ensure_in_project(project_id, input.provider_service_id, "provider_service_id")
            .await?;
        let link = ServiceLink {
            id: LinkId::new(),
            project_id,
            consumer_service_id: input.consumer_service_id,
            provider_service_id: input.provider_service_id,
            env_var: input.env_var.trim().to_string(),
            url_template: input
                .url_template
                .unwrap_or_else(|| DEFAULT_URL_TEMPLATE.to_string()),
            status: LinkStatus::Active,
            created_at: lpm_domain::now(),
        };
        link.validate()?;
        self.p.links.save(&link).await?;
        self.add_link_dependency(&link).await?;
        self.publish(DomainEvent::ProjectUpdated { project_id });
        self.link_view(link).await
    }

    /// Updates status / env var / template.
    pub async fn update_link(&self, id: LinkId, patch: LinkPatch) -> AppResult<LinkView> {
        let mut link = self
            .p
            .links
            .get(id)
            .await?
            .ok_or_else(|| AppError::not_found("link", id))?;
        let was_active = link.status == LinkStatus::Active;
        if let Some(s) = patch.status {
            link.status = s;
        }
        if let Some(v) = patch.env_var {
            link.env_var = v.trim().to_string();
        }
        if let Some(t) = patch.url_template {
            link.url_template = t;
        }
        link.validate()?;
        self.p.links.save(&link).await?;
        if !was_active && link.status == LinkStatus::Active {
            self.add_link_dependency(&link).await?;
        }
        self.publish(DomainEvent::ProjectUpdated {
            project_id: link.project_id,
        });
        self.link_view(link).await
    }

    /// Deletes a link.
    pub async fn delete_link(&self, id: LinkId) -> AppResult<()> {
        let link = self
            .p
            .links
            .get(id)
            .await?
            .ok_or_else(|| AppError::not_found("link", id))?;
        self.p.links.delete(id).await?;
        self.publish(DomainEvent::ProjectUpdated {
            project_id: link.project_id,
        });
        Ok(())
    }
}
