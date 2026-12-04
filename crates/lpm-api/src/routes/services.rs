//! Service routes (CRUD + lifecycle).

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use lpm_application::usecases::{ServiceInput, ServicePatch};
use lpm_application::views::ServiceView;
use lpm_domain::ids::{ProjectId, ServiceId};
use serde::Deserialize;
use serde_json::json;

use crate::error::ApiResult;
use crate::extract::{ApiJson, ApiPath, ApiQuery, OptionalJson};
use crate::state::AppState;

/// `GET /projects/{id}/services`.
pub async fn list(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ProjectId>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(json!({ "items": st.core.list_services(id).await? })))
}

/// `POST /projects/{id}/services` → 201.
pub async fn create(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ProjectId>,
    ApiJson(i): ApiJson<ServiceInput>,
) -> ApiResult<(StatusCode, Json<ServiceView>)> {
    Ok((StatusCode::CREATED, Json(st.core.create_service(id, i).await?)))
}

/// `GET /services/{id}`.
pub async fn get(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ServiceId>,
) -> ApiResult<Json<ServiceView>> {
    Ok(Json(st.core.get_service(id).await?))
}

/// `?apply=restart`.
#[derive(Deserialize)]
pub struct ApplyQuery {
    apply: Option<String>,
}

/// `PATCH /services/{id}`.
pub async fn update(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ServiceId>,
    ApiQuery(q): ApiQuery<ApplyQuery>,
    ApiJson(p): ApiJson<ServicePatch>,
) -> ApiResult<Json<ServiceView>> {
    let restart = q.apply.as_deref() == Some("restart");
    Ok(Json(st.core.update_service(id, p, restart).await?))
}

/// `DELETE /services/{id}`.
pub async fn delete(State(st): State<AppState>, ApiPath(id): ApiPath<ServiceId>) -> ApiResult<StatusCode> {
    st.core.delete_service(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /services/{id}/start` → 202.
pub async fn start(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ServiceId>,
) -> ApiResult<(StatusCode, Json<ServiceView>)> {
    Ok((StatusCode::ACCEPTED, Json(st.core.start_service(id).await?)))
}

/// Stop body.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct StopInput {
    force: Option<bool>,
}

/// `POST /services/{id}/stop` → 202.
pub async fn stop(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ServiceId>,
    OptionalJson(i): OptionalJson<StopInput>,
) -> ApiResult<(StatusCode, Json<ServiceView>)> {
    let force = i.and_then(|i| i.force).unwrap_or(false);
    Ok((
        StatusCode::ACCEPTED,
        Json(st.core.stop_service(id, false, force).await?),
    ))
}

/// `POST /services/{id}/restart` → 202.
pub async fn restart(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ServiceId>,
) -> ApiResult<(StatusCode, Json<ServiceView>)> {
    Ok((StatusCode::ACCEPTED, Json(st.core.restart_service(id).await?)))
}
