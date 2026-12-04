//! Route table: `/healthz` and every `/api/v1` endpoint.

mod config;
mod events_ws;
mod folders;
mod kill;
mod links;
mod logs;
mod ports;
mod projects;
mod services;
mod system;

use axum::routing::{get, post, put};
use axum::Router;

use crate::state::AppState;

/// All `/healthz` and `/api/v1` routes.
pub fn api_routes() -> Router<AppState> {
    let v1 = Router::new()
        // system & settings
        .route(
            "/settings",
            get(system::get_settings).patch(system::patch_settings),
        )
        .route("/settings/workspace-roots", post(system::add_root))
        .route(
            "/settings/workspace-roots/{id}",
            axum::routing::delete(system::remove_root),
        )
        .route("/workspace/scan", post(system::start_scan))
        .route("/workspace/scans/{id}", get(system::get_scan))
        // projects
        .route("/projects", get(projects::list).post(projects::register))
        .route(
            "/projects/{id}",
            get(projects::get)
                .patch(projects::update)
                .delete(projects::delete),
        )
        .route("/projects/{id}/start", post(projects::start))
        .route("/projects/{id}/stop", post(projects::stop))
        .route("/projects/{id}/restart", post(projects::restart))
        .route(
            "/projects/{id}/services",
            get(services::list).post(services::create),
        )
        .route("/projects/{id}/links", get(links::list).post(links::create))
        // services
        .route(
            "/services/{id}",
            get(services::get)
                .patch(services::update)
                .delete(services::delete),
        )
        .route("/services/{id}/start", post(services::start))
        .route("/services/{id}/stop", post(services::stop))
        .route("/services/{id}/restart", post(services::restart))
        .route("/services/{id}/logs", get(logs::tail))
        .route("/services/{id}/logs/download", get(logs::download))
        .route("/services/{id}/runs", get(logs::runs))
        .route("/services/{id}/port", put(ports::pin).delete(ports::release))
        .route("/services/{id}/port/reassign", post(ports::reassign))
        .route("/services/{id}/env", get(config::env))
        .route("/services/{id}/config/preview", post(config::preview))
        .route("/services/{id}/config/apply", post(config::apply))
        .route("/services/{id}/config/changes", get(config::changes))
        .route("/config/changes/{id}/revert", post(config::revert))
        // ports & links
        .route("/ports", get(ports::overview))
        .route("/ports/check", get(ports::check))
        .route("/ports/listeners", get(ports::listeners))
        .route("/ports/blocklist", post(ports::block))
        .route("/ports/blocklist/{port}", axum::routing::delete(ports::unblock))
        .route(
            "/links/{id}",
            axum::routing::patch(links::update).delete(links::delete),
        )
        // kill switch
        .route("/ports/{port}/kill", post(kill::kill_port))
        .route("/system/emergency-stop", post(kill::emergency_stop))
        .route("/system/shutdown", post(system::shutdown))
        // folder picker & runner
        .route("/fs/folders", get(folders::browse))
        .route("/fs/resolve", post(folders::resolve))
        .route("/runner/folder", post(folders::run_folder))
        // events
        .route("/events", get(events_ws::upgrade));
    Router::new()
        .route("/healthz", get(system::healthz))
        .nest("/api/v1", v1)
}
