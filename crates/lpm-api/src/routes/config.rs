//! Env view and env-file sync routes.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use lpm_application::ports::ConfigChange;
use lpm_application::views::{ConfigPreview, EnvView};
use lpm_domain::ids::{ConfigChangeId, ServiceId};
use serde::Deserialize;
use serde_json::json;

use crate::error::ApiResult;
use crate::extract::{ApiPath, ApiQuery, OptionalJson};
use crate::state::AppState;

/// `GET /services/{id}/env`.
pub async fn env(State(st): State<AppState>, ApiPath(id): ApiPath<ServiceId>) -> ApiResult<Json<EnvView>> {
    Ok(Json(st.core.service_env(id).await?))
}

/// `{ "file"?: string }`.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct FileInput {
    file: Option<String>,
}

/// `POST /services/{id}/config/preview`.
pub async fn preview(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ServiceId>,
    OptionalJson(i): OptionalJson<FileInput>,
) -> ApiResult<Json<ConfigPreview>> {
    Ok(Json(
        st.core.preview_config(id, i.unwrap_or_default().file).await?,
    ))
}

/// `POST /services/{id}/config/apply` → 201.
pub async fn apply(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ServiceId>,
    OptionalJson(i): OptionalJson<FileInput>,
) -> ApiResult<(StatusCode, Json<ConfigChange>)> {
    Ok((
        StatusCode::CREATED,
        Json(st.core.apply_config(id, i.unwrap_or_default().file).await?),
    ))
}

/// `GET /services/{id}/config/changes`.
pub async fn changes(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ServiceId>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(json!({ "items": st.core.list_config_changes(id).await? })))
}

/// `?force=true`.
#[derive(Deserialize)]
pub struct ForceQuery {
    force: Option<bool>,
}

/// `POST /config/changes/{id}/revert`.
pub async fn revert(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ConfigChangeId>,
    ApiQuery(q): ApiQuery<ForceQuery>,
) -> ApiResult<Json<ConfigChange>> {
    Ok(Json(st.core.revert_config(id, q.force.unwrap_or(false)).await?))
}
