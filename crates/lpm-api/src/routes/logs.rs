//! Logs and run history routes.

use axum::extract::State;
use axum::http::{header, HeaderValue};
use axum::response::{IntoResponse, Response};
use axum::Json;
use lpm_domain::ids::{RunId, ServiceId};
use serde::Deserialize;
use serde_json::json;

use crate::error::ApiResult;
use crate::extract::{ApiPath, ApiQuery};
use crate::state::AppState;

/// `?tail=&q=`.
#[derive(Deserialize)]
pub struct TailQuery {
    tail: Option<usize>,
    q: Option<String>,
}

/// `GET /services/{id}/logs`.
pub async fn tail(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ServiceId>,
    ApiQuery(q): ApiQuery<TailQuery>,
) -> ApiResult<impl IntoResponse> {
    let lines = st
        .core
        .tail_logs(id, q.tail.unwrap_or(200), q.q.as_deref())
        .await?;
    Ok(Json(json!({ "lines": lines })))
}

/// `?run_id=`.
#[derive(Deserialize)]
pub struct DownloadQuery {
    run_id: Option<RunId>,
}

/// `GET /services/{id}/logs/download` → text/plain attachment.
pub async fn download(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ServiceId>,
    ApiQuery(q): ApiQuery<DownloadQuery>,
) -> ApiResult<Response> {
    let (name, content) = st.core.download_log(id, q.run_id).await?;
    let mut resp = content.into_response();
    let h = resp.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    Ok(resp)
}

/// `?limit=`.
#[derive(Deserialize)]
pub struct LimitQuery {
    limit: Option<u32>,
}

/// `GET /services/{id}/runs`.
pub async fn runs(
    State(st): State<AppState>,
    ApiPath(id): ApiPath<ServiceId>,
    ApiQuery(q): ApiQuery<LimitQuery>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(
        json!({ "items": st.core.list_runs(id, q.limit.unwrap_or(20)).await? }),
    ))
}
