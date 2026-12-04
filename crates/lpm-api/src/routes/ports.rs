//! Port routes.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use lpm_application::views::{PortAllocationView, PortCheck, PortsOverview};
use lpm_domain::ids::ServiceId;
use serde::Deserialize;

use crate::error::ApiResult;
use crate::extract::{ApiJson, ApiPath, ApiQuery};
use crate::state::AppState;

/// `GET /ports`.
pub async fn overview(State(st): State<AppState>) -> ApiResult<Json<PortsOverview>> {
    Ok(Json(st.core.ports_overview().await?))
}

/// `?port=`.
#[derive(Deserialize)]
pub struct CheckQuery {
    port: u16,
}

/// `GET /ports/check`.
pub async fn check(
    State(st): State<AppState>,
    ApiQuery(q): ApiQuery<CheckQuery>,
) -> ApiResult<Json<PortCheck>> {
    Ok(Json(st.core.check_port(q.port).await?))
}

/// Pin body.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinInput {
    port: u16,
}

/// `PUT /services/{id}/port`.
pub async fn pin(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ServiceId>,
    ApiJson(i): ApiJson<PinInput>,
) -> ApiResult<Json<PortAllocationView>> {
    Ok(Json(st.core.pin_port(id, i.port).await?))
}

/// `POST /services/{id}/port/reassign`.
pub async fn reassign(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ServiceId>,
) -> ApiResult<Json<PortAllocationView>> {
    Ok(Json(st.core.reassign_port(id).await?))
}

/// `DELETE /services/{id}/port`.
pub async fn release(State(st): State<AppState>, ApiPath(id): ApiPath<ServiceId>) -> ApiResult<StatusCode> {
    st.core.release_port(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Blocklist body.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockInput {
    port: u16,
    #[serde(default)]
    reason: String,
}

/// `POST /ports/blocklist` → 201.
pub async fn block(State(st): State<AppState>, ApiJson(i): ApiJson<BlockInput>) -> ApiResult<StatusCode> {
    st.core.block_port(i.port, i.reason).await?;
    Ok(StatusCode::CREATED)
}

/// `DELETE /ports/blocklist/{port}`.
pub async fn unblock(State(st): State<AppState>, ApiPath(port): ApiPath<u16>) -> ApiResult<StatusCode> {
    st.core.unblock_port(port).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /ports/listeners`: every listening TCP port on the host.
pub async fn listeners(
    State(st): State<AppState>,
) -> ApiResult<Json<lpm_application::usecases::listeners::ListenersOverview>> {
    Ok(Json(st.core.scan_listeners().await?))
}
