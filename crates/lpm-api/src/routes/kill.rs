//! Kill switch: free a port and "Stop all".

use axum::extract::State;
use axum::Json;
use lpm_application::usecases::kill::{EmergencyStopResult, KillResult, StopAllInput};
use serde::Deserialize;

use crate::error::ApiResult;
use crate::extract::{ApiPath, OptionalJson};
use crate::state::AppState;

/// Kill body.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct KillInput {
    force: Option<bool>,
}

/// `POST /ports/{port}/kill`.
pub async fn kill_port(
    State(st): State<AppState>,
    ApiPath(port): ApiPath<u16>,
    OptionalJson(i): OptionalJson<KillInput>,
) -> ApiResult<Json<KillResult>> {
    let force = i.and_then(|i| i.force).unwrap_or(false);
    Ok(Json(st.core.kill_port(port, force).await?))
}

/// `POST /system/emergency-stop` (`{"confirm":"STOP"}` required).
pub async fn emergency_stop(
    State(st): State<AppState>,
    OptionalJson(i): OptionalJson<StopAllInput>,
) -> ApiResult<Json<EmergencyStopResult>> {
    Ok(Json(st.core.emergency_stop(i.unwrap_or_default()).await?))
}
