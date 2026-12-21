use chrono::Utc;
use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use vk_video_live::api;
use vk_video_live::auth::{OAuthClient, TokenResponse};
use vk_video_live::error::Error as VkVideoLiveError;
use vk_video_live::transport::Transport;

use crate::config::VkVideoLiveConfig;
use crate::ingress::platform::{ConnectedIdentity, PlatformAuth};
use crate::platform::PlatformCredentialService;
use domain::error::ingress::PlatformError;
use domain::session::exchange::ExchangedToken;
use model::platform::{PlatformCredentialRepository, PlatformId};

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct VkVideoLiveAuthorized {
    pub bearer: String,
    pub channel_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub struct VkVideoLiveCreds {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: i64,
    pub user_id: String,
    pub user_nick: String,
    pub channel_id: u64,
    pub channel_url: String,
    #[serde(skip)]
    _sealed: (),
}

impl VkVideoLiveCreds {
    fn from_token(
        token: TokenResponse,
        owner_id: u64,
        owner_nick: &str,
        channel_id: u64,
        channel_url: &str,
    ) -> Self {
        Self {
            access_token: token.access_token,
            refresh_token: token.refresh_token,
            expires_at: Utc::now().timestamp() + token.expires_in as i64,
            user_id: owner_id.to_string(),
            user_nick: owner_nick.to_string(),
            channel_id,
            channel_url: channel_url.to_string(),
            _sealed: (),
        }
    }
}

struct ChannelIdentity {
    owner_id: u64,
    owner_nick: String,
    channel_id: u64,
    channel_url: String,
}

pub struct VkVideoLiveTransport {
    http: reqwest::Client,
}
impl VkVideoLiveTransport {
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(15))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
        }
    }
}

impl Default for VkVideoLiveTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl VkVideoLiveTransport {
    async fn body(
        method: &str,
        url: &str,
        resp: reqwest::Response,
    ) -> Result<String, VkVideoLiveError> {
        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| VkVideoLiveError::Http(format!("body read: {e}")))?;
        let redacted = redact_tokens(&text);
        if status.is_success() {
            tracing::debug!(%method, %url, %status, body = %redacted, "vk video live api response");
            Ok(text)
        } else {
            tracing::warn!(%method, %url, %status, body = %redacted, "vk video live api error");
            Err(VkVideoLiveError::Status(
                status.as_u16(),
                format!("{method} {url}: {redacted}"),
            ))
        }
    }
}

fn redact_tokens(body: &str) -> String {
    let mut out = body.to_string();
    for field in ["\"access_token\":\"", "\"refresh_token\":\""] {
        let mut search_from = 0;
        while let Some(rel) = out[search_from..].find(field) {
            let value_start = search_from + rel + field.len();
            let Some(end) = out[value_start..].find('"').map(|i| value_start + i) else {
                break;
            };
            out.replace_range(value_start..end, "***");
            search_from = value_start + 3;
        }
    }
    out
}

impl Transport for VkVideoLiveTransport {
    async fn post_form(
        &self,
        url: &str,
        basic_auth: &str,
        encoded_body: &str,
    ) -> Result<String, VkVideoLiveError> {
        tracing::info!(url, "vk video live api post form");
        let resp = self
            .http
            .post(url)
            .header(AUTHORIZATION, basic_auth)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(encoded_body.to_string())
            .send()
            .await
            .map_err(|e| VkVideoLiveError::Http(format!("post form: {e}")))?;
        Self::body("POST", url, resp).await
    }

    async fn get(&self, url: &str, bearer: &str) -> Result<String, VkVideoLiveError> {
        tracing::info!(url, "vk video live api get");
        let resp = self
            .http
            .get(url)
            .header(AUTHORIZATION, bearer)
            .send()
            .await
            .map_err(|e| VkVideoLiveError::Http(format!("get: {e}")))?;
        Self::body("GET", url, resp).await
    }

    async fn post_json(
        &self,
        url: &str,
        bearer: &str,
        body: &str,
    ) -> Result<String, VkVideoLiveError> {
        tracing::info!(url, "vk video live api post json");
        let resp = self
            .http
            .post(url)
            .header(AUTHORIZATION, bearer)
            .header(CONTENT_TYPE, "application/json")
            .body(body.to_string())
            .send()
            .await
            .map_err(|e| VkVideoLiveError::Http(format!("post json: {e}")))?;
        Self::body("POST", url, resp).await
    }
}

pub struct VkVideoLiveAuthService<R, T = VkVideoLiveTransport>
where
    R: PlatformCredentialRepository,
    T: Transport,
{
    config: Arc<VkVideoLiveConfig>,
    credentials: Arc<PlatformCredentialService<R>>,
    oauth: OAuthClient,
    transport: T,
}

impl<R> VkVideoLiveAuthService<R, VkVideoLiveTransport>
where
    R: PlatformCredentialRepository,
{
    pub fn new(
        config: Arc<VkVideoLiveConfig>,
        credentials: Arc<PlatformCredentialService<R>>,
    ) -> Self {
        Self {
            oauth: OAuthClient::new(config.client_id.clone(), config.client_secret.clone()),
            config,
            credentials,
            transport: VkVideoLiveTransport::new(),
        }
    }
}

impl<R, T> VkVideoLiveAuthService<R, T>
where
    R: PlatformCredentialRepository,
    T: Transport,
{
    pub fn with_transport(
        config: Arc<VkVideoLiveConfig>,
        credentials: Arc<PlatformCredentialService<R>>,
        transport: T,
    ) -> Self {
        Self {
            oauth: OAuthClient::new(config.client_id.clone(), config.client_secret.clone()),
            config,
            credentials,
            transport,
        }
    }

    pub fn oauth(&self) -> &OAuthClient {
        &self.oauth
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    pub fn credentials_redirect_uri(&self) -> &str {
        &self.config.credentials_redirect_uri
    }

    pub async fn load(&self) -> Result<Option<VkVideoLiveCreds>, PlatformError> {
        let _guard = self.credentials.lock(PlatformId::VK_VIDEO_LIVE).await;
        self.load_unlocked().await
    }

    async fn load_unlocked(&self) -> Result<Option<VkVideoLiveCreds>, PlatformError> {
        let stored = self
            .credentials
            .load_credential_unlocked(PlatformId::VK_VIDEO_LIVE)
            .await
            .map_err(|e| PlatformError::AuthTransient(e.to_string()))?;
        match stored.filter(|s| !s.is_empty()) {
            Some(raw) => serde_json::from_str(&raw)
                .map(Some)
                .map_err(|e| PlatformError::Auth(format!("vk video live creds parse: {e}"))),
            None => Ok(None),
        }
    }

    pub async fn save(&self, creds: &VkVideoLiveCreds) -> Result<(), PlatformError> {
        let _guard = self.credentials.lock(PlatformId::VK_VIDEO_LIVE).await;
        let raw = serde_json::to_string(creds)
            .map_err(|e| PlatformError::Auth(format!("vk video live creds serialize: {e}")))?;
        self.credentials
            .save_credential_unlocked(PlatformId::VK_VIDEO_LIVE, &raw)
            .await
            .map_err(|e| PlatformError::Auth(e.to_string()))
    }

    async fn save_rotated_unlocked(&self, creds: &VkVideoLiveCreds) -> Result<(), PlatformError> {
        let raw = serde_json::to_string(creds)
            .map_err(|e| PlatformError::Auth(format!("vk video live creds serialize: {e}")))?;
        self.credentials
            .save_rotated_unlocked(PlatformId::VK_VIDEO_LIVE, &raw)
            .await
            .map_err(|e| PlatformError::AuthTransient(e.to_string()))
    }

    pub async fn clear(&self) -> Result<(), PlatformError> {
        let _guard = self.credentials.lock(PlatformId::VK_VIDEO_LIVE).await;
        self.credentials
            .clear_credential_unlocked(PlatformId::VK_VIDEO_LIVE)
            .await
            .map_err(|e| PlatformError::Auth(e.to_string()))
    }

    pub async fn complete_connect(&self, code: &str) -> Result<VkVideoLiveCreds, PlatformError> {
        tracing::info!("vk video live connect: exchanging code");
        let token = self
            .oauth
            .exchange_code(&self.transport, code, &self.config.credentials_redirect_uri)
            .await
            .map_err(map_vk_video_live)?;
        tracing::info!("vk video live connect: token exchanged, resolving channel");
        let creds = self.resolve_creds(token).await?;
        tracing::info!(
            channel_id = creds.channel_id,
            "vk video live connect: channel resolved"
        );
        self.save(&creds).await?;
        Ok(creds)
    }

    pub async fn login_identity(&self, code: &str) -> Result<ExchangedToken, PlatformError> {
        let token = self
            .oauth
            .exchange_code(&self.transport, code, &self.config.redirect_uri)
            .await
            .map_err(map_vk_video_live)?;
        let identity = self.resolve_channel(&token.access_token).await?;
        Ok(ExchangedToken::new(
            PlatformId::VK_VIDEO_LIVE,
            identity.owner_id.to_string(),
            Some(identity.owner_nick),
        ))
    }

    async fn resolve_creds(&self, token: TokenResponse) -> Result<VkVideoLiveCreds, PlatformError> {
        let identity = self.resolve_channel(&token.access_token).await?;
        Ok(VkVideoLiveCreds::from_token(
            token,
            identity.owner_id,
            &identity.owner_nick,
            identity.channel_id,
            &identity.channel_url,
        ))
    }

    async fn resolve_channel(&self, access_token: &str) -> Result<ChannelIdentity, PlatformError> {
        let bearer = format!("Bearer {access_token}");
        let user = api::current_user(&self.transport, &bearer)
            .await
            .map_err(map_vk_video_live)?;
        let channel_url = user.data.channel.map(|c| c.url).ok_or_else(|| {
            PlatformError::Auth("vk video live account has no channel".to_string())
        })?;
        let channel = api::channel(&self.transport, &bearer, &channel_url)
            .await
            .map_err(map_vk_video_live)?;
        let (owner_id, owner_nick) = match channel.data.owner.as_ref() {
            Some(owner) => (owner.id, owner.nick.clone()),
            None => (channel.data.channel.id, channel.data.channel.nick.clone()),
        };
        Ok(ChannelIdentity {
            owner_id,
            owner_nick,
            channel_id: channel.data.channel.id,
            channel_url: channel.data.channel.url,
        })
    }

    pub async fn authorized(&self) -> Result<Option<VkVideoLiveAuthorized>, PlatformError> {
        let _guard = self.credentials.lock(PlatformId::VK_VIDEO_LIVE).await;
        let Some(mut creds) = self.load_unlocked().await? else {
            return Ok(None);
        };
        if creds.expires_at - 60 <= Utc::now().timestamp() {
            let token = self
                .oauth
                .refresh(
                    &self.transport,
                    &creds.refresh_token,
                    &self.config.credentials_redirect_uri,
                )
                .await
                .map_err(map_auth_refresh)?;
            creds.access_token = token.access_token;
            if !token.refresh_token.is_empty() {
                creds.refresh_token = token.refresh_token;
            }
            creds.expires_at = Utc::now().timestamp() + token.expires_in as i64;
            self.save_rotated_unlocked(&creds).await?;
        }
        Ok(Some(VkVideoLiveAuthorized {
            bearer: format!("Bearer {}", creds.access_token),
            channel_url: creds.channel_url,
        }))
    }
}

impl<R, T> PlatformAuth for VkVideoLiveAuthService<R, T>
where
    R: PlatformCredentialRepository,
    T: Transport,
{
    fn platform(&self) -> PlatformId {
        PlatformId::VK_VIDEO_LIVE
    }

    async fn is_configured(&self) -> Result<bool, PlatformError> {
        Ok(self.load().await?.is_some())
    }

    async fn connect(&self, code: &str) -> Result<ConnectedIdentity, PlatformError> {
        let creds = self.complete_connect(code).await?;
        Ok(ConnectedIdentity {
            user_id: creds.user_id,
            user_name: creds.user_nick,
        })
    }

    async fn revoke(&self) -> Result<(), PlatformError> {
        self.clear().await
    }
}

fn map_vk_video_live(e: VkVideoLiveError) -> PlatformError {
    match e {
        VkVideoLiveError::Http(m) => PlatformError::Auth(format!("vk video live oauth: {m}")),
        other => PlatformError::Auth(format!("vk video live: {other}")),
    }
}

fn map_auth_refresh(e: VkVideoLiveError) -> PlatformError {
    match e {
        VkVideoLiveError::Http(m) => {
            PlatformError::AuthTransient(format!("vk video live oauth transport: {m}"))
        }
        VkVideoLiveError::Status(code, m) if code == 429 || code >= 500 => {
            PlatformError::AuthTransient(format!("vk video live oauth status {code}: {m}"))
        }
        VkVideoLiveError::Status(code, m) => {
            PlatformError::Auth(format!("vk video live oauth status {code}: {m}"))
        }
        other => PlatformError::Auth(format!("vk video live oauth: {other}")),
    }
}

#[cfg(test)]
#[path = "vk_video_live_auth.test.rs"]
mod tests;
