use std::sync::Arc;

use tokio::select;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::actions::twitch_executor::TwitchActionExecutor;
use crate::actions::vk_video_live_executor::VkVideoLiveActionExecutor;
use crate::state::AppState;
use domain::actions::event::ActionEvent;
use domain::actions::executor::ActionExecutor;
use domain::actions::service::PlatformActionService;
use domain::events::DomainEventPublisher;
use domain::rules::engine::RuleEngine;
use model::consts::actions::BUS_CAPACITY;

pub fn start_rule_pipeline(state: &AppState, shutdown: &CancellationToken) {
    let (tx, rx) = mpsc::channel::<ActionEvent>(BUS_CAPACITY);

    let mut platform_actions = PlatformActionService::new();
    if let (Some(config), Some(twitch_ingress_auth)) = (
        state.config.twitch().map(|twitch| Arc::new(twitch.clone())),
        state.twitch_ingress_auth.clone(),
    ) {
        platform_actions =
            platform_actions.with_twitch(TwitchActionExecutor::new(config, twitch_ingress_auth));
    }
    if let Some(vk_video_live_ingress_auth) = state.vk_video_live_ingress_auth.clone() {
        platform_actions = platform_actions
            .with_vk_video_live(VkVideoLiveActionExecutor::new(vk_video_live_ingress_auth));
    }

    let events: Arc<dyn DomainEventPublisher> = Arc::new(state.events.clone());
    let executor = Arc::new(ActionExecutor::new(
        Arc::clone(&state.queue_service),
        Arc::clone(&state.user_service),
        Arc::new(platform_actions),
        Arc::clone(&events),
    ));

    let engine = RuleEngine::new(
        Arc::clone(&state.rule_service),
        Arc::clone(&state.action_service),
        events,
    );
    let event_rx = state.ingress.subscribe();

    let engine_token = shutdown.child_token();
    tokio::spawn(async move {
        select! {
            biased;
            _ = engine_token.cancelled() => {}
            _ = engine.run(event_rx, tx) => {}
        }
    });

    let executor_token = shutdown.child_token();
    tokio::spawn(async move {
        select! {
            biased;
            _ = executor_token.cancelled() => {}
            _ = executor.run(rx) => {}
        }
    });
}
