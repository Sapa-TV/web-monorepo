use http::StatusCode;
use thiserror::Error;

use super::ErrorStatus;
use super::RepositoryError;

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum UserServiceError {
    #[error("user not found")]
    UserNotFound,
    #[error("platform link not found")]
    PlatformLinkNotFound,
    #[error("unknown platform: {0}")]
    UnknownPlatform(String),
    #[error("{0}")]
    Repo(RepositoryError),
}

impl From<RepositoryError> for UserServiceError {
    fn from(e: RepositoryError) -> Self {
        UserServiceError::Repo(e)
    }
}

impl ErrorStatus for UserServiceError {
    fn status_code(&self) -> StatusCode {
        match self {
            UserServiceError::Repo(re) => re.status_code(),
            UserServiceError::UserNotFound | UserServiceError::PlatformLinkNotFound => {
                StatusCode::NOT_FOUND
            }
            UserServiceError::UnknownPlatform(_) => StatusCode::BAD_REQUEST,
        }
    }
}
