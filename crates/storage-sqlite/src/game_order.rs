use chrono::{DateTime, NaiveDate, Utc};
use sqlx::SqlitePool;

use crate::{db_opt_uint, db_uint, map_err, parse_db_enum};
use model::error::RepositoryError;
use model::orders::game::{GameOrder, GameOrderId, GameOrderKind, NewGameOrder};
use model::orders::repository::OrderRepository;
use model::user::UserId;

#[non_exhaustive]
pub struct SqliteGameOrderRepository {
    pool: SqlitePool,
}

impl SqliteGameOrderRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct GameOrderRow {
    id: i64,
    title: Option<String>,
    customer_name: String,
    user_id: Option<i64>,
    kind: String,
    source: String,
    status: String,
    completed_at: Option<NaiveDate>,
    comment: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl TryFrom<GameOrderRow> for GameOrder {
    type Error = RepositoryError;

    fn try_from(row: GameOrderRow) -> Result<Self, Self::Error> {
        Ok(Self::new(
            GameOrderId::new(db_uint(row.id, "order id")?),
            row.title,
            row.customer_name,
            db_opt_uint(row.user_id, "order user id")?.map(UserId::new),
            parse_db_enum(&row.kind, "game order kind")?,
            parse_db_enum(&row.source, "order source")?,
            parse_db_enum(&row.status, "order status")?,
            row.completed_at,
            row.comment,
            row.created_at,
            row.updated_at,
        ))
    }
}

impl OrderRepository for SqliteGameOrderRepository {
    type Order = GameOrder;
    type New = NewGameOrder;
    type Id = GameOrderId;
    type Kind = GameOrderKind;

    async fn create(&self, order: NewGameOrder) -> Result<GameOrder, RepositoryError> {
        let now = Utc::now();
        let user_id = order.user_id.map(|id| id.get() as i64);
        let kind: &'static str = (&order.kind).into();
        let source: &'static str = (&order.source).into();
        let status: &'static str = (&order.status).into();
        let row = sqlx::query!(
            "INSERT INTO game_orders (title, customer_name, user_id, kind, source, status, completed_at, comment, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             RETURNING id AS \"id!: i64\"",
            order.title,
            order.customer_name,
            user_id,
            kind,
            source,
            status,
            order.completed_at,
            order.comment,
            now,
            now
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_err)?;
        Ok(GameOrder::new(
            GameOrderId::new(db_uint(row.id, "order id")?),
            order.title,
            order.customer_name,
            order.user_id,
            order.kind,
            order.source,
            order.status,
            order.completed_at,
            order.comment,
            now,
            now,
        ))
    }

    async fn get_by_id(&self, id: GameOrderId) -> Result<Option<GameOrder>, RepositoryError> {
        let row = sqlx::query_as!(
            GameOrderRow,
            "SELECT id AS \"id!: i64\", title, customer_name, user_id AS \"user_id?: i64\", kind, source, status, completed_at AS \"completed_at?: NaiveDate\", comment, created_at AS \"created_at: DateTime<Utc>\", updated_at AS \"updated_at: DateTime<Utc>\"
             FROM game_orders WHERE id = ?",
            id.get()
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_err)?;
        row.map(GameOrder::try_from).transpose()
    }

    async fn list(&self) -> Result<Vec<GameOrder>, RepositoryError> {
        let rows = sqlx::query_as!(
            GameOrderRow,
            "SELECT id AS \"id!: i64\", title, customer_name, user_id AS \"user_id?: i64\", kind, source, status, completed_at AS \"completed_at?: NaiveDate\", comment, created_at AS \"created_at: DateTime<Utc>\", updated_at AS \"updated_at: DateTime<Utc>\"
             FROM game_orders ORDER BY id"
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_err)?;
        rows.into_iter().map(GameOrder::try_from).collect()
    }

    async fn update(&self, order: GameOrder) -> Result<Option<GameOrder>, RepositoryError> {
        let now = Utc::now();
        let user_id = order.user_id.map(|id| id.get() as i64);
        let kind: &'static str = (&order.kind).into();
        let source: &'static str = (&order.source).into();
        let status: &'static str = (&order.status).into();
        let row = sqlx::query!(
            "UPDATE game_orders SET title = ?1, customer_name = ?2, user_id = ?3, kind = ?4, source = ?5, status = ?6, completed_at = ?7, comment = ?8, updated_at = ?9
             WHERE id = ?10
             RETURNING id AS \"id!: i64\"",
            order.title,
            order.customer_name,
            user_id,
            kind,
            source,
            status,
            order.completed_at,
            order.comment,
            now,
            order.id.get()
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_err)?;
        Ok(row.map(|_| {
            GameOrder::new(
                order.id,
                order.title.clone(),
                order.customer_name.clone(),
                order.user_id,
                order.kind,
                order.source,
                order.status,
                order.completed_at,
                order.comment.clone(),
                order.created_at,
                now,
            )
        }))
    }

    async fn delete(&self, id: GameOrderId) -> Result<bool, RepositoryError> {
        let result = sqlx::query!("DELETE FROM game_orders WHERE id = ?", id.get())
            .execute(&self.pool)
            .await
            .map_err(map_err)?;
        Ok(result.rows_affected() > 0)
    }
}
