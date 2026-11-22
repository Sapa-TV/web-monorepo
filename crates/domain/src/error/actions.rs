use http::StatusCode;
use thiserror::Error;

use super::ErrorStatus;
use super::RepositoryError;

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ActionServiceError {
    #[error("action not found")]
    ActionNotFound,
    #[error("{0}")]
    Repo(RepositoryError),
}

impl From<RepositoryError> for ActionServiceError {
    fn from(e: RepositoryError) -> Self {
        ActionServiceError::Repo(e)
    }
}

impl ErrorStatus for ActionServiceError {
    fn status_code(&self) -> StatusCode {
        match self {
            ActionServiceError::Repo(re) => re.status_code(),
            ActionServiceError::ActionNotFound => StatusCode::NOT_FOUND,
        }
    }
}
