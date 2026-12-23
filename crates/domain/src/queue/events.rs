use std::future::Future;

use crate::error::event::EventError;
use model::queue::entry::QueueEntryId;
use model::roulette::slot::RouletteSlotId;

#[derive(Debug, Clone)]
pub enum SpinEvent {
    Started {
        entry_id: QueueEntryId,
        slot_id: RouletteSlotId,
        slot_name: String,
        slot_rarity: String,
        user_name: String,
    },
    Completed {
        entry_id: QueueEntryId,
    },
    Error {
        entry_id: QueueEntryId,
    },
}

pub trait SpinEventPublisher: Send + Sync {
    fn publish_spin(&self, event: SpinEvent)
    -> impl Future<Output = Result<(), EventError>> + Send;
}
