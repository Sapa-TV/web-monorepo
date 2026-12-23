use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use tokio::sync::Mutex;

use crate::config::settings::SharedSettings;
use crate::error::QueueServiceError;
use crate::events::{
    DomainEvent, DomainEventPublisher, QueueEntrySnapshot, QueueEvent, QueueRevision,
};
use crate::random::StandardRandomProvider;
use crate::roulette::machine::RouletteService;
use crate::roulette::rarity_service::RarityService;
use model::consts::queue::MAX_PAGE_LIMIT;
use model::queue::entry::{QueueEntry, QueueEntryId, QueuePage, QueueStats, QueueStatus};
use model::queue::repository::{DequeueOutcome, QueueRepository, StatusUpdateOutcome};
use model::roulette::rarity::RarityRepository;
use model::roulette::repository::RouletteSlotRepository;
use model::roulette::slot::RouletteSlot;
use model::user::UserId;

type Roulette<R> = RouletteService<StandardRandomProvider, Arc<R>>;

#[non_exhaustive]
pub struct QueueService<Q, R, S>
where
    Q: QueueRepository,
    R: RarityRepository,
    S: RouletteSlotRepository,
{
    queue_repo: Arc<Q>,
    rarity_service: Arc<RarityService<Arc<R>>>,
    roulette: Roulette<S>,
    events: Arc<dyn DomainEventPublisher>,
    gate: Arc<Mutex<QueueRevision>>,
    settings: SharedSettings,
}

impl<Q, R, S> Clone for QueueService<Q, R, S>
where
    Q: QueueRepository,
    R: RarityRepository,
    S: RouletteSlotRepository,
{
    fn clone(&self) -> Self {
        Self {
            queue_repo: Arc::clone(&self.queue_repo),
            rarity_service: Arc::clone(&self.rarity_service),
            roulette: self.roulette.clone(),
            events: Arc::clone(&self.events),
            gate: Arc::clone(&self.gate),
            settings: self.settings.clone(),
        }
    }
}

impl<Q, R, S> QueueService<Q, R, S>
where
    Q: QueueRepository,
    R: RarityRepository,
    S: RouletteSlotRepository,
{
    pub fn new(
        queue_repo: Arc<Q>,
        rarity_service: Arc<RarityService<Arc<R>>>,
        roulette: Roulette<S>,
        events: Arc<dyn DomainEventPublisher>,
        settings: SharedSettings,
    ) -> Self {
        Self {
            queue_repo,
            rarity_service,
            roulette,
            events,
            gate: Arc::new(Mutex::new(QueueRevision::new(0))),
            settings,
        }
    }

    fn publish_queue(
        &self,
        revision: &mut QueueRevision,
        build: impl FnOnce(QueueRevision) -> QueueEvent,
    ) {
        *revision = QueueRevision::new(revision.get() + 1);
        self.events.publish(DomainEvent::Queue(build(*revision)));
    }

    pub async fn dequeue_next(&self) -> Result<(QueueEntry, RouletteSlot), QueueServiceError> {
        let slot = self.roulette.roll().ok_or(QueueServiceError::NoSlots)?;
        let slot_rarity = self
            .rarity_service
            .get_by_id(slot.rarity_id)
            .map(|r| r.display_name)
            .ok_or(QueueServiceError::RarityNotFound)?;

        let mut revision = self.gate.lock().await;
        let entry = match self.queue_repo.dequeue_next_with_slot(slot.id).await? {
            DequeueOutcome::Picked(entry) => entry,
            DequeueOutcome::AlreadyActive => return Err(QueueServiceError::AlreadyActive),
            DequeueOutcome::Empty => return Err(QueueServiceError::QueueEmpty),
        };

        let snapshot = QueueEntrySnapshot::from(&entry);
        self.publish_queue(&mut revision, |revision| QueueEvent::Started {
            entry: snapshot,
            slot_id: slot.id,
            slot_name: slot.name.clone(),
            slot_rarity,
            revision,
        });

        Ok((entry, slot))
    }

    pub async fn complete(&self, id: QueueEntryId) -> Result<(), QueueServiceError> {
        let mut revision = self.gate.lock().await;
        let updated = match self
            .queue_repo
            .update_status_if(id, QueueStatus::Spinning, QueueStatus::Completed)
            .await?
        {
            StatusUpdateOutcome::Updated(entry) => entry,
            StatusUpdateOutcome::NotFound => return Err(QueueServiceError::NotFound),
            StatusUpdateOutcome::StatusMismatch => return Err(QueueServiceError::NotSpinning),
        };

        let snapshot = QueueEntrySnapshot::from(&updated);
        self.publish_queue(&mut revision, |revision| QueueEvent::Completed {
            entry: snapshot,
            revision,
        });
        Ok(())
    }

    pub async fn cancel(&self, id: QueueEntryId) -> Result<(), QueueServiceError> {
        let mut revision = self.gate.lock().await;
        let entry = self
            .queue_repo
            .get_by_id(id)
            .await?
            .ok_or(QueueServiceError::NotFound)?;

        if entry.status != QueueStatus::Pending && entry.status != QueueStatus::Error {
            return Err(QueueServiceError::NotCancellable);
        }

        let updated = match self
            .queue_repo
            .update_status_if(id, entry.status, QueueStatus::Cancelled)
            .await?
        {
            StatusUpdateOutcome::Updated(entry) => entry,
            StatusUpdateOutcome::NotFound => return Err(QueueServiceError::NotFound),
            StatusUpdateOutcome::StatusMismatch => return Err(QueueServiceError::NotCancellable),
        };

        let snapshot = QueueEntrySnapshot::from(&updated);
        self.publish_queue(&mut revision, |revision| QueueEvent::Cancelled {
            entry: snapshot,
            revision,
        });
        Ok(())
    }

    pub fn timeout(&self) -> Duration {
        Duration::from_secs(self.settings.read().roulette.timeout_secs)
    }

    pub async fn mark_timed_out(&self) -> Result<(), QueueServiceError> {
        let timeout = Duration::from_secs(self.settings.read().roulette.timeout_secs);
        let cutoff = Utc::now()
            .checked_sub_signed(chrono::Duration::seconds(timeout.as_secs() as i64))
            .unwrap_or_else(Utc::now);
        let mut revision = self.gate.lock().await;
        let entries = self.queue_repo.mark_timed_out(cutoff).await?;
        for entry in entries {
            let snapshot = QueueEntrySnapshot::from(&entry);
            self.publish_queue(&mut revision, |revision| QueueEvent::TimedOut {
                entry: snapshot,
                revision,
            });
        }
        Ok(())
    }

    pub async fn enqueue(
        &self,
        user_id: UserId,
        user_name: &str,
    ) -> Result<QueueEntry, QueueServiceError> {
        let mut revision = self.gate.lock().await;
        let entry = self.queue_repo.enqueue(user_id, user_name).await?;
        let snapshot = QueueEntrySnapshot::from(&entry);
        self.publish_queue(&mut revision, |revision| QueueEvent::Enqueued {
            entry: snapshot,
            revision,
        });
        Ok(entry)
    }

    pub async fn peek_next(&self) -> Result<Option<QueueEntry>, QueueServiceError> {
        Ok(self.queue_repo.peek_next().await?)
    }

    pub async fn list_with_revision(
        &self,
        status: Option<QueueStatus>,
        cursor: Option<QueueEntryId>,
        limit: usize,
    ) -> Result<(QueuePage, QueueRevision), QueueServiceError> {
        let revision = self.gate.lock().await;
        let limit = limit.clamp(1, MAX_PAGE_LIMIT);
        let mut entries = self.queue_repo.list(status, cursor, limit + 1).await?;
        let next_cursor = if entries.len() > limit {
            entries.truncate(limit);
            entries.last().map(|e| e.id)
        } else {
            None
        };
        Ok((QueuePage::new(entries, next_cursor), *revision))
    }

    pub async fn list(
        &self,
        status: Option<QueueStatus>,
        cursor: Option<QueueEntryId>,
        limit: usize,
    ) -> Result<QueuePage, QueueServiceError> {
        Ok(self.list_with_revision(status, cursor, limit).await?.0)
    }

    pub async fn get_by_id(
        &self,
        id: QueueEntryId,
    ) -> Result<Option<QueueEntry>, QueueServiceError> {
        Ok(self.queue_repo.get_by_id(id).await?)
    }

    pub async fn count_by_status(&self) -> Result<QueueStats, QueueServiceError> {
        Ok(self.queue_repo.count_by_status().await?)
    }

    pub async fn purge_expired(&self) -> Result<usize, QueueServiceError> {
        let retention = Duration::from_secs(self.settings.read().queue.retention_secs);
        let cutoff = Utc::now()
            .checked_sub_signed(chrono::Duration::seconds(retention.as_secs() as i64))
            .unwrap_or_else(Utc::now);
        let mut revision = self.gate.lock().await;
        let entry_ids = self.queue_repo.purge_completed_cancelled(cutoff).await?;
        if !entry_ids.is_empty() {
            let count = entry_ids.len();
            self.publish_queue(&mut revision, |revision| QueueEvent::Purged {
                entry_ids,
                revision,
            });
            return Ok(count);
        }
        Ok(0)
    }
}

#[cfg(test)]
#[path = "service.test.rs"]
mod tests;
