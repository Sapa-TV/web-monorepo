use std::sync::Arc;

use tokio::sync::broadcast;

use domain::events::{DomainEvent, DomainEventPublisher};

const EVENT_BUS_CAPACITY: usize = 256;

#[derive(Clone)]
#[non_exhaustive]
pub struct DomainEventBus {
    tx: broadcast::Sender<Arc<DomainEvent>>,
}

impl DomainEventBus {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(EVENT_BUS_CAPACITY);
        Self { tx }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Arc<DomainEvent>> {
        self.tx.subscribe()
    }
}

impl Default for DomainEventBus {
    fn default() -> Self {
        Self::new()
    }
}

impl DomainEventPublisher for DomainEventBus {
    fn publish(&self, event: DomainEvent) {
        if self.tx.send(Arc::new(event)).is_err() {
            tracing::trace!("domain event dropped: no subscribers");
        }
    }
}
