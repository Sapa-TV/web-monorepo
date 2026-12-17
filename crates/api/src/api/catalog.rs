use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, header};
use axum::response::Response;
use axum::routing::get;

use composition::state::AppState;

use crate::catalog_http::catalog_archive_response;

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/catalog/archive", get(catalog_archive))
        .with_state(state)
}

async fn catalog_archive(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let if_none_match = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok());
    catalog_archive_response(&state.catalog, if_none_match)
}

#[cfg(test)]
#[path = "catalog.test.rs"]
mod tests;
