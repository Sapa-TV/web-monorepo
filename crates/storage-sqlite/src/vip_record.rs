use chrono::{DateTime, NaiveDate, Utc};
use sqlx::SqlitePool;

use crate::{db_opt_uint, db_uint, map_err, parse_db_enum};
use model::error::RepositoryError;
use model::orders::repository::VipRecordRepository;
use model::orders::vip::{NewVipRecord, VipRecord, VipRecordId, VipStatus};
use model::user::UserId;

#[non_exhaustive]
pub struct SqliteVipRecordRepository {
    pool: SqlitePool,
}

impl SqliteVipRecordRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct VipRecordRow {
    id: i64,
    customer_name: String,
    user_id: Option<i64>,
    kind: String,
    roulette_date: NaiveDate,
    end_date: NaiveDate,
    status: String,
    note: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl TryFrom<VipRecordRow> for VipRecord {
    type Error = RepositoryError;

    fn try_from(row: VipRecordRow) -> Result<Self, Self::Error> {
        Ok(Self::new(
            VipRecordId::new(db_uint(row.id, "vip record id")?),
            row.customer_name,
            db_opt_uint(row.user_id, "vip record user id")?.map(UserId::new),
            parse_db_enum(&row.kind, "vip kind")?,
            row.roulette_date,
            row.end_date,
            parse_db_enum(&row.status, "vip status")?,
            row.note,
            row.created_at,
            row.updated_at,
        ))
    }
}

impl VipRecordRepository for SqliteVipRecordRepository {
    async fn create(
        &self,
        record: NewVipRecord,
        end_date: NaiveDate,
    ) -> Result<VipRecord, RepositoryError> {
        let now = Utc::now();
        let user_id = record.user_id.map(|id| id.get() as i64);
        let kind: &'static str = (&record.kind).into();
        let status: &'static str = (&VipStatus::Active).into();
        let row = sqlx::query!(
            "INSERT INTO vip_records (customer_name, user_id, kind, roulette_date, end_date, status, note, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
             RETURNING id AS \"id!: i64\"",
            record.customer_name,
            user_id,
            kind,
            record.roulette_date,
            end_date,
            status,
            record.note,
            now,
            now
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_err)?;
        Ok(VipRecord::new(
            VipRecordId::new(db_uint(row.id, "vip record id")?),
            record.customer_name,
            record.user_id,
            record.kind,
            record.roulette_date,
            end_date,
            VipStatus::Active,
            record.note,
            now,
            now,
        ))
    }

    async fn get_by_id(&self, id: VipRecordId) -> Result<Option<VipRecord>, RepositoryError> {
        let row = sqlx::query_as!(
            VipRecordRow,
            "SELECT id AS \"id!: i64\", customer_name, user_id AS \"user_id?: i64\", kind, roulette_date AS \"roulette_date: NaiveDate\", end_date AS \"end_date: NaiveDate\", status, note, created_at AS \"created_at: DateTime<Utc>\", updated_at AS \"updated_at: DateTime<Utc>\"
             FROM vip_records WHERE id = ?",
            id.get()
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_err)?;
        row.map(VipRecord::try_from).transpose()
    }

    async fn list(&self) -> Result<Vec<VipRecord>, RepositoryError> {
        let rows = sqlx::query_as!(
            VipRecordRow,
            "SELECT id AS \"id!: i64\", customer_name, user_id AS \"user_id?: i64\", kind, roulette_date AS \"roulette_date: NaiveDate\", end_date AS \"end_date: NaiveDate\", status, note, created_at AS \"created_at: DateTime<Utc>\", updated_at AS \"updated_at: DateTime<Utc>\"
             FROM vip_records ORDER BY id"
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_err)?;
        rows.into_iter().map(VipRecord::try_from).collect()
    }

    async fn update(&self, record: VipRecord) -> Result<Option<VipRecord>, RepositoryError> {
        let now = Utc::now();
        let user_id = record.user_id.map(|id| id.get() as i64);
        let kind: &'static str = (&record.kind).into();
        let status: &'static str = (&record.status).into();
        let row = sqlx::query!(
            "UPDATE vip_records SET customer_name = ?1, user_id = ?2, kind = ?3, roulette_date = ?4, end_date = ?5, status = ?6, note = ?7, updated_at = ?8
             WHERE id = ?9
             RETURNING id AS \"id!: i64\"",
            record.customer_name,
            user_id,
            kind,
            record.roulette_date,
            record.end_date,
            status,
            record.note,
            now,
            record.id.get()
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_err)?;
        Ok(row.map(|_| {
            VipRecord::new(
                record.id,
                record.customer_name.clone(),
                record.user_id,
                record.kind,
                record.roulette_date,
                record.end_date,
                record.status,
                record.note.clone(),
                record.created_at,
                now,
            )
        }))
    }

    async fn delete(&self, id: VipRecordId) -> Result<bool, RepositoryError> {
        let result = sqlx::query!("DELETE FROM vip_records WHERE id = ?", id.get())
            .execute(&self.pool)
            .await
            .map_err(map_err)?;
        Ok(result.rows_affected() > 0)
    }
}
