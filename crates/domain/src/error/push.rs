use thiserror::Error;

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
