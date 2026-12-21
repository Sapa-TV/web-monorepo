use http::StatusCode;
use thiserror::Error;

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum AdminAuthError {
    #[error("auth is not configured")]
    NotConfigured,
    #[error("csrf state mismatch")]
    CsrfMismatch,
    #[error("invalid redirect uri")]
    InvalidRedirectUri,
    #[error("token exchange failed")]
    Exchange,
    #[error("failed to persist credentials")]
    Persist,
}

impl From<AdminAuthError> for StatusCode {
    fn from(e: AdminAuthError) -> Self {
        match e {
            AdminAuthError::NotConfigured => StatusCode::BAD_REQUEST,
            AdminAuthError::CsrfMismatch => StatusCode::FORBIDDEN,
            AdminAuthError::InvalidRedirectUri
            | AdminAuthError::Exchange
            | AdminAuthError::Persist => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}
