use std::sync::Arc;
use std::sync::nonpoison::Mutex;

use tokio::sync::mpsc;

use crate::events::DomainEventBus;
use crate::test_fixtures::test_services_inmemory;
use domain::actions::event::*;
use domain::actions::executor::*;
use domain::actions::platform::*;
use domain::actions::service::*;
use domain::error::platform_action::ActionError as TestActionError;
use domain::events::{ActionOutcome, DomainEvent, DomainEventPublisher};
use model::actions::action::*;
use model::actions::action::{Action, ActionId};
use model::event::PlatformEvent;
use model::platform::PlatformId;
use storage_inmemory::inmemory_platform::InMemoryPlatformRepository;
use storage_inmemory::inmemory_queue::InMemoryQueueRepository;
use storage_inmemory::inmemory_rarity::InMemoryRarityRepository;
use storage_inmemory::inmemory_roulette_slots::InMemoryRouletteSlotRepository;
use storage_inmemory::inmemory_user::InMemoryUserRepository;

struct SpyExecutor {
    inner: Arc<SpyInner>,
}

#[derive(Default)]
struct SpyInner {
    fail: bool,
    texts: Mutex<Vec<String>>,
}

impl SpyExecutor {
    fn ok() -> Self {
        Self {
            inner: Arc::new(SpyInner::default()),
        }
    }

    fn failing() -> Self {
        Self {
            inner: Arc::new(SpyInner {
                fail: true,
                texts: Mutex::new(Vec::new()),
            }),
        }
    }

    fn texts(&self) -> Vec<String> {
        self.inner.texts.lock().clone()
    }
}

impl Clone for SpyExecutor {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl PlatformActionExecutor for SpyExecutor {
    fn platform(&self) -> PlatformId {
        PlatformId::TWITCH
    }

    fn send_chat_message(
        &self,
        _ctx: &ActionContext,
        text: &str,
    ) -> impl Future<Output = Result<(), TestActionError>> + Send {
        let inner = Arc::clone(&self.inner);
        let text = text.to_string();
        async move {
            inner.texts.lock().push(text);
            if inner.fail {
                Err(TestActionError::Api("spy failure".to_string()))
            } else {
                Ok(())
            }
        }
    }
}

type TestExecutor = ActionExecutor<
    InMemoryQueueRepository,
    InMemoryRarityRepository,
    InMemoryRouletteSlotRepository,
    InMemoryUserRepository,
    InMemoryPlatformRepository,
    SpyExecutor,
>;

async fn setup(executor: SpyExecutor) -> TestExecutor {
    let (state, _queue_repo) = test_services_inmemory().await;
    let platform_actions = Arc::new(PlatformActionService::new().with_twitch(executor));
    ActionExecutor::new(
        Arc::clone(&state.queue_service),
        Arc::clone(&state.user_service),
        platform_actions,
        Arc::new(DomainEventBus::new()) as Arc<dyn DomainEventPublisher>,
    )
}

fn chat_event(event_id: &str, user_id: &str, user_name: &str) -> Arc<PlatformEvent> {
    Arc::new(PlatformEvent::chat_message(
        PlatformId::TWITCH,
        event_id,
        user_id.to_string(),
        user_name.to_string(),
        "hello".to_string(),
    ))
}

fn action_event(action: ActionKind, event_id: &str, user_id: &str, user_name: &str) -> ActionEvent {
    let now = chrono::Utc::now();
    ActionEvent::from_action(
        Arc::new(Action::new(
            ActionId::new(1),
            "test".to_string(),
            action,
            true,
            now,
            now,
        )),
        chat_event(event_id, user_id, user_name),
    )
}

#[tokio::test]
async fn no_action_enqueues_nothing() {
    let executor = setup(SpyExecutor::ok()).await;
    let (tx, rx) = mpsc::channel(2);
    tx.send(action_event(ActionKind::NoAction, "msg-0", "1", "viewer"))
        .await
        .unwrap();
    drop(tx);
    executor.run(rx).await;
    let stats = executor.queue_service.count_by_status().await.unwrap();
    assert_eq!(stats.pending, 0);
}

#[tokio::test]
async fn enqueue_roulette_creates_user_and_enqueues() {
    let executor = setup(SpyExecutor::ok()).await;
    let (tx, rx) = mpsc::channel(2);
    tx.send(action_event(
        ActionKind::EnqueueRoulette,
        "msg-1",
        "1",
        "viewer",
    ))
    .await
    .unwrap();
    drop(tx);
    executor.run(rx).await;

    let stats = executor.queue_service.count_by_status().await.unwrap();
    assert_eq!(stats.pending, 1);
    let user = executor
        .user_service
        .find_by_platform("twitch", "1")
        .await
        .unwrap()
        .expect("user created");
    assert_eq!(user.display_name, "viewer");
}

#[tokio::test]
async fn enqueue_roulette_reuses_existing_user() {
    let executor = setup(SpyExecutor::ok()).await;
    let existing = executor.user_service.create("viewer").await.unwrap();
    executor
        .user_service
        .link_platform(existing.id, "twitch", "1", "viewer")
        .await
        .unwrap();

    let (tx, rx) = mpsc::channel(2);
    tx.send(action_event(
        ActionKind::EnqueueRoulette,
        "msg-2",
        "1",
        "viewer",
    ))
    .await
    .unwrap();
    drop(tx);
    executor.run(rx).await;

    let user = executor
        .user_service
        .find_by_platform("twitch", "1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(user.id, existing.id);
}

#[tokio::test]
async fn chat_reply_is_rendered_and_dispatched_to_platform_executor() {
    let spy = SpyExecutor::ok();
    let executor = setup(spy.clone()).await;
    let (tx, rx) = mpsc::channel(2);
    tx.send(action_event(
        ActionKind::ChatReply {
            message_template: "привет, {username}!".to_string(),
        },
        "msg-3",
        "1",
        "viewer",
    ))
    .await
    .unwrap();
    drop(tx);
    executor.run(rx).await;

    assert_eq!(spy.texts(), vec!["привет, viewer!".to_string()]);
}

#[tokio::test]
async fn chat_reply_platform_failure_keeps_task_alive() {
    let spy = SpyExecutor::failing();
    let executor = setup(spy.clone()).await;
    let (tx, rx) = mpsc::channel(2);
    tx.send(action_event(
        ActionKind::ChatReply {
            message_template: "hi {username}".to_string(),
        },
        "msg-4",
        "1",
        "viewer",
    ))
    .await
    .unwrap();
    tx.send(action_event(
        ActionKind::EnqueueRoulette,
        "msg-5",
        "1",
        "viewer",
    ))
    .await
    .unwrap();
    drop(tx);
    executor.run(rx).await;

    assert_eq!(
        spy.texts(),
        vec!["hi viewer".to_string()],
        "failing executor must still be called"
    );

    let stats = executor.queue_service.count_by_status().await.unwrap();
    assert_eq!(stats.pending, 1, "task must survive a failing chat reply");
}

#[tokio::test]
async fn unregistered_platform_falls_back_to_unsupported_and_task_survives() {
    let (state, _queue_repo) = test_services_inmemory().await;
    let platform_actions: Arc<PlatformActionService<SpyExecutor>> =
        Arc::new(PlatformActionService::new());
    let executor = ActionExecutor::new(
        Arc::clone(&state.queue_service),
        Arc::clone(&state.user_service),
        platform_actions,
        Arc::new(DomainEventBus::new()) as Arc<dyn DomainEventPublisher>,
    );
    let (tx, rx) = mpsc::channel(2);
    tx.send(action_event(
        ActionKind::ChatReply {
            message_template: "hi {username}".to_string(),
        },
        "msg-6",
        "1",
        "viewer",
    ))
    .await
    .unwrap();
    tx.send(action_event(
        ActionKind::EnqueueRoulette,
        "msg-7",
        "1",
        "viewer",
    ))
    .await
    .unwrap();
    drop(tx);
    executor.run(rx).await;

    let stats = executor.queue_service.count_by_status().await.unwrap();
    assert_eq!(stats.pending, 1, "task must survive unsupported platform");
}

#[tokio::test]
async fn action_finished_reports_failure_and_success_and_keeps_processing() {
    let (state, _queue_repo) = test_services_inmemory().await;
    let spy = SpyExecutor::failing();
    let platform_actions: Arc<PlatformActionService<SpyExecutor>> =
        Arc::new(PlatformActionService::new().with_twitch(spy.clone()));
    let bus = DomainEventBus::new();
    let mut rx = bus.subscribe();
    let executor = ActionExecutor::new(
        Arc::clone(&state.queue_service),
        Arc::clone(&state.user_service),
        platform_actions,
        Arc::new(bus),
    );

    let (tx, rx_actions) = mpsc::channel(2);
    tx.send(action_event(
        ActionKind::ChatReply {
            message_template: "hi {username}".to_string(),
        },
        "msg-1",
        "1",
        "viewer",
    ))
    .await
    .unwrap();
    tx.send(action_event(
        ActionKind::EnqueueRoulette,
        "msg-2",
        "1",
        "viewer",
    ))
    .await
    .unwrap();
    drop(tx);
    executor.run(rx_actions).await;

    let mut finished = Vec::new();
    while let Ok(event) = rx.try_recv() {
        if let DomainEvent::ActionFinished {
            source, outcome, ..
        } = event.as_ref()
        {
            finished.push((source.event_id.clone(), outcome.clone()));
        }
    }
    assert_eq!(finished.len(), 2);
    assert_eq!(finished[0].0, "msg-1");
    assert!(matches!(
        &finished[0].1,
        ActionOutcome::Failed { message } if message.contains("spy failure")
    ));
    assert_eq!(finished[1].0, "msg-2");
    assert_eq!(finished[1].1, ActionOutcome::Succeeded);
    assert_eq!(spy.texts(), vec!["hi viewer".to_string()]);
    let stats = executor.queue_service.count_by_status().await.unwrap();
    assert_eq!(stats.pending, 1);
}
