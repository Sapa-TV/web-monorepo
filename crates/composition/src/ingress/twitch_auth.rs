use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use tokio::sync::Mutex;
use twitch_api::helix::HelixClient;
use twitch_api::helix::points::CustomReward;
use twitch_api::helix::users::User;
use twitch_api::types::{self, Collection, RewardId};
use twitch_oauth2::tokens::errors::{RefreshTokenError, RetrieveTokenError, ValidationError};
use twitch_oauth2::{ClientId, ClientSecret, RefreshToken, Scope, TwitchToken, UserToken};

use crate::config::TwitchConfig;
use crate::platform::PlatformCredentialService;
use domain::error::ingress::PlatformError;
use model::platform::{PlatformCredentialRepository, PlatformId};

const TWITCH_TOKEN_REFRESH_MARGIN: Duration = Duration::from_secs(60);

pub(crate) const INGRESS_SCOPES: &[Scope] = &[
    Scope::ChatRead,
    Scope::UserBot,
    Scope::ChannelBot,
    Scope::UserReadChat,
    Scope::ChannelReadRedemptions,
    Scope::UserWriteChat,
];

struct CachedUserToken {
    token: UserToken,
    revision: u64,
}

#[non_exhaustive]
pub struct TwitchAuthService<R>
where
    R: PlatformCredentialRepository,
{
    config: Arc<TwitchConfig>,
    http: reqwest::Client,
    credentials: Arc<PlatformCredentialService<R>>,
    tokens: Mutex<Option<CachedUserToken>>,
}

impl<R> TwitchAuthService<R>
where
    R: PlatformCredentialRepository,
{
    pub fn new(config: Arc<TwitchConfig>, credentials: Arc<PlatformCredentialService<R>>) -> Self {
        Self {
            config,
            http: reqwest::Client::new(),
            credentials,
            tokens: Mutex::new(None),
        }
    }

    pub fn helix(&self) -> HelixClient<'static, reqwest::Client> {
        HelixClient::with_client(self.http.clone())
    }

    pub async fn user_token(&self) -> Result<UserToken, PlatformError> {
        let mut cached = self.tokens.lock().await;
        let _guard = self.credentials.lock(PlatformId::TWITCH).await;
        let revision = self.credentials.revision();
        if let Some(entry) = cached.as_ref()
            && entry.revision == revision
            && entry.token.expires_in() > TWITCH_TOKEN_REFRESH_MARGIN
        {
            return Ok(entry.token.clone());
        }
        let refresh_token = self.load_refresh_token_unlocked().await?;
        let token = UserToken::from_refresh_token(
            &self.http,
            RefreshToken::new(refresh_token),
            ClientId::new(self.config.client_id.clone()),
            Some(ClientSecret::new(self.config.client_secret.clone())),
        )
        .await
        .map_err(map_twitch_auth)?;
        self.persist_rotated_unlocked(&token).await?;
        *cached = Some(CachedUserToken {
            token: token.clone(),
            revision,
        });
        Ok(token)
    }

    pub async fn custom_rewards(&self) -> Result<Vec<CustomReward>, PlatformError> {
        let token = self.user_token().await?;
        let ids = Collection::from(&[][..] as &[RewardId]);
        self.helix()
            .get_custom_rewards(self.config.broadcaster_id.clone(), false, &ids, &token)
            .await
            .map_err(|e| PlatformError::TwitchApi(e.to_string()))
    }

    pub async fn find_user_by_login(&self, login: &str) -> Result<Option<User>, PlatformError> {
        let token = self.user_token().await?;
        let helix = self.helix();
        let logins = vec![types::UserName::from(login)].into();
        let mut stream = helix.get_users_from_logins(&logins, &token);
        stream
            .next()
            .await
            .transpose()
            .map_err(|e| PlatformError::TwitchApi(e.to_string()))
    }

    #[cfg(test)]
    async fn current_refresh_token(&self) -> Result<String, PlatformError> {
        let _guard = self.credentials.lock(PlatformId::TWITCH).await;
        self.load_refresh_token_unlocked().await
    }

    async fn load_refresh_token_unlocked(&self) -> Result<String, PlatformError> {
        self.credentials
            .load_credential_unlocked(PlatformId::TWITCH)
            .await
            .map_err(|e| PlatformError::Auth(e.to_string()))?
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                PlatformError::Auth("twitch refresh token is not configured".to_string())
            })
    }

    async fn persist_rotated_unlocked(&self, token: &UserToken) -> Result<(), PlatformError> {
        let Some(refresh_token) = token.refresh_token.as_ref() else {
            return Ok(());
        };
        self.credentials
            .save_rotated_unlocked(PlatformId::TWITCH, refresh_token.secret())
            .await
            .map_err(|e| PlatformError::Auth(e.to_string()))
    }
}

fn map_twitch_auth(e: RetrieveTokenError<reqwest::Error>) -> PlatformError {
    let retryable = match &e {
        RetrieveTokenError::ValidationError { error, .. } => {
            matches!(error, ValidationError::Request(_))
        }
        RetrieveTokenError::RefreshTokenError { error, .. } => {
            matches!(error, RefreshTokenError::RequestError(_))
        }
        _ => false,
    };
    let message = e.to_string();
    if retryable {
        PlatformError::AuthTransient(message)
    } else {
        PlatformError::Auth(message)
    }
}

#[cfg(test)]
#[path = "twitch_auth.test.rs"]
mod tests;
