//! Health, settings, workspace roots and scans.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use lpm_application::views::{ScanResult, SettingsView};
use lpm_application::SettingsPatch;
use lpm_domain::ids::WorkspaceRootId;
use lpm_domain::project::WorkspaceRoot;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::ApiResult;
use crate::extract::{ApiJson, ApiPath, OptionalJson};
use crate::state::AppState;

/// `POST /system/shutdown`: stops PortPilot gracefully, as Ctrl-C would.
/// Used by `lpm daemon stop`.
pub async fn shutdown(State(st): State<AppState>) -> ApiResult<StatusCode> {
    st.stop_server.notify_one();
    Ok(StatusCode::ACCEPTED)
}

/// `GET /healthz` (no token needed).
pub async fn healthz(State(st): State<AppState>) -> Json<Value> {
    Json(json!({ "status": "ok", "version": st.version, "runtime": st.core.runtime_kind() }))
}

/// `GET /settings`.
pub async fn get_settings(State(st): State<AppState>) -> ApiResult<Json<SettingsView>> {
    Ok(Json(st.core.get_settings().await?))
}

/// `PATCH /settings`.
pub async fn patch_settings(
    State(st): State<AppState>,
    ApiJson(p): ApiJson<SettingsPatch>,
) -> ApiResult<Json<SettingsView>> {
    Ok(Json(st.core.update_settings(p).await?))
}

/// Body of `POST /settings/workspace-roots`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RootInput {
    path: String,
}

/// `POST /settings/workspace-roots`.
pub async fn add_root(
    State(st): State<AppState>,
    ApiJson(i): ApiJson<RootInput>,
) -> ApiResult<(StatusCode, Json<WorkspaceRoot>)> {
    Ok((
        StatusCode::CREATED,
        Json(st.core.add_workspace_root(&i.path).await?),
    ))
}

/// `DELETE /settings/workspace-roots/{id}`.
pub async fn remove_root(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<WorkspaceRootId>,
) -> ApiResult<StatusCode> {
    st.core.remove_workspace_root(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Body of `POST /workspace/scan`.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ScanInput {
    root_ids: Option<Vec<WorkspaceRootId>>,
    depth: Option<u8>,
}

/// `POST /workspace/scan` → 202.
pub async fn start_scan(
    State(st): State<AppState>,
    OptionalJson(i): OptionalJson<ScanInput>,
) -> ApiResult<impl IntoResponse> {
    let i = i.unwrap_or_default();
    let id = st.core.start_scan(i.root_ids, i.depth).await?;
    Ok((StatusCode::ACCEPTED, Json(json!({ "scan_id": id }))))
}

/// `GET /workspace/scans/{id}`.
pub async fn get_scan(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> ApiResult<Json<ScanResult>> {
    Ok(Json(st.core.get_scan(&id)?))
}
