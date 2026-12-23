use chrono::Utc;
use model::queue::entry::{QueueEntry, QueueEntryId, QueueStatus};
use model::user::UserId;

use crate::events::{QueueEntrySnapshot, QueueEvent, QueueRevision};

fn entry(status: QueueStatus) -> QueueEntry {
    QueueEntry::new(
        QueueEntryId::new(7),
        UserId::new(1),
        "viewer",
        status,
        None,
        Utc::now(),
        Utc::now(),
    )
}

#[test]
fn snapshot_keeps_entry_facts_without_status() {
    let snapshot = QueueEntrySnapshot::from(&entry(QueueStatus::Pending));

    assert_eq!(snapshot.id, QueueEntryId::new(7));
    assert_eq!(snapshot.user_name, "viewer");
    assert_eq!(snapshot.result_slot_id, None);
}

#[test]
fn queue_event_revision_is_the_one_carried_by_the_variant() {
    let event = QueueEvent::Enqueued {
        entry: QueueEntrySnapshot::from(&entry(QueueStatus::Pending)),
        revision: QueueRevision::new(12),
    };

    assert_eq!(event.revision(), QueueRevision::new(12));
}
