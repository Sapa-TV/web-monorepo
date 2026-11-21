use chrono::{DateTime, Utc};
use sqlx::SqlitePool;

use crate::{db_opt_uint, db_uint, map_err, parse_db_enum};
use model::error::RepositoryError;
use model::orders::movie::{MovieKind, MovieOrder, MovieOrderId, NewMovieOrder};
use model::orders::repository::OrderRepository;
use model::user::UserId;

#[non_exhaustive]
pub struct SqliteMovieOrderRepository {
    pool: SqlitePool,
}

impl SqliteMovieOrderRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct MovieOrderRow {
    id: i64,
    title: Option<String>,
    customer_name: String,
    user_id: Option<i64>,
    kind: String,
    source: String,
    status: String,
    comment: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl TryFrom<MovieOrderRow> for MovieOrder {
    type Error = RepositoryError;

    fn try_from(row: MovieOrderRow) -> Result<Self, Self::Error> {
        Ok(Self::new(
            MovieOrderId::new(db_uint(row.id, "order id")?),
            row.title,
            row.customer_name,
            db_opt_uint(row.user_id, "order user id")?.map(UserId::new),
            parse_db_enum(&row.kind, "movie kind")?,
            parse_db_enum(&row.source, "order source")?,
            parse_db_enum(&row.status, "order status")?,
            row.comment,
            row.created_at,
            row.updated_at,
        ))
    }
}

impl OrderRepository for SqliteMovieOrderRepository {
    type Order = MovieOrder;
    type New = NewMovieOrder;
    type Id = MovieOrderId;
    type Kind = MovieKind;

    async fn create(&self, order: NewMovieOrder) -> Result<MovieOrder, RepositoryError> {
        let now = Utc::now();
        let user_id = order.user_id.map(|id| id.get() as i64);
        let kind: &'static str = (&order.kind).into();
        let source: &'static str = (&order.source).into();
        let status: &'static str = (&order.status).into();
        let row = sqlx::query!(
            "INSERT INTO movie_orders (title, customer_name, user_id, kind, source, status, comment, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
             RETURNING id AS \"id!: i64\"",
            order.title,
            order.customer_name,
            user_id,
            kind,
            source,
            status,
            order.comment,
            now,
            now
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_err)?;
        Ok(MovieOrder::new(
            MovieOrderId::new(db_uint(row.id, "order id")?),
            order.title,
            order.customer_name,
            order.user_id,
            order.kind,
            order.source,
            order.status,
            order.comment,
            now,
            now,
        ))
    }

    async fn get_by_id(&self, id: MovieOrderId) -> Result<Option<MovieOrder>, RepositoryError> {
        let row = sqlx::query_as!(
            MovieOrderRow,
            "SELECT id AS \"id!: i64\", title, customer_name, user_id AS \"user_id?: i64\", kind, source, status, comment, created_at AS \"created_at: DateTime<Utc>\", updated_at AS \"updated_at: DateTime<Utc>\"
             FROM movie_orders WHERE id = ?",
            id.get()
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_err)?;
        row.map(MovieOrder::try_from).transpose()
    }

    async fn list(&self) -> Result<Vec<MovieOrder>, RepositoryError> {
        let rows = sqlx::query_as!(
            MovieOrderRow,
            "SELECT id AS \"id!: i64\", title, customer_name, user_id AS \"user_id?: i64\", kind, source, status, comment, created_at AS \"created_at: DateTime<Utc>\", updated_at AS \"updated_at: DateTime<Utc>\"
             FROM movie_orders ORDER BY id"
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_err)?;
        rows.into_iter().map(MovieOrder::try_from).collect()
    }

    async fn update(&self, order: MovieOrder) -> Result<Option<MovieOrder>, RepositoryError> {
        let now = Utc::now();
        let user_id = order.user_id.map(|id| id.get() as i64);
        let kind: &'static str = (&order.kind).into();
        let source: &'static str = (&order.source).into();
        let status: &'static str = (&order.status).into();
        let row = sqlx::query!(
            "UPDATE movie_orders SET title = ?1, customer_name = ?2, user_id = ?3, kind = ?4, source = ?5, status = ?6, comment = ?7, updated_at = ?8
             WHERE id = ?9
             RETURNING id AS \"id!: i64\"",
            order.title,
            order.customer_name,
            user_id,
            kind,
            source,
            status,
            order.comment,
            now,
            order.id.get()
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_err)?;
        Ok(row.map(|_| {
            MovieOrder::new(
                order.id,
                order.title.clone(),
                order.customer_name.clone(),
                order.user_id,
                order.kind,
                order.source,
                order.status,
                order.comment.clone(),
                order.created_at,
                now,
            )
        }))
    }

    async fn delete(&self, id: MovieOrderId) -> Result<bool, RepositoryError> {
        let result = sqlx::query!("DELETE FROM movie_orders WHERE id = ?", id.get())
            .execute(&self.pool)
            .await
            .map_err(map_err)?;
        Ok(result.rows_affected() > 0)
    }
}
