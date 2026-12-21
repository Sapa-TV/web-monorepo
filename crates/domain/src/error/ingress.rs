use http::StatusCode;
use thiserror::Error;

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum PlatformError {
    #[error("websocket error: {0}")]
    WebSocket(String),
    #[error("failed to parse eventsub frame: {0}")]
    Parse(String),
    #[error("authentication failed: {0}")]
    Auth(String),
    #[error("authentication temporarily unavailable: {0}")]
    AuthTransient(String),
    #[error("eventsub subscription failed: {0}")]
    Subscription(String),
    #[error("connection dropped")]
    Disconnected,
    #[error("event sink closed")]
    SinkClosed,
    #[error("publish failed: {0}")]
    Publish(String),
    #[error("twitch api request failed: {0}")]
    TwitchApi(String),
    #[error("vk video live api request failed: {0}")]
    VkVideoLiveApi(String),
    #[error("cancelled by shutdown")]
    Cancelled,
}

impl PlatformError {
    pub fn status_code(&self) -> StatusCode {
        match self {
            PlatformError::Auth(_) => StatusCode::UNAUTHORIZED,
            PlatformError::AuthTransient(_)
            | PlatformError::WebSocket(_)
            | PlatformError::Parse(_)
            | PlatformError::Subscription(_)
            | PlatformError::Disconnected
            | PlatformError::SinkClosed
            | PlatformError::Publish(_)
            | PlatformError::TwitchApi(_)
            | PlatformError::VkVideoLiveApi(_)
            | PlatformError::Cancelled => StatusCode::BAD_GATEWAY,
        }
    }

    pub fn is_retryable(&self) -> bool {
        match self {
            PlatformError::Auth(_) | PlatformError::Cancelled => false,
            PlatformError::AuthTransient(_)
            | PlatformError::WebSocket(_)
            | PlatformError::Parse(_)
            | PlatformError::Subscription(_)
            | PlatformError::Disconnected
            | PlatformError::SinkClosed
            | PlatformError::Publish(_)
            | PlatformError::TwitchApi(_)
            | PlatformError::VkVideoLiveApi(_) => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PlatformError;

    #[test]
    fn terminal_auth_is_not_retryable() {
        assert!(!PlatformError::Auth("expired".into()).is_retryable());
    }

    #[test]
    fn transient_auth_is_retryable() {
        assert!(PlatformError::AuthTransient("timeout".into()).is_retryable());
    }
}
