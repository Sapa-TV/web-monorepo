//! Thin HTTP layer for session/admin/root endpoints (`/api`).
//!
//! Boundary: handlers extract params -> call a service -> map to a DTO -> return a status.
//! No business logic (`if`/`match`/`for`/`loop`) is allowed here; enforced by the ast-grep
//! rule `.sg/rules/no-control-flow-in-api.yml`. Exceptions (allowlisted): `auth.rs` (middleware).
#![allow(clippy::exhaustive_structs)]

pub mod admin;
pub mod auth;
pub mod catalog;
pub mod orders;
pub mod push;
pub mod session;
pub mod srs;
pub mod stream;

use axum::Router;
use axum::middleware::from_fn_with_state;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::auth::require_admin;
use crate::api::auth::require_root;
use crate::api::auth::require_same_origin;
use crate::api::auth::require_session;
use composition::state::AppState;

fn public_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::<AppState>::new()
        .routes(routes!(health))
        .routes(routes!(version))
        .merge(stream::public_router())
        .merge(srs::public_router())
        .merge(orders::public_router())
        .merge(push::public_router())
        .merge(session::public_router())
}

#[utoipa::path(
    get,
    path = "/health",
    tag = "system",
    responses((status = 200, description = "Service is up", body = str))
)]
async fn health() -> &'static str {
    "ok"
}

#[utoipa::path(
    get,
    path = "/version",
    tag = "system",
    responses((status = 200, description = "Build version info", body = Object))
)]
async fn version() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "git_sha": option_env!("GIT_SHA").unwrap_or("unknown"),
    }))
}

fn assemble(inner: OpenApiRouter<AppState>) -> OpenApiRouter<AppState> {
    OpenApiRouter::<AppState>::new().nest("/api", inner)
}

pub fn openapi_router() -> OpenApiRouter<AppState> {
    assemble(
        public_router()
            .merge(session::session_router())
            .merge(push::session_router())
            .merge(admin::session_router())
            .merge(admin::root_router()),
    )
}

pub fn router(state: AppState) -> Router {
    let session_layer = from_fn_with_state(state.clone(), require_session);
    let admin_layer = from_fn_with_state(state.clone(), require_admin);
    let root_layer = from_fn_with_state(state.clone(), require_root);
    let csrf_layer = from_fn_with_state(state.clone(), require_same_origin);

    let admin_protected = admin::session_router().route_layer(admin_layer);
    let root_protected = admin::root_router().route_layer(root_layer);
    let session_protected = session::session_router()
        .merge(push::session_router())
        .merge(admin_protected)
        .merge(root_protected)
        .route_layer(session_layer);

    let documented: Router = assemble(public_router().merge(session_protected))
        .layer(csrf_layer)
        .with_state(state.clone())
        .into();
    documented.merge(catalog::router(state))
}
