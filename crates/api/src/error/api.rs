use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use utoipa::ToSchema;

use domain::error::ErrorStatus;

#[derive(Debug, Serialize, ToSchema)]
#[non_exhaustive]
pub struct ErrorResponse {
    pub error: String,
}

impl ErrorResponse {
    pub fn new(error: impl Into<String>) -> Self {
        Self {
            error: error.into(),
        }
    }
}

#[non_exhaustive]
pub struct ApiError {
    status: StatusCode,
    body: ErrorResponse,
}

impl ApiError {
    pub fn new(status: StatusCode, error: impl Into<String>) -> Self {
        Self {
            status,
            body: ErrorResponse::new(error),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(self.body)).into_response()
    }
}

impl<E> From<E> for ApiError
where
    E: ErrorStatus,
{
    fn from(e: E) -> Self {
        Self::new(e.status_code(), e.to_string())
    }
}

#[cfg(test)]
#[path = "api.test.rs"]
mod tests;
