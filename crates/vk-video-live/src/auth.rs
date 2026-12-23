use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;

use crate::error::{Error, Result};
use crate::transport::Transport;
use crate::url::{append_query, encode_pairs};

pub const AUTHORIZE_URL: &str = "https://auth.live.vkvideo.ru/app/oauth2/authorize";
pub const TOKEN_URL: &str = "https://api.live.vkvideo.ru/oauth/server/token";
pub const REVOKE_URL: &str = "https://api.live.vkvideo.ru/oauth/server/revoke";

pub const INGRESS_SCOPES: &[&str] = &[
    "chat:message:send",
    "chat:settings",
    "channel:credentials",
    "channel:roles",
    "channel:points",
    "channel:points:rewards",
    "channel:points:rewards:demands",
    "channel:stream:settings",
];

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum TokenHint {
    Access,
    Refresh,
}

impl TokenHint {
    fn as_str(&self) -> &'static str {
        match self {
            TokenHint::Access => "access_token",
            TokenHint::Refresh => "refresh_token",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct TokenResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: u64,
    #[serde(skip)]
    _sealed: (),
}

#[derive(Debug, Clone)]
pub struct OAuthClient {
    client_id: String,
    client_secret: String,
}

impl OAuthClient {
    pub fn new(client_id: impl Into<String>, client_secret: impl Into<String>) -> Self {
        Self {
            client_id: client_id.into(),
            client_secret: client_secret.into(),
        }
    }

    pub fn authorize_url(&self, redirect_uri: &str, scopes: &[&str], state: &str) -> String {
        let scope = scopes.join(",");
        let mut params: Vec<(&str, &str)> = vec![
            ("client_id", self.client_id.as_str()),
            ("redirect_uri", redirect_uri),
            ("response_type", "code"),
        ];
        if !scopes.is_empty() {
            params.push(("scope", &scope));
        }
        if !state.is_empty() {
            params.push(("state", state));
        }
        append_query(AUTHORIZE_URL, &params)
    }

    pub async fn exchange_code<T: Transport>(
        &self,
        transport: &T,
        code: &str,
        redirect_uri: &str,
    ) -> Result<TokenResponse> {
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
        ];
        self.token(transport, &form).await
    }

    pub async fn refresh<T: Transport>(
        &self,
        transport: &T,
        refresh_token: &str,
        redirect_uri: &str,
    ) -> Result<TokenResponse> {
        let form = [
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("redirect_uri", redirect_uri),
        ];
        self.token(transport, &form).await
    }

    pub async fn revoke<T: Transport>(
        &self,
        transport: &T,
        token: &str,
        hint: TokenHint,
    ) -> Result<()> {
        let form = [("token", token), ("token_type_hint", hint.as_str())];
        transport
            .post_form(REVOKE_URL, &self.basic_auth(), &encode_pairs(&form))
            .await?;
        Ok(())
    }

    async fn token<T: Transport>(
        &self,
        transport: &T,
        form: &[(&str, &str)],
    ) -> Result<TokenResponse> {
        let body = transport
            .post_form(TOKEN_URL, &self.basic_auth(), &encode_pairs(form))
            .await?;
        serde_json::from_str(&body).map_err(|e| Error::Protocol(format!("token response: {e}")))
    }

    fn basic_auth(&self) -> String {
        let credentials = format!("{}:{}", self.client_id, self.client_secret);
        format!("Basic {}", STANDARD.encode(credentials.as_bytes()))
    }
}

#[cfg(test)]
#[path = "auth.test.rs"]
mod tests;
