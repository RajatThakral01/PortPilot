//! Folder picker and "run a folder".

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use lpm_application::ports::FolderHint;
use lpm_application::usecases::folders::{FolderListing, FolderMatches, RunFolder};
use lpm_application::views::ProjectView;
use serde::Deserialize;

use crate::error::ApiResult;
use crate::extract::{ApiJson, ApiQuery};
use crate::state::AppState;

/// `?path=` (absent = starting places).
#[derive(Deserialize)]
pub struct BrowseQuery {
    path: Option<String>,
}

/// `GET /fs/folders`.
pub async fn browse(
    State(st): State<AppState>,
    ApiQuery(q): ApiQuery<BrowseQuery>,
) -> ApiResult<Json<FolderListing>> {
    Ok(Json(st.core.browse_folders(q.path).await?))
}

/// `POST /fs/resolve`: find the folder chosen in the browser's folder dialog.
pub async fn resolve(
    State(st): State<AppState>,
    ApiJson(hint): ApiJson<FolderHint>,
) -> ApiResult<Json<FolderMatches>> {
    Ok(Json(st.core.resolve_folder(hint).await?))
}

/// `POST /runner/folder`: register the folder if needed and start it.
pub async fn run_folder(
    State(st): State<AppState>,
    ApiJson(i): ApiJson<RunFolder>,
) -> ApiResult<(StatusCode, Json<ProjectView>)> {
    Ok((StatusCode::ACCEPTED, Json(st.core.run_folder(i).await?)))
}
