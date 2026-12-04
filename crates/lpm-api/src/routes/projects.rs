//! Project routes.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use lpm_application::usecases::{ProjectPatch, RegisterProjectInput};
use lpm_application::views::ProjectView;
use lpm_domain::ids::ProjectId;
use serde::Deserialize;
use serde_json::json;

use crate::error::ApiResult;
use crate::extract::{ApiJson, ApiPath, ApiQuery};
use crate::state::AppState;

/// List filters.
#[derive(Deserialize)]
pub struct ListQuery {
    status: Option<String>,
    tag: Option<String>,
    q: Option<String>,
}

/// `GET /projects`.
pub async fn list(
    State(st): State<AppState>,
    ApiQuery(q): ApiQuery<ListQuery>,
) -> ApiResult<impl IntoResponse> {
    let items = st
        .core
        .list_projects(q.status.as_deref(), q.tag.as_deref(), q.q.as_deref())
        .await?;
    Ok(Json(json!({ "items": items })))
}

/// `POST /projects` → 201.
pub async fn register(
    State(st): State<AppState>,
    ApiJson(i): ApiJson<RegisterProjectInput>,
) -> ApiResult<(StatusCode, Json<ProjectView>)> {
    Ok((StatusCode::CREATED, Json(st.core.register_project(i).await?)))
}

/// `GET /projects/{id}`.
pub async fn get(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ProjectId>,
) -> ApiResult<Json<ProjectView>> {
    Ok(Json(st.core.get_project(id).await?))
}

/// `PATCH /projects/{id}` (name, tags).
pub async fn update(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ProjectId>,
    ApiJson(p): ApiJson<ProjectPatch>,
) -> ApiResult<Json<ProjectView>> {
    Ok(Json(st.core.update_project(id, p).await?))
}

/// `DELETE /projects/{id}`.
pub async fn delete(State(st): State<AppState>, ApiPath(id): ApiPath<ProjectId>) -> ApiResult<StatusCode> {
    st.core.delete_project(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /projects/{id}/start` → 202 `{order}`.
pub async fn start(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ProjectId>,
) -> ApiResult<impl IntoResponse> {
    let order = st.core.start_project(id).await?;
    Ok((StatusCode::ACCEPTED, Json(json!({ "order": order }))))
}

/// `POST /projects/{id}/stop` → 202 `{order}`.
pub async fn stop(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ProjectId>,
) -> ApiResult<impl IntoResponse> {
    let order = st.core.stop_project(id).await?;
    Ok((StatusCode::ACCEPTED, Json(json!({ "order": order }))))
}

/// `POST /projects/{id}/restart` → 202 `{order}`.
pub async fn restart(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ProjectId>,
) -> ApiResult<impl IntoResponse> {
    let order = st.core.restart_project(id).await?;
    Ok((StatusCode::ACCEPTED, Json(json!({ "order": order }))))
}
