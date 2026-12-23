pub mod actions;
pub mod admin;
pub mod executor;
pub mod ingress;
pub mod orders;
pub mod platform_action;
pub mod push;
pub mod queue;
pub mod rules;
pub mod session;
pub mod sheets;
pub mod user;

use std::fmt::Display;

pub use actions::ActionServiceError;
pub use admin::AdminServiceError;
pub use executor::ExecutorError;
pub use ingress::PlatformError;
pub use orders::OrdersServiceError;
pub use platform_action::ActionError;
pub use push::PushServiceError;
pub use queue::QueueServiceError;
pub use rules::RuleServiceError;
pub use session::SessionServiceError;
pub use sheets::SheetsError;
pub use user::UserServiceError;

pub use model::config::ConfigError;
pub use model::error::RepositoryError;

pub trait ErrorStatus: Display {
    fn status_code(&self) -> http::StatusCode;
}

impl ErrorStatus for RepositoryError {
    fn status_code(&self) -> http::StatusCode {
        match self {
            RepositoryError::Conflict(_) => http::StatusCode::CONFLICT,
            RepositoryError::Database(_) => http::StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl ErrorStatus for ConfigError {
    fn status_code(&self) -> http::StatusCode {
        match self {
            ConfigError::MissingField { .. }
            | ConfigError::InvalidCsrfTtl
            | ConfigError::InvalidWidgetAccessKey
            | ConfigError::InvalidValue { .. } => http::StatusCode::BAD_REQUEST,
            ConfigError::Repo(re) => re.status_code(),
        }
    }
}

#[cfg(test)]
mod tests {
    use http::StatusCode;

    use super::*;

    #[test]
    fn every_service_error_delegates_repository_status() {
        let conflict = || RepositoryError::Conflict("taken".into());
        let database = || RepositoryError::Database("down".into());

        assert_eq!(conflict().status_code(), StatusCode::CONFLICT);
        assert_eq!(database().status_code(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            ConfigError::Repo(conflict()).status_code(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            ActionServiceError::from(conflict()).status_code(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            AdminServiceError::from(database()).status_code(),
            StatusCode::INTERNAL_SERVER_ERROR
        );
        assert_eq!(
            OrdersServiceError::from(conflict()).status_code(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            PushServiceError::from(conflict()).status_code(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            QueueServiceError::from(conflict()).status_code(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            RuleServiceError::from(conflict()).status_code(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            SessionServiceError::from(conflict()).status_code(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            SheetsError::from(conflict()).status_code(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            UserServiceError::from(conflict()).status_code(),
            StatusCode::CONFLICT
        );
    }

    #[test]
    fn nested_service_and_repository_errors_delegate_status() {
        let error = SheetsError::Service(OrdersServiceError::Repo(RepositoryError::Conflict(
            "taken".into(),
        )));
        assert_eq!(error.status_code(), StatusCode::CONFLICT);

        let error = SessionServiceError::from(UserServiceError::UserNotFound);
        assert_eq!(error.status_code(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[test]
    fn config_validation_errors_are_bad_requests() {
        for error in [
            ConfigError::MissingField { field: "client_id" },
            ConfigError::InvalidCsrfTtl,
            ConfigError::InvalidWidgetAccessKey,
            ConfigError::InvalidValue {
                field: "session.ttl_secs",
            },
        ] {
            assert_eq!(error.status_code(), StatusCode::BAD_REQUEST);
        }
    }
}
