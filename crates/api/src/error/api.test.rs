use axum::body::to_bytes;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde_json::json;

use super::ApiError;
use crate::error::{ConfigError, RepositoryError, SessionServiceError};

#[tokio::test]
async fn conflict_body_uses_display_of_the_domain_error() {
    let response = ApiError::from(RepositoryError::Conflict("taken".into())).into_response();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        json!({"error": "conflict: taken"})
    );
}

#[tokio::test]
async fn config_repo_error_follows_repository_status() {
    let error = ConfigError::Repo(RepositoryError::Conflict("taken".into()));
    let response = ApiError::from(error).into_response();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        json!({"error": "config repository: conflict: taken"})
    );
}

#[tokio::test]
async fn invalid_ticket_stays_bad_request() {
    let response = ApiError::from(SessionServiceError::InvalidTicket).into_response();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}
