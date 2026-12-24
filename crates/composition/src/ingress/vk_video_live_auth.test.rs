use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use tokio::sync::Notify;
use tokio::task::yield_now;
use tracing::subscriber::set_default;
use tracing_subscriber::fmt::MakeWriter;

use crate::config::vk_video_live::VkVideoLiveConfig;
use crate::platform::PlatformCredentialService;
use storage_inmemory::inmemory_platform_credential::InMemoryPlatformCredentialRepository;

use super::*;

#[derive(Debug, Clone)]
struct FakeCall {
    url: String,
    auth: String,
    body: Option<String>,
}

#[derive(Debug)]
struct FakeTransport {
    responses: Mutex<Vec<Result<String, VkVideoLiveError>>>,
    calls: Arc<Mutex<Vec<FakeCall>>>,
    post_gate: Option<(Arc<Notify>, Arc<Notify>)>,
}

impl FakeTransport {
    fn new(responses: Vec<Result<String, VkVideoLiveError>>) -> Self {
        Self {
            responses: Mutex::new(responses),
            calls: Arc::new(Mutex::new(Vec::new())),
            post_gate: None,
        }
    }

    fn with_post_gate(
        responses: Vec<Result<String, VkVideoLiveError>>,
        entered: Arc<Notify>,
        release: Arc<Notify>,
    ) -> Self {
        Self {
            responses: Mutex::new(responses),
            calls: Arc::new(Mutex::new(Vec::new())),
            post_gate: Some((entered, release)),
        }
    }

    fn calls(&self) -> Vec<FakeCall> {
        self.calls.lock().unwrap().clone()
    }
}

impl Transport for FakeTransport {
    async fn post_form(
        &self,
        url: &str,
        basic_auth: &str,
        encoded_body: &str,
    ) -> Result<String, VkVideoLiveError> {
        self.calls.lock().unwrap().push(FakeCall {
            url: url.to_string(),
            auth: basic_auth.to_string(),
            body: Some(encoded_body.to_string()),
        });
        if let Some((entered, release)) = &self.post_gate {
            entered.notify_one();
            release.notified().await;
        }
        self.responses.lock().unwrap().remove(0)
    }

    async fn get(&self, url: &str, bearer: &str) -> Result<String, VkVideoLiveError> {
        self.calls.lock().unwrap().push(FakeCall {
            url: url.to_string(),
            auth: bearer.to_string(),
            body: None,
        });
        self.responses.lock().unwrap().remove(0)
    }

    async fn post_json(
        &self,
        url: &str,
        bearer: &str,
        body: &str,
    ) -> Result<String, VkVideoLiveError> {
        self.calls.lock().unwrap().push(FakeCall {
            url: url.to_string(),
            auth: bearer.to_string(),
            body: Some(body.to_string()),
        });
        self.responses.lock().unwrap().remove(0)
    }
}

fn config() -> Arc<VkVideoLiveConfig> {
    Arc::new(VkVideoLiveConfig::fixture())
}

fn credentials() -> Arc<PlatformCredentialService<InMemoryPlatformCredentialRepository>> {
    Arc::new(PlatformCredentialService::new(Arc::new(
        InMemoryPlatformCredentialRepository::new(),
    )))
}

const TOKEN_JSON: &str =
    r#"{"access_token":"at1","refresh_token":"rt1","expires_in":3600,"token_type":"Bearer"}"#;
const CURRENT_USER_JSON: &str =
    r#"{"data":{"user":{"id":555,"nick":"tester"},"channel":{"url":"test_channel"}}}"#;
const CHANNEL_JSON: &str = r#"{"data":{"channel":{"id":4242,"url":"test_channel","nick":"TestChannel","web_socket_channels":{"chat":"channel-chat:4242"}},"owner":{"id":555,"nick":"tester"},"stream":null}}"#;

#[tokio::test]
async fn complete_connect_exchanges_saves_and_resolves_channel() {
    let transport = FakeTransport::new(vec![
        Ok(TOKEN_JSON.to_string()),
        Ok(CURRENT_USER_JSON.to_string()),
        Ok(CHANNEL_JSON.to_string()),
    ]);
    let credentials = credentials();
    let service =
        VkVideoLiveAuthService::with_transport(config(), Arc::clone(&credentials), transport);

    let creds = service.complete_connect("the-code").await.unwrap();

    assert_eq!(creds.channel_id, 4242);
    assert_eq!(creds.channel_url, "test_channel");
    assert_eq!(creds.user_id, "555");
    assert_eq!(creds.user_nick, "tester");
    assert_eq!(creds.access_token, "at1");

    let stored = service.load().await.unwrap().expect("creds saved");
    assert_eq!(stored.refresh_token, "rt1");
}

#[tokio::test]
async fn access_token_returns_fresh_token_without_network() {
    let transport = FakeTransport::new(vec![]);
    let credentials = credentials();
    let service =
        VkVideoLiveAuthService::with_transport(config(), Arc::clone(&credentials), transport);

    let mut creds = VkVideoLiveCreds::from_token(
        serde_json::from_str::<TokenResponse>(TOKEN_JSON).unwrap(),
        1,
        "nick",
        4242,
        "test_channel",
    );
    creds.expires_at = Utc::now().timestamp() + 3600;
    service.save(&creds).await.unwrap();

    let auth = service.authorized().await.unwrap().expect("authorized");
    assert_eq!(auth.bearer, "Bearer at1");
    assert_eq!(auth.channel_url, "test_channel");
    assert!(service.transport.calls().is_empty());
}

#[tokio::test]
async fn access_token_refreshes_expired_and_rotates_silently() {
    let transport = FakeTransport::new(vec![Ok(
        r#"{"access_token":"at2","refresh_token":"rt2","expires_in":7200,"token_type":"Bearer"}"#
            .to_string(),
    )]);
    let credentials = credentials();
    let service =
        VkVideoLiveAuthService::with_transport(config(), Arc::clone(&credentials), transport);
    let mut creds = VkVideoLiveCreds::from_token(
        serde_json::from_str::<TokenResponse>(TOKEN_JSON).unwrap(),
        1,
        "nick",
        4242,
        "test_channel",
    );
    creds.expires_at = Utc::now().timestamp() - 10;
    service.save(&creds).await.unwrap();
    let mut lifecycle = credentials.subscribe_lifecycle();
    let before = *lifecycle.borrow_and_update();

    let auth = service.authorized().await.unwrap().expect("authorized");
    assert_eq!(auth.bearer, "Bearer at2");

    let stored = service.load().await.unwrap().unwrap();
    assert_eq!(stored.refresh_token, "rt2");
    assert!(stored.expires_at > Utc::now().timestamp());
    assert_eq!(*lifecycle.borrow(), before);

    let calls = service.transport.calls();
    assert_eq!(calls.len(), 1);
    assert!(
        calls[0].url.ends_with("/oauth/server/token"),
        "{:?}",
        calls[0].url
    );
    assert!(calls[0].auth.starts_with("Basic "));
    assert!(
        calls[0]
            .body
            .as_deref()
            .is_some_and(|body| body.contains("grant_type=refresh_token"))
    );
}

#[tokio::test]
async fn concurrent_expired_authorized_refreshes_once() {
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let transport = FakeTransport::with_post_gate(
        vec![Ok(
            r#"{"access_token":"at2","refresh_token":"rt2","expires_in":7200,"token_type":"Bearer"}"#
                .to_string(),
        )],
        Arc::clone(&entered),
        Arc::clone(&release),
    );
    let credentials = credentials();
    let service = Arc::new(VkVideoLiveAuthService::with_transport(
        config(),
        Arc::clone(&credentials),
        transport,
    ));
    let mut creds = VkVideoLiveCreds::from_token(
        serde_json::from_str::<TokenResponse>(TOKEN_JSON).unwrap(),
        1,
        "nick",
        4242,
        "test_channel",
    );
    creds.expires_at = Utc::now().timestamp() - 10;
    service.save(&creds).await.unwrap();

    let first = {
        let service = Arc::clone(&service);
        tokio::spawn(async move { service.authorized().await })
    };
    entered.notified().await;
    let second = {
        let service = Arc::clone(&service);
        tokio::spawn(async move { service.authorized().await })
    };
    yield_now().await;
    assert_eq!(service.transport.calls().len(), 1);
    release.notify_waiters();

    let first = first.await.unwrap().unwrap().expect("authorized");
    let second = second.await.unwrap().unwrap().expect("authorized");
    assert_eq!(first.bearer, "Bearer at2");
    assert_eq!(second.bearer, "Bearer at2");
    assert_eq!(first.channel_url, "test_channel");
    assert_eq!(second.channel_url, "test_channel");
    assert_eq!(service.transport.calls().len(), 1);
    let stored = service.load().await.unwrap().unwrap();
    assert_eq!(stored.refresh_token, "rt2");
}

#[tokio::test]
async fn authorized_without_creds_is_none() {
    let transport = FakeTransport::new(vec![]);
    let service = VkVideoLiveAuthService::with_transport(config(), credentials(), transport);
    assert!(service.authorized().await.unwrap().is_none());
}

#[tokio::test]
async fn clear_removes_credentials() {
    let transport = FakeTransport::new(vec![]);
    let credentials = credentials();
    let service =
        VkVideoLiveAuthService::with_transport(config(), Arc::clone(&credentials), transport);

    let creds = VkVideoLiveCreds::from_token(
        serde_json::from_str::<TokenResponse>(TOKEN_JSON).unwrap(),
        1,
        "nick",
        1,
        "u",
    );
    service.save(&creds).await.unwrap();
    assert!(service.load().await.unwrap().is_some());

    service.clear().await.unwrap();
    assert!(service.load().await.unwrap().is_none());
}

#[tokio::test]
async fn platform_auth_trait_reports_status_connect_and_revoke() {
    let transport = FakeTransport::new(vec![
        Ok(TOKEN_JSON.to_string()),
        Ok(CURRENT_USER_JSON.to_string()),
        Ok(CHANNEL_JSON.to_string()),
    ]);
    let credentials = credentials();
    let service = VkVideoLiveAuthService::with_transport(config(), credentials, transport);

    exercise_platform_auth(&service).await;
}

async fn exercise_platform_auth<A: PlatformAuth>(auth: &A) {
    assert_eq!(auth.platform(), PlatformId::VK_VIDEO_LIVE);
    assert!(!auth.is_configured().await.unwrap());

    let identity = auth.connect("the-code").await.unwrap();
    assert_eq!(identity.user_id, "555");
    assert_eq!(identity.user_name, "tester");
    assert!(auth.is_configured().await.unwrap());

    auth.revoke().await.unwrap();
    assert!(!auth.is_configured().await.unwrap());
}

#[derive(Clone, Default)]
struct LogBuffer(Arc<Mutex<Vec<u8>>>);

impl Write for LogBuffer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for LogBuffer {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

#[tokio::test]
async fn response_logs_never_leak_token_values() {
    let bodies = [
        r#"{"access_token":"secret-access","refresh_token":"secret-refresh","expires_in":3600}"#,
        r#"{ "access_token": "secret-spaced" }"#,
        r#"{"data":{"token":"secret-ws-token"}}"#,
        r#"{"error":"invalid_grant","error_description":"Invalid grant_type parameters","access_token":"secret-in-error"}"#,
        "not a json body with secret-raw-token",
    ];
    let buffer = LogBuffer::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(buffer.clone())
        .with_max_level(tracing::Level::DEBUG)
        .finish();

    let errors = async {
        let _guard = set_default(subscriber);
        let mut errors = Vec::new();
        for body in bodies {
            let resp = reqwest::Response::from(
                http::Response::builder()
                    .status(http::StatusCode::BAD_REQUEST)
                    .body(body)
                    .unwrap(),
            );
            if let Err(e) = VkVideoLiveTransport::body("GET", "https://example.test", resp).await {
                errors.push(e.to_string());
            }
        }
        errors
    }
    .await;

    let logs = String::from_utf8(buffer.0.lock().unwrap().clone()).unwrap();
    for secret in [
        "secret-access",
        "secret-refresh",
        "secret-spaced",
        "secret-ws-token",
        "secret-in-error",
        "secret-raw-token",
    ] {
        assert!(!logs.contains(secret), "secret leaked into logs: {secret}");
        assert!(
            errors.iter().all(|e| !e.contains(secret)),
            "secret leaked into error: {secret}"
        );
    }
    assert!(logs.contains("vk video live api error"));
    assert!(
        errors
            .iter()
            .any(|e| e.contains("invalid_grant: Invalid grant_type parameters"))
    );
}

#[test]
fn oauth_server_error_is_retryable() {
    assert!(matches!(
        map_auth_refresh(VkVideoLiveError::Status(
            503,
            VkVideoLiveError::detail(r#"{"error":"down"}"#)
        )),
        PlatformError::AuthTransient(_)
    ));
}

#[test]
fn oauth_invalid_grant_is_terminal() {
    assert!(matches!(
        map_auth_refresh(VkVideoLiveError::Status(
            400,
            VkVideoLiveError::detail(r#"{"error":"invalid_grant"}"#)
        )),
        PlatformError::Auth(_)
    ));
}
