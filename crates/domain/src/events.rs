use std::sync::Arc;

use chrono::{DateTime, Utc};

use model::actions::ActionId;
use model::event::PlatformEvent;
use model::platform::PlatformId;
use model::queue::entry::{QueueEntry, QueueEntryId};
use model::roulette::slot::RouletteSlotId;
use model::rules::rule::RuleId;
use model::user::UserId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct QueueRevision(u64);

impl QueueRevision {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct QueueEntrySnapshot {
    pub id: QueueEntryId,
    pub user_id: UserId,
    pub user_name: String,
    pub platform: Option<PlatformId>,
    pub result_slot_id: Option<RouletteSlotId>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<&QueueEntry> for QueueEntrySnapshot {
    fn from(entry: &QueueEntry) -> Self {
        Self {
            id: entry.id,
            user_id: entry.user_id,
            user_name: entry.user_name.clone(),
            platform: entry.platform,
            result_slot_id: entry.result_slot_id,
            created_at: entry.created_at,
            updated_at: entry.updated_at,
        }
    }
}

#[derive(Debug, Clone)]
pub enum QueueEvent {
    Enqueued {
        entry: QueueEntrySnapshot,
        revision: QueueRevision,
    },
    Started {
        entry: QueueEntrySnapshot,
        slot_id: RouletteSlotId,
        slot_name: String,
        slot_rarity: String,
        revision: QueueRevision,
    },
    Completed {
        entry: QueueEntrySnapshot,
        revision: QueueRevision,
    },
    Cancelled {
        entry: QueueEntrySnapshot,
        revision: QueueRevision,
    },
    TimedOut {
        entry: QueueEntrySnapshot,
        revision: QueueRevision,
    },
    Purged {
        entry_ids: Vec<QueueEntryId>,
        revision: QueueRevision,
    },
}

impl QueueEvent {
    pub fn revision(&self) -> QueueRevision {
        match self {
            Self::Enqueued { revision, .. }
            | Self::Started { revision, .. }
            | Self::Completed { revision, .. }
            | Self::Cancelled { revision, .. }
            | Self::TimedOut { revision, .. }
            | Self::Purged { revision, .. } => *revision,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionOutcome {
    Succeeded,
    Failed { message: String },
}

#[derive(Debug, Clone)]
pub enum DomainEvent {
    Platform {
        event: Arc<PlatformEvent>,
    },
    RuleTriggered {
        rule_id: RuleId,
        rule_name: String,
        action_id: ActionId,
        source: Arc<PlatformEvent>,
    },
    ActionFinished {
        action_id: ActionId,
        source: Arc<PlatformEvent>,
        outcome: ActionOutcome,
    },
    Queue(QueueEvent),
}

pub trait DomainEventPublisher: Send + Sync {
    fn publish(&self, event: DomainEvent);
}

#[cfg(test)]
#[path = "events.test.rs"]
mod tests;
