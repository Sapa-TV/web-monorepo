use chrono::{DateTime, Utc};
use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, SqlitePool};

use crate::{db_opt_uint, db_uint, map_err, parse_db_enum};
use model::error::RepositoryError;
use model::platform::PlatformId;
use model::queue::entry::{QueueEntry, QueueEntryId, QueueStats, QueueStatus};
use model::queue::repository::{DequeueOutcome, QueueRepository, StatusUpdateOutcome};
use model::roulette::slot::RouletteSlotId;
use model::user::UserId;

#[non_exhaustive]
pub struct SqliteQueueRepository {
    pool: SqlitePool,
}

impl SqliteQueueRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn status_to_db(status: QueueStatus) -> &'static str {
    <&'static str>::from(&status)
}

#[derive(sqlx::FromRow)]
struct EntryRow {
    id: i64,
    user_id: i64,
    user_name: String,
    status: String,
    result_slot_id: Option<i64>,
    platform_id: Option<i64>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl TryFrom<EntryRow> for QueueEntry {
    type Error = RepositoryError;

    fn try_from(row: EntryRow) -> Result<Self, Self::Error> {
        Ok(Self::new(
            QueueEntryId::new(db_uint(row.id, "queue entry id")?),
            UserId::new(db_uint(row.user_id, "queue entry user id")?),
            row.user_name,
            parse_db_enum(&row.status, "queue status")?,
            db_opt_uint(row.result_slot_id, "queue result slot id")?.map(RouletteSlotId::new),
            row.created_at,
            row.updated_at,
        )
        .with_platform(
            db_opt_uint(row.platform_id, "queue entry platform id")?.map(PlatformId::new),
        ))
    }
}

fn row_to_entry(row: SqliteRow) -> Result<QueueEntry, sqlx::Error> {
    QueueEntry::try_from(EntryRow::from_row(&row)?)
        .map_err(|e| sqlx::Error::Configuration(Box::new(e)))
}

impl QueueRepository for SqliteQueueRepository {
    async fn enqueue(
        &self,
        user_id: UserId,
        user_name: &str,
    ) -> Result<QueueEntry, RepositoryError> {
        let now = Utc::now();
        let row = sqlx::query!(
            "INSERT INTO queue_entries (user_id, user_name, status, created_at, updated_at)
             VALUES (?, ?, 'pending', ?, ?)
             RETURNING id AS \"id!: i64\"",
            user_id.get(),
            user_name,
            now,
            now
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_err)?;
        Ok(QueueEntry::new(
            QueueEntryId::new(db_uint(row.id, "queue entry id")?),
            user_id,
            user_name,
            QueueStatus::Pending,
            None,
            now,
            now,
        ))
    }

    /// Invariant (shared with the in-memory implementation): entries in
    /// Error are preferred over Pending, both by ascending id.
    async fn peek_next(&self) -> Result<Option<QueueEntry>, RepositoryError> {
        let row = sqlx::query_as!(
            EntryRow,
            r#"SELECT id AS "id!: i64", user_id AS "user_id!: i64", user_name, status, result_slot_id, created_at AS "created_at: DateTime<Utc>", updated_at AS "updated_at: DateTime<Utc>",
                   (SELECT up.platform_id FROM user_platforms up WHERE up.user_id = queue_entries.user_id ORDER BY up.platform_id LIMIT 1) AS platform_id
               FROM queue_entries
               WHERE status IN ('error', 'pending')
               ORDER BY CASE status WHEN 'error' THEN 0 ELSE 1 END, id
               LIMIT 1"#
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_err)?;
        match row {
            Some(row) => Ok(Some(QueueEntry::try_from(row)?)),
            None => Ok(None),
        }
    }

    /// Atomic single-statement dequeue: SQLite serializes writers, so the
    /// "no Spinning" guard inside the subquery cannot race.
    async fn dequeue_next_with_slot(
        &self,
        slot_id: RouletteSlotId,
    ) -> Result<DequeueOutcome, RepositoryError> {
        let picked = sqlx::query_as!(
            EntryRow,
            r#"UPDATE queue_entries
               SET status = 'spinning', result_slot_id = ?1, updated_at = ?2
               WHERE id = (
                   SELECT id FROM queue_entries
                   WHERE status IN ('error', 'pending')
                     AND NOT EXISTS (SELECT 1 FROM queue_entries WHERE status = 'spinning')
                   ORDER BY CASE status WHEN 'error' THEN 0 ELSE 1 END, id
                   LIMIT 1
               )
               RETURNING id AS "id!: i64", user_id AS "user_id!: i64", user_name, status, result_slot_id, created_at AS "created_at: DateTime<Utc>", updated_at AS "updated_at: DateTime<Utc>",
                   (SELECT up.platform_id FROM user_platforms up WHERE up.user_id = queue_entries.user_id ORDER BY up.platform_id LIMIT 1) AS platform_id"#,
            slot_id.get(),
            Utc::now()
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_err)?;
        if let Some(row) = picked {
            return Ok(DequeueOutcome::Picked(QueueEntry::try_from(row)?));
        }

        let spinning_exists = sqlx::query!(
            r#"SELECT EXISTS(SELECT 1 FROM queue_entries WHERE status = 'spinning') AS "exists!: bool""#
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_err)?;

        if spinning_exists.r#exists {
            Ok(DequeueOutcome::AlreadyActive)
        } else {
            Ok(DequeueOutcome::Empty)
        }
    }

    async fn list(
        &self,
        status: Option<QueueStatus>,
        cursor: Option<QueueEntryId>,
        limit: usize,
    ) -> Result<Vec<QueueEntry>, RepositoryError> {
        let rows = sqlx::query(
            "SELECT id, user_id, user_name, status, result_slot_id, created_at, updated_at,
                    (SELECT up.platform_id FROM user_platforms up WHERE up.user_id = queue_entries.user_id ORDER BY up.platform_id LIMIT 1) AS platform_id
             FROM queue_entries
             WHERE (?1 IS NULL OR id > ?1) AND (?2 IS NULL OR status = ?2)
             ORDER BY id ASC LIMIT ?3",
        )
        .bind(cursor.map(|c| c.get() as i64))
        .bind(status.map(status_to_db))
        .bind(limit as i64)
        .try_map(row_to_entry)
        .fetch_all(&self.pool)
        .await
        .map_err(map_err)?;
        Ok(rows)
    }

    async fn get_by_id(&self, id: QueueEntryId) -> Result<Option<QueueEntry>, RepositoryError> {
        let row = sqlx::query_as!(
            EntryRow,
            r#"SELECT id AS "id!: i64", user_id AS "user_id!: i64", user_name, status, result_slot_id, created_at AS "created_at: DateTime<Utc>", updated_at AS "updated_at: DateTime<Utc>",
                   (SELECT up.platform_id FROM user_platforms up WHERE up.user_id = queue_entries.user_id ORDER BY up.platform_id LIMIT 1) AS platform_id
               FROM queue_entries WHERE id = ?"#,
            id.get()
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_err)?;
        match row {
            Some(row) => Ok(Some(QueueEntry::try_from(row)?)),
            None => Ok(None),
        }
    }

    async fn update_status_if(
        &self,
        id: QueueEntryId,
        expected: QueueStatus,
        status: QueueStatus,
    ) -> Result<StatusUpdateOutcome, RepositoryError> {
        let now = Utc::now();
        let result = sqlx::query!(
            "UPDATE queue_entries SET status = ?1, updated_at = ?2 WHERE id = ?3 AND status = ?4",
            status_to_db(status),
            now,
            id.get(),
            status_to_db(expected)
        )
        .execute(&self.pool)
        .await
        .map_err(map_err)?;
        if result.rows_affected() == 0 {
            let exists = sqlx::query!(
                r#"SELECT EXISTS(SELECT 1 FROM queue_entries WHERE id = ?) AS "exists!: bool""#,
                id.get()
            )
            .fetch_one(&self.pool)
            .await
            .map_err(map_err)?;
            return Ok(if exists.r#exists {
                StatusUpdateOutcome::StatusMismatch
            } else {
                StatusUpdateOutcome::NotFound
            });
        }
        match self.get_by_id(id).await? {
            Some(entry) => Ok(StatusUpdateOutcome::Updated(entry)),
            None => Err(RepositoryError::Database(
                "entry vanished after update".into(),
            )),
        }
    }

    async fn count_by_status(&self) -> Result<QueueStats, RepositoryError> {
        let rows = sqlx::query!(
            r#"SELECT status, COUNT(*) AS "count!: i64" FROM queue_entries GROUP BY status"#
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_err)?;
        let mut stats = QueueStats::new(0, 0, 0, 0, 0);
        for row in rows {
            let count = db_uint(row.count, "queue count")?;
            let status = parse_db_enum::<QueueStatus>(&row.status, "queue status")?;
            stats.set(status, count);
        }
        Ok(stats)
    }

    async fn mark_timed_out(
        &self,
        cutoff: DateTime<Utc>,
    ) -> Result<Vec<QueueEntry>, RepositoryError> {
        let rows = sqlx::query_as!(
            EntryRow,
            r#"UPDATE queue_entries SET status = 'error', updated_at = ?1
               WHERE status = 'spinning' AND updated_at < ?2
               RETURNING id AS "id!: i64", user_id AS "user_id!: i64", user_name, status, result_slot_id, created_at AS "created_at: DateTime<Utc>", updated_at AS "updated_at: DateTime<Utc>",
                   CAST(NULL AS INTEGER) AS platform_id"#,
            Utc::now(),
            cutoff
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_err)?;
        rows.into_iter().map(QueueEntry::try_from).collect()
    }

    async fn purge_completed_cancelled(
        &self,
        cutoff: DateTime<Utc>,
    ) -> Result<Vec<QueueEntryId>, RepositoryError> {
        let rows = sqlx::query!(
            "DELETE FROM queue_entries
             WHERE status IN ('completed', 'cancelled') AND updated_at < ?
             RETURNING id AS \"id!: i64\"",
            cutoff
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_err)?;
        rows.into_iter()
            .map(|row| Ok(QueueEntryId::new(db_uint(row.id, "queue entry id")?)))
            .collect()
    }
}

#[cfg(test)]
#[path = "queue.test.rs"]
mod tests;
