//! Link routes.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use lpm_application::usecases::{LinkInput, LinkPatch};
use lpm_application::views::LinkView;
use lpm_domain::ids::{LinkId, ProjectId};
use serde_json::json;

use crate::error::ApiResult;
use crate::extract::{ApiJson, ApiPath};
use crate::state::AppState;

/// `GET /projects/{id}/links`.
pub async fn list(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ProjectId>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(json!({ "items": st.core.list_links(id).await? })))
}

/// `POST /projects/{id}/links` → 201.
pub async fn create(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ProjectId>,
    ApiJson(i): ApiJson<LinkInput>,
) -> ApiResult<(StatusCode, Json<LinkView>)> {
    Ok((StatusCode::CREATED, Json(st.core.create_link(id, i).await?)))
}

/// `PATCH /links/{id}`.
pub async fn update(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<LinkId>,
    ApiJson(p): ApiJson<LinkPatch>,
) -> ApiResult<Json<LinkView>> {
    Ok(Json(st.core.update_link(id, p).await?))
}

/// `DELETE /links/{id}`.
pub async fn delete(State(st): State<AppState>, ApiPath(id): ApiPath<LinkId>) -> ApiResult<StatusCode> {
    st.core.delete_link(id).await?;
    Ok(StatusCode::NO_CONTENT)
}
