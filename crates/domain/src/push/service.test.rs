use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use storage_inmemory::inmemory_push::InMemoryPushSubscriptionRepository;
use tokio::sync::Barrier;
use tokio::time::timeout;

use model::error::RepositoryError;
use model::push::repository::PushSubscriptionRepository;
use model::push::{NewPushSubscription, PushSubscription, PushSubscriptionId};
use model::user::UserId;

use super::PUSH_BROADCAST_CONCURRENCY;
use crate::error::PushServiceError;
use crate::push::service::{PushOutcome, PushPayload, PushSender, PushService};

struct FakeSender {
    outcomes: Mutex<VecDeque<PushOutcome>>,
    sends: AtomicUsize,
}

impl FakeSender {
    fn new(outcomes: Vec<PushOutcome>) -> Self {
        Self {
            outcomes: Mutex::new(outcomes.into()),
            sends: AtomicUsize::new(0),
        }
    }
}

impl PushSender for FakeSender {
    async fn send(
        &self,
        _subscription: &PushSubscription,
        _payload: &PushPayload,
    ) -> Result<PushOutcome, String> {
        self.sends.fetch_add(1, Ordering::Relaxed);
        Ok(self
            .outcomes
            .lock()
            .expect("lock")
            .pop_front()
            .unwrap_or(PushOutcome::Delivered))
    }
}

struct BoundedSender {
    barrier: Arc<Barrier>,
    calls: AtomicUsize,
    active: AtomicUsize,
    max_active: AtomicUsize,
}

impl BoundedSender {
    fn new(limit: usize) -> Self {
        Self {
            barrier: Arc::new(Barrier::new(limit)),
            calls: AtomicUsize::new(0),
            active: AtomicUsize::new(0),
            max_active: AtomicUsize::new(0),
        }
    }
}

impl PushSender for BoundedSender {
    async fn send(
        &self,
        _subscription: &PushSubscription,
        _payload: &PushPayload,
    ) -> Result<PushOutcome, String> {
        let active = self.active.fetch_add(1, Ordering::Relaxed) + 1;
        self.max_active.fetch_max(active, Ordering::Relaxed);
        if self.calls.fetch_add(1, Ordering::Relaxed) < PUSH_BROADCAST_CONCURRENCY {
            self.barrier.wait().await;
        }
        self.active.fetch_sub(1, Ordering::Relaxed);
        Ok(PushOutcome::Delivered)
    }
}

struct ToggleFailureRepo {
    inner: InMemoryPushSubscriptionRepository,
    fail_delivery: AtomicBool,
}

impl ToggleFailureRepo {
    fn new() -> Self {
        Self {
            inner: InMemoryPushSubscriptionRepository::new(),
            fail_delivery: AtomicBool::new(false),
        }
    }
}

impl PushSubscriptionRepository for ToggleFailureRepo {
    async fn upsert(
        &self,
        subscription: &NewPushSubscription,
    ) -> Result<PushSubscription, RepositoryError> {
        self.inner.upsert(subscription).await
    }

    async fn list_all(&self) -> Result<Vec<PushSubscription>, RepositoryError> {
        self.inner.list_all().await
    }

    async fn list_by_user(
        &self,
        user_id: UserId,
    ) -> Result<Vec<PushSubscription>, RepositoryError> {
        self.inner.list_by_user(user_id).await
    }

    async fn delete_by_user_and_endpoint(
        &self,
        user_id: UserId,
        endpoint: &str,
    ) -> Result<bool, RepositoryError> {
        self.inner
            .delete_by_user_and_endpoint(user_id, endpoint)
            .await
    }

    async fn record_delivery(&self, id: PushSubscriptionId) -> Result<(), RepositoryError> {
        if self.fail_delivery.load(Ordering::Relaxed) {
            return Err(RepositoryError::Database("record failed".into()));
        }
        self.inner.record_delivery(id).await
    }

    async fn record_failure(&self, id: PushSubscriptionId) -> Result<(), RepositoryError> {
        self.inner.record_failure(id).await
    }

    async fn delete(&self, id: PushSubscriptionId) -> Result<bool, RepositoryError> {
        self.inner.delete(id).await
    }
}

fn payload() -> PushPayload {
    PushPayload::new("title", "body", "https://sapa-tv.ru/", "tag")
}

#[tokio::test]
async fn subscribe_validates_endpoint() {
    let repo = Arc::new(InMemoryPushSubscriptionRepository::new());
    let service = PushService::new(Arc::clone(&repo), Arc::new(FakeSender::new(vec![])));

    let error = service
        .subscribe(UserId::new(1), "http://push.example/1", "key", "auth", None)
        .await
        .expect_err("http rejected");
    assert!(error.to_string().contains("https"));
}

#[tokio::test]
async fn broadcast_deletes_gone_and_counts_retry() {
    let repo = Arc::new(InMemoryPushSubscriptionRepository::new());
    let sender = Arc::new(FakeSender::new(vec![
        PushOutcome::Delivered,
        PushOutcome::Gone,
        PushOutcome::Retry,
    ]));
    let service = PushService::new(Arc::clone(&repo), sender);

    for index in 0..3 {
        service
            .subscribe(
                UserId::new(1),
                &format!("https://push.example/{index}"),
                "key",
                "auth",
                None,
            )
            .await
            .expect("subscribe");
    }

    let delivered = service.broadcast(&payload()).await.expect("broadcast");
    assert_eq!(delivered, 1);
    let remaining = repo.list_all().await.expect("list");
    assert_eq!(remaining.len(), 2);
    assert!(remaining.iter().any(|it| it.failure_count == 1));
}

#[tokio::test]
async fn unsubscribe_only_removes_own_endpoint() {
    let repo = Arc::new(InMemoryPushSubscriptionRepository::new());
    let service = PushService::new(Arc::clone(&repo), Arc::new(FakeSender::new(vec![])));

    service
        .subscribe(
            UserId::new(1),
            "https://push.example/1",
            "key",
            "auth",
            None,
        )
        .await
        .expect("subscribe");
    assert!(
        !service
            .unsubscribe(UserId::new(2), "https://push.example/1")
            .await
            .expect("unsubscribe")
    );
    assert!(
        service
            .unsubscribe(UserId::new(1), "https://push.example/1")
            .await
            .expect("unsubscribe")
    );
}

#[tokio::test]
async fn broadcast_sends_up_to_bounded_concurrency() {
    let repo = Arc::new(InMemoryPushSubscriptionRepository::new());
    let sender = Arc::new(BoundedSender::new(PUSH_BROADCAST_CONCURRENCY));
    let service = PushService::new(Arc::clone(&repo), Arc::clone(&sender));

    for index in 0..PUSH_BROADCAST_CONCURRENCY + 4 {
        service
            .subscribe(
                UserId::new(1),
                &format!("https://push.example/{index}"),
                "key",
                "auth",
                None,
            )
            .await
            .expect("subscribe");
    }

    let delivered = timeout(Duration::from_secs(2), service.broadcast(&payload()))
        .await
        .expect("broadcast must not wait for a full barrier when concurrency is lower")
        .expect("broadcast");
    assert_eq!(delivered, PUSH_BROADCAST_CONCURRENCY + 4);
    assert_eq!(
        sender.max_active.load(Ordering::Relaxed),
        PUSH_BROADCAST_CONCURRENCY
    );
    assert_eq!(sender.active.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn broadcast_reports_persistence_error_after_sending_all() {
    let repo = Arc::new(ToggleFailureRepo::new());
    let sender = Arc::new(FakeSender::new(vec![]));
    let service = PushService::new(Arc::clone(&repo), Arc::clone(&sender));

    for index in 0..3 {
        service
            .subscribe(
                UserId::new(1),
                &format!("https://push.example/{index}"),
                "key",
                "auth",
                None,
            )
            .await
            .expect("subscribe");
    }
    repo.fail_delivery.store(true, Ordering::Relaxed);

    let error = service
        .broadcast(&payload())
        .await
        .expect_err("persistence error");
    assert!(matches!(error, PushServiceError::Repo(_)));
    assert_eq!(sender.sends.load(Ordering::Relaxed), 3);
}
