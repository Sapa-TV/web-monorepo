use std::sync::{Arc, Mutex};

use model::config::runtime::RuntimeConfig;
use model::queue::entry::QueueStatus;
use model::roulette::rarity::Rarity;
use model::roulette::rarity::RarityId;
use model::roulette::slot::RouletteSlot;
use model::roulette::slot::RouletteSlotId;
use model::user::UserId;
use storage_inmemory::inmemory_queue::InMemoryQueueRepository;
use storage_inmemory::inmemory_rarity::InMemoryRarityRepository;
use storage_inmemory::inmemory_roulette_slots::InMemoryRouletteSlotRepository;

use super::*;
use crate::config::settings::SharedSettings;
use crate::events::{DomainEvent, DomainEventPublisher, QueueEvent};
use crate::random::StandardRandomProvider;
use crate::roulette::slot_service::RouletteSlotService;

#[derive(Default)]
struct RecordingPublisher {
    events: Mutex<Vec<DomainEvent>>,
}

impl DomainEventPublisher for RecordingPublisher {
    fn publish(&self, event: DomainEvent) {
        self.events.lock().unwrap().push(event);
    }
}

impl RecordingPublisher {
    fn queue_events(&self) -> Vec<QueueEvent> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter_map(|event| match event {
                DomainEvent::Queue(event) => Some(event.clone()),
                _ => None,
            })
            .collect()
    }
}

async fn setup(
    with_rarity: bool,
) -> (
    QueueService<InMemoryQueueRepository, InMemoryRarityRepository, InMemoryRouletteSlotRepository>,
    Arc<RecordingPublisher>,
) {
    let rarity_service = Arc::new(
        RarityService::build(Arc::new(InMemoryRarityRepository::new()))
            .await
            .unwrap(),
    );
    if with_rarity {
        rarity_service
            .save(Rarity::new(
                RarityId::new(1),
                "common",
                "Common",
                "c.png",
                "#fff",
            ))
            .await
            .unwrap();
    }
    let slot_service = Arc::new(
        RouletteSlotService::build(Arc::new(InMemoryRouletteSlotRepository::new()))
            .await
            .unwrap(),
    );
    slot_service
        .add_slot(RouletteSlot::new(
            RouletteSlotId::new(1),
            "slot",
            RarityId::new(1),
            100,
            "test",
        ))
        .await
        .unwrap();
    let publisher = Arc::new(RecordingPublisher::default());
    let roulette = RouletteService::new(slot_service, StandardRandomProvider::new());
    let queue = QueueService::new(
        Arc::new(InMemoryQueueRepository::new()),
        rarity_service,
        roulette,
        publisher.clone(),
        SharedSettings::new(RuntimeConfig::test_runtime("test-key")),
    );
    (queue, publisher)
}

#[tokio::test]
async fn successful_transitions_emit_ordered_events_with_revisions() {
    let (queue, publisher) = setup(true).await;
    let created = queue.enqueue(UserId::new(1), "viewer").await.unwrap();
    let (started, slot) = queue.dequeue_next().await.unwrap();
    queue.complete(created.id).await.unwrap();

    let events = publisher.queue_events();
    assert_eq!(events.len(), 3);
    assert!(matches!(
        &events[0],
        QueueEvent::Enqueued { entry, revision } if entry.id == created.id && revision.get() == 1
    ));
    assert!(matches!(
        &events[1],
        QueueEvent::Started { entry, slot_name, slot_rarity, revision, .. }
            if entry.id == started.id
                && slot_name == "slot"
                && slot_rarity == "Common"
                && revision.get() == 2
    ));
    assert!(matches!(
        &events[2],
        QueueEvent::Completed { entry, revision } if entry.id == created.id && revision.get() == 3
    ));
    assert_eq!(slot.id, RouletteSlotId::new(1));
}

#[tokio::test]
async fn rejected_transition_emits_no_event() {
    let (queue, publisher) = setup(true).await;
    let entry = queue.enqueue(UserId::new(1), "viewer").await.unwrap();
    let before = publisher.queue_events().len();

    assert!(matches!(
        queue.complete(entry.id).await,
        Err(QueueServiceError::NotSpinning)
    ));
    assert!(matches!(queue.cancel(entry.id).await, Ok(())));
    assert_eq!(publisher.queue_events().len(), before + 1);
    assert!(matches!(
        publisher.queue_events().last(),
        Some(QueueEvent::Cancelled { .. })
    ));
    assert!(matches!(
        queue.cancel(entry.id).await,
        Err(QueueServiceError::NotCancellable)
    ));
    assert_eq!(publisher.queue_events().len(), before + 1);
}

#[tokio::test]
async fn missing_rarity_fails_before_queue_mutation() {
    let (queue, publisher) = setup(false).await;
    let entry = queue.enqueue(UserId::new(1), "viewer").await.unwrap();
    let before = publisher.queue_events().len();

    assert!(matches!(
        queue.dequeue_next().await,
        Err(QueueServiceError::RarityNotFound)
    ));
    assert_eq!(publisher.queue_events().len(), before);
    let stored = queue.get_by_id(entry.id).await.unwrap().unwrap();
    assert_eq!(stored.status, QueueStatus::Pending);
}
