//! Service links: "consumer gets env var X = URL of provider".

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::ids::{LinkId, ProjectId, ServiceId};
use crate::service::validate_env_key;
use crate::DomainError;

/// Default URL template for links.
pub const DEFAULT_URL_TEMPLATE: &str = "http://localhost:{port}";

/// Lifecycle of a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkStatus {
    /// Inferred by a scan, awaiting user acceptance. Not injected.
    Proposed,
    /// Injected at start.
    Active,
    /// Rejected by the user.
    Ignored,
}

/// A directed link from a consumer service to a provider service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceLink {
    /// Identifier.
    pub id: LinkId,
    /// Project both services belong to.
    pub project_id: ProjectId,
    /// Service that receives the env var.
    pub consumer_service_id: ServiceId,
    /// Service whose port is injected.
    pub provider_service_id: ServiceId,
    /// Env var name.
    pub env_var: String,
    /// Template with `{port}` placeholder.
    pub url_template: String,
    /// Status.
    pub status: LinkStatus,
    /// Creation time.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

impl ServiceLink {
    /// Validates env var name, template and endpoints.
    pub fn validate(&self) -> Result<(), DomainError> {
        if self.consumer_service_id == self.provider_service_id {
            return Err(DomainError::validation(
                "provider_service_id",
                "consumer and provider must differ",
            ));
        }
        validate_env_key(&self.env_var, "env_var")?;
        if !self
            .env_var
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(DomainError::validation("env_var", "must be UPPER_SNAKE_CASE"));
        }
        if !self.url_template.contains("{port}") || self.url_template.len() > 500 {
            return Err(DomainError::validation(
                "url_template",
                "must contain {port} (max 500 chars)",
            ));
        }
        Ok(())
    }

    /// Resolves the template for a provider port.
    pub fn resolve(&self, provider_port: u16) -> String {
        resolve_template(&self.url_template, provider_port)
    }
}

/// Replaces `{port}` in a URL template.
pub fn resolve_template(template: &str, port: u16) -> String {
    template.replace("{port}", &port.to_string())
}
