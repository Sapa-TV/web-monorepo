use http::StatusCode;
use thiserror::Error;

use super::ErrorStatus;
use super::RepositoryError;

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum PushServiceError {
    #[error("invalid subscription: {0}")]
    InvalidSubscription(String),
    #[error("{0}")]
    Repo(RepositoryError),
}

impl From<RepositoryError> for PushServiceError {
    fn from(e: RepositoryError) -> Self {
        PushServiceError::Repo(e)
    }
}

impl ErrorStatus for PushServiceError {
    fn status_code(&self) -> StatusCode {
        match self {
            PushServiceError::Repo(re) => re.status_code(),
            PushServiceError::InvalidSubscription(_) => StatusCode::BAD_REQUEST,
        }
    }
}
