use std::sync::Arc;

use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use composition::config::twitch::TwitchConfig;
use composition::config::vk_video_live::VkVideoLiveConfig;
use composition::ingress::PlatformService;
use composition::ingress::platform::EventSink;
use composition::ingress::twitch::TwitchPlatformService;
use composition::ingress::twitch_auth::TwitchAuthService;
use composition::ingress::vk_video_live::VkVideoLivePlatformService;
use composition::ingress::vk_video_live_auth::VkVideoLiveAuthService;
use composition::platform::{PlatformCredentialService, PlatformId};
use composition::state::AppConfigStore;
use composition::stream::StreamStatus;
use domain::error::ingress::PlatformError;
use storage_sqlite::platform_credential::SqlitePlatformCredentialRepository;

type TwitchAuth = Arc<TwitchAuthService<SqlitePlatformCredentialRepository>>;
type VkVideoLiveAuth = Arc<VkVideoLiveAuthService<SqlitePlatformCredentialRepository>>;

pub fn log_platform_config(config: &AppConfigStore) {
    match config.twitch() {
        Some(twitch) => {
            tracing::info!(
                "twitch config ready: client_id={}, broadcaster_id={}, redirect_uri={}, credentials_redirect_uri={}",
                twitch.client_id,
                twitch.broadcaster_id,
                twitch.redirect_uri,
                twitch.credentials_redirect_uri
            );
        }
        None => {
            tracing::info!("twitch config NOT configured: twitch login and ingress will not work");
        }
    }

    match config.vk_video_live() {
        Some(vk_video_live) => {
            tracing::info!(
                "vk video live config ready: client_id={}, redirect_uri={}, credentials_redirect_uri={}",
                vk_video_live.client_id,
                vk_video_live.redirect_uri,
                vk_video_live.credentials_redirect_uri
            );
        }
        None => {
            tracing::info!(
                "vk video live config NOT configured: vk video live ingress will not work"
            );
        }
    }
}

pub trait IngressSpawner:
    Fn(
        PlatformId,
        Arc<PlatformCredentialService<SqlitePlatformCredentialRepository>>,
        EventSink,
        CancellationToken,
    ) -> Option<JoinHandle<()>>
    + Send
    + Sync
{
}

impl<F> IngressSpawner for F where
    F: Fn(
            PlatformId,
            Arc<PlatformCredentialService<SqlitePlatformCredentialRepository>>,
            EventSink,
            CancellationToken,
        ) -> Option<JoinHandle<()>>
        + Send
        + Sync
{
}

pub fn ingress_factory(
    twitch_config: Option<Arc<TwitchConfig>>,
    vk_video_live_config: Option<Arc<VkVideoLiveConfig>>,
    twitch_auth: Option<TwitchAuth>,
    vk_video_live_auth: Option<VkVideoLiveAuth>,
    stream_status: Arc<StreamStatus>,
) -> (&'static [PlatformId], Box<dyn IngressSpawner>) {
    let mut platform_ids = Vec::new();
    if twitch_config.is_some() && twitch_auth.is_some() {
        platform_ids.push(PlatformId::TWITCH);
    }
    if vk_video_live_config.is_some() && vk_video_live_auth.is_some() {
        platform_ids.push(PlatformId::VK_VIDEO_LIVE);
    }
    let platforms: &'static [PlatformId] = Box::leak(platform_ids.into_boxed_slice());

    let build =
        move |platform: PlatformId,
              credentials: Arc<PlatformCredentialService<SqlitePlatformCredentialRepository>>,
              sink: EventSink,
              token: CancellationToken|
              -> Option<JoinHandle<()>> {
            match platform {
                PlatformId::TWITCH => match (&twitch_config, &twitch_auth) {
                    (Some(config), Some(auth)) => {
                        let config = Arc::clone(config);
                        let auth = Arc::clone(auth);
                        Some(tokio::spawn(async move {
                            let credential_service = Arc::clone(&credentials);
                            let service = TwitchPlatformService::with_auth(config, auth);
                            if let Err(e) = service.run(sink, token).await {
                                if matches!(e, PlatformError::Auth(_))
                                    && let Err(clear) =
                                        credential_service.clear_credential(platform).await
                                {
                                    tracing::warn!(
                                        "{} ingress credential clear failed: {clear}",
                                        service.platform().as_name()
                                    );
                                }
                                tracing::error!(
                                    "{} ingress stopped: {e}",
                                    service.platform().as_name()
                                );
                            }
                        }))
                    }
                    _ => None,
                },
                PlatformId::VK_VIDEO_LIVE => match (&vk_video_live_config, &vk_video_live_auth) {
                    (Some(_config), Some(auth)) => {
                        let auth = Arc::clone(auth);
                        let stream_status = Arc::clone(&stream_status);
                        Some(tokio::spawn(async move {
                            let credential_service = Arc::clone(&credentials);
                            let service = VkVideoLivePlatformService::new(auth, stream_status);
                            if let Err(e) = service.run(sink, token).await {
                                if matches!(e, PlatformError::Auth(_))
                                    && let Err(clear) =
                                        credential_service.clear_credential(platform).await
                                {
                                    tracing::warn!(
                                        "{} ingress credential clear failed: {clear}",
                                        service.platform().as_name()
                                    );
                                }
                                tracing::error!(
                                    "{} ingress stopped: {e}",
                                    service.platform().as_name()
                                );
                            }
                        }))
                    }
                    _ => None,
                },
                _ => None,
            }
        };

    (platforms, Box::new(build))
}
