use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::sync::{broadcast, mpsc};
use tokio::time::timeout;

use crate::actions::service::ActionService;
use model::actions::action::{Action, ActionKind};
use model::actions::repository::ActionRepository;
use model::error::RepositoryError;
use model::event::{PlatformEvent, RuleTrigger};
use model::platform::PlatformId;
use model::rules::rule::{RuleConditions, RuleId};
use storage_inmemory::inmemory_actions::InMemoryActionRepository;
use storage_inmemory::inmemory_rules::InMemoryRuleRepository;

use super::*;

type TestActions = ActionService<InMemoryActionRepository>;
type TestRules = RuleService<InMemoryRuleRepository, InMemoryActionRepository>;
type TestEngine = RuleEngine<InMemoryRuleRepository, InMemoryActionRepository>;

#[derive(Default)]
struct TestPublisher {
    events: Mutex<Vec<DomainEvent>>,
}

impl DomainEventPublisher for TestPublisher {
    fn publish(&self, event: DomainEvent) {
        self.events.lock().unwrap().push(event);
    }
}

fn test_publisher() -> Arc<TestPublisher> {
    Arc::new(TestPublisher::default())
}

async fn setup() -> (Arc<TestRules>, Arc<TestActions>) {
    let actions = Arc::new(TestActions::new(Arc::new(InMemoryActionRepository::new())));
    let rules = Arc::new(RuleService::new(
        Arc::new(InMemoryRuleRepository::new()),
        Arc::clone(&actions),
    ));
    (rules, actions)
}

fn chat_event(user_id: &str, text: &str) -> Arc<PlatformEvent> {
    Arc::new(PlatformEvent::chat_message(
        PlatformId::TWITCH,
        "msg-1",
        user_id.to_string(),
        "viewer".to_string(),
        text.to_string(),
    ))
}

fn reward_event() -> Arc<PlatformEvent> {
    Arc::new(PlatformEvent::reward_redemption(
        PlatformId::TWITCH,
        "red-1",
        "1".to_string(),
        "viewer".to_string(),
        "reward-9".to_string(),
        "Spin".to_string(),
        500,
        "please".to_string(),
        "unfulfilled".to_string(),
    ))
}

async fn seed_action(actions: &TestActions, kind: ActionKind) -> ActionId {
    actions.create("test", kind, true).await.unwrap().id
}

fn chat_conditions() -> RuleConditions {
    RuleConditions::ChatMessage(MessageConditions::new(
        MessageMatcher::Contains,
        Some("!spin".into()),
    ))
}

#[test]
fn chat_matcher_contains() {
    let conditions = chat_conditions();
    assert!(conditions_match(
        &conditions,
        &chat_event("1", "hey !spin please").payload,
        PlatformId::TWITCH,
    ));
    assert!(!conditions_match(
        &conditions,
        &chat_event("1", "hey").payload,
        PlatformId::TWITCH
    ));
}

#[test]
fn chat_matcher_equals() {
    let conditions = RuleConditions::ChatMessage(MessageConditions::new(
        MessageMatcher::Equals,
        Some("!spin".into()),
    ));
    assert!(conditions_match(
        &conditions,
        &chat_event("1", "!spin").payload,
        PlatformId::TWITCH
    ));
    assert!(!conditions_match(
        &conditions,
        &chat_event("1", "!spin ").payload,
        PlatformId::TWITCH
    ));
}

#[test]
fn chat_matcher_missing_pattern_matches_nothing() {
    let conditions =
        RuleConditions::ChatMessage(MessageConditions::new(MessageMatcher::Contains, None));
    assert!(!conditions_match(
        &conditions,
        &chat_event("1", "!spin").payload,
        PlatformId::TWITCH
    ));
}

#[test]
fn reward_conditions_match_by_id() {
    let expected =
        RuleConditions::RewardRedemption(RewardConditions::new(vec!["reward-9".into()], None));
    let wildcard = RuleConditions::RewardRedemption(RewardConditions::new(Vec::new(), None));
    assert!(conditions_match(
        &expected,
        &reward_event().payload,
        PlatformId::TWITCH
    ));
    assert!(conditions_match(
        &wildcard,
        &reward_event().payload,
        PlatformId::TWITCH
    ));
}

#[test]
fn reward_conditions_match_by_platform() {
    let vk_video_live_only = RuleConditions::RewardRedemption(RewardConditions::new(
        Vec::new(),
        Some(PlatformId::VK_VIDEO_LIVE),
    ));
    assert!(!conditions_match(
        &vk_video_live_only,
        &reward_event().payload,
        PlatformId::TWITCH
    ));
    assert!(conditions_match(
        &vk_video_live_only,
        &reward_event().payload,
        PlatformId::VK_VIDEO_LIVE
    ));
}

#[test]
fn mismatched_trigger_never_matches() {
    assert!(!conditions_match(
        &chat_conditions(),
        &reward_event().payload,
        PlatformId::TWITCH
    ));
}

#[tokio::test]
async fn engine_forwards_matching_event_only() {
    let (rules, actions) = setup().await;
    let expected_action = seed_action(&actions, ActionKind::EnqueueRoulette).await;
    let rule = rules
        .create(
            "spin",
            true,
            RuleTrigger::ChatMessage,
            chat_conditions(),
            expected_action,
        )
        .await
        .unwrap();

    let publisher = test_publisher();
    let engine = TestEngine::new(
        Arc::clone(&rules),
        Arc::clone(&actions),
        Arc::clone(&publisher) as Arc<dyn DomainEventPublisher>,
    );
    let (tx, mut rx) = mpsc::channel(1);
    let (btx, brx) = broadcast::channel(1);
    let handle = tokio::spawn(async move { engine.run(brx, tx).await });

    btx.send(chat_event("1", "!spin now")).unwrap();
    assert!(rx.recv().await.is_some());

    btx.send(chat_event("1", "plain")).unwrap();
    assert!(rx.try_recv().is_err(), "non-matching event must be skipped");

    drop(btx);
    handle.await.unwrap();
    let events = publisher.events.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert!(matches!(
        &events[0],
        DomainEvent::RuleTriggered {
            rule_id,
            rule_name,
            action_id,
            source,
        } if *rule_id == rule.id
            && rule_name == "spin"
            && *action_id == expected_action
            && source.event_id == "msg-1"
    ));
}

#[tokio::test]
async fn engine_reloads_after_rule_disabled() {
    let (rules, actions) = setup().await;
    let action_id = seed_action(&actions, ActionKind::EnqueueRoulette).await;
    let rule = rules
        .create(
            "spin",
            true,
            RuleTrigger::ChatMessage,
            chat_conditions(),
            action_id,
        )
        .await
        .unwrap();

    let engine = TestEngine::new(Arc::clone(&rules), Arc::clone(&actions), test_publisher());
    let (tx, mut rx) = mpsc::channel(1);
    let (btx, brx) = broadcast::channel(1);
    let handle = tokio::spawn(async move { engine.run(brx, tx).await });

    btx.send(chat_event("1", "!spin")).unwrap();
    assert!(rx.recv().await.is_some());

    rules.update(rule.with_enabled(false)).await.unwrap();

    btx.send(chat_event("1", "!spin")).unwrap();
    assert!(rx.try_recv().is_err(), "disabled rule must not fire");

    drop(btx);
    handle.await.unwrap();
}

#[tokio::test]
async fn engine_reloads_after_action_deleted() {
    let (rules, actions) = setup().await;
    let action = actions
        .create("reply", ActionKind::NoAction, true)
        .await
        .unwrap();
    rules
        .create(
            "spin",
            true,
            RuleTrigger::ChatMessage,
            chat_conditions(),
            action.id,
        )
        .await
        .unwrap();

    let engine = TestEngine::new(Arc::clone(&rules), Arc::clone(&actions), test_publisher());
    let (tx, mut rx) = mpsc::channel(1);
    let (btx, brx) = broadcast::channel(1);
    let handle = tokio::spawn(async move { engine.run(brx, tx).await });

    btx.send(chat_event("1", "!spin")).unwrap();
    assert!(rx.recv().await.is_some());

    actions.delete(action.id).await.unwrap();

    btx.send(chat_event("1", "!spin")).unwrap();
    assert!(rx.try_recv().is_err(), "deleted action must not fire");

    drop(btx);
    handle.await.unwrap();
}

struct LookupGatedActions {
    inner: Arc<InMemoryActionRepository>,
    allow_lookup: Arc<AtomicBool>,
}

impl ActionRepository for LookupGatedActions {
    async fn create(
        &self,
        name: &str,
        kind: ActionKind,
        enabled: bool,
    ) -> Result<Action, RepositoryError> {
        self.inner.create(name, kind, enabled).await
    }

    async fn get_by_id(&self, id: ActionId) -> Result<Option<Action>, RepositoryError> {
        if !self.allow_lookup.load(Ordering::SeqCst) {
            return Err(RepositoryError::Database(
                "per-action lookup is disabled".to_string(),
            ));
        }
        self.inner.get_by_id(id).await
    }

    async fn list(&self) -> Result<Vec<Action>, RepositoryError> {
        self.inner.list().await
    }

    async fn update(&self, action: Action) -> Result<Option<Action>, RepositoryError> {
        self.inner.update(action).await
    }

    async fn delete(&self, id: ActionId) -> Result<bool, RepositoryError> {
        self.inner.delete(id).await
    }
}

#[tokio::test]
async fn reload_loads_actions_once_instead_of_looking_up_each_rule() {
    let allow_lookup = Arc::new(AtomicBool::new(true));
    let actions_repo = Arc::new(LookupGatedActions {
        inner: Arc::new(InMemoryActionRepository::new()),
        allow_lookup: Arc::clone(&allow_lookup),
    });
    let actions = Arc::new(ActionService::new(Arc::clone(&actions_repo)));
    let rules = Arc::new(
        RuleService::<InMemoryRuleRepository, LookupGatedActions>::new(
            Arc::new(InMemoryRuleRepository::new()),
            Arc::clone(&actions),
        ),
    );
    let action_id = actions
        .create("reply", ActionKind::NoAction, true)
        .await
        .unwrap()
        .id;
    rules
        .create(
            "spin",
            true,
            RuleTrigger::ChatMessage,
            chat_conditions(),
            action_id,
        )
        .await
        .unwrap();

    allow_lookup.store(false, Ordering::SeqCst);
    let engine = RuleEngine::new(Arc::clone(&rules), Arc::clone(&actions), test_publisher());
    let (tx, mut rx) = mpsc::channel(1);
    let (btx, brx) = broadcast::channel(1);
    let handle = tokio::spawn(async move { engine.run(brx, tx).await });

    btx.send(chat_event("1", "!spin")).unwrap();
    timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("engine must process event after batch action load")
        .expect("action event must be sent");

    drop(btx);
    handle.await.unwrap();
}

#[test]
fn rule_id_repr_stable() {
    assert_eq!(RuleId::new(3).to_string(), "3");
}
