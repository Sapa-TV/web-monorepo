use chrono::{DateTime, Utc};
use sqlx::SqlitePool;

use crate::{conflict_on_unique, db_uint, map_err};
use model::error::RepositoryError;
use model::platform::PlatformId;
use model::user::repository::UserRepository;
use model::user::{User, UserId, UserPlatform, UserPlatformId};

#[non_exhaustive]
pub struct SqliteUserRepository {
    pool: SqlitePool,
}

impl SqliteUserRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

impl UserRepository for SqliteUserRepository {
    async fn create(&self, display_name: &str) -> Result<User, RepositoryError> {
        let now = Utc::now();
        let row = sqlx::query!(
            "INSERT INTO users (display_name, created_at, updated_at) VALUES (?, ?, ?)
             RETURNING id AS \"id!: i64\"",
            display_name,
            now,
            now
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_err)?;
        Ok(User::new(
            UserId::new(db_uint(row.id, "user id")?),
            display_name.to_string(),
            now,
            now,
        ))
    }

    async fn find_by_platform(
        &self,
        platform_id: PlatformId,
        platform_user_id: &str,
    ) -> Result<Option<User>, RepositoryError> {
        let row = sqlx::query!(
            r#"SELECT u.id AS "id!: i64", u.display_name,
                      u.created_at AS "created_at: DateTime<Utc>",
                      u.updated_at AS "updated_at: DateTime<Utc>"
               FROM users u
               JOIN user_platforms up ON up.user_id = u.id
               WHERE up.platform_id = ? AND up.platform_user_id = ?"#,
            platform_id.get(),
            platform_user_id
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_err)?;
        row.map(|row| {
            Ok(User::new(
                UserId::new(db_uint(row.id, "user id")?),
                row.display_name,
                row.created_at,
                row.updated_at,
            ))
        })
        .transpose()
    }

    async fn get_by_id(&self, id: UserId) -> Result<Option<User>, RepositoryError> {
        let row = sqlx::query!(
            r#"SELECT id AS "id!: i64", display_name,
                      created_at AS "created_at: DateTime<Utc>",
                      updated_at AS "updated_at: DateTime<Utc>"
               FROM users WHERE id = ?"#,
            id.get()
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_err)?;
        row.map(|row| {
            Ok(User::new(
                UserId::new(db_uint(row.id, "user id")?),
                row.display_name,
                row.created_at,
                row.updated_at,
            ))
        })
        .transpose()
    }

    async fn get_platforms(&self, user_id: UserId) -> Result<Vec<UserPlatform>, RepositoryError> {
        let rows = sqlx::query!(
            r#"SELECT id AS "id!: i64", user_id AS "user_id!: i64",
                      platform_id AS "platform_id!: i64",
                      platform_user_id, platform_username
               FROM user_platforms WHERE user_id = ? ORDER BY id"#,
            user_id.get()
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_err)?;
        rows.into_iter()
            .map(|row| {
                Ok(UserPlatform::new(
                    UserPlatformId::new(db_uint(row.id, "platform link id")?),
                    UserId::new(db_uint(row.user_id, "user id")?),
                    PlatformId::new(db_uint(row.platform_id, "platform id")?),
                    row.platform_user_id,
                    row.platform_username,
                ))
            })
            .collect()
    }

    async fn link_platform(
        &self,
        user_id: UserId,
        platform_id: PlatformId,
        platform_user_id: &str,
        platform_username: &str,
    ) -> Result<UserPlatform, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(map_err)?;
        let link = sqlx::query!(
            "INSERT INTO user_platforms (user_id, platform_id, platform_user_id, platform_username)
             VALUES (?, ?, ?, ?)
             RETURNING id AS \"id!: i64\"",
            user_id.get(),
            platform_id.get(),
            platform_user_id,
            platform_username
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| conflict_on_unique(e, "platform_user_id already linked to another user"))?;
        sqlx::query!(
            "UPDATE users SET updated_at = ?1 WHERE id = ?2",
            Utc::now(),
            user_id.get()
        )
        .execute(&mut *tx)
        .await
        .map_err(map_err)?;
        tx.commit().await.map_err(map_err)?;
        Ok(UserPlatform::new(
            UserPlatformId::new(db_uint(link.id, "platform link id")?),
            user_id,
            platform_id,
            platform_user_id.to_string(),
            platform_username.to_string(),
        ))
    }

    async fn update_display_name(
        &self,
        user_id: UserId,
        display_name: &str,
    ) -> Result<Option<User>, RepositoryError> {
        let row = sqlx::query!(
            r#"UPDATE users SET display_name = ?1, updated_at = ?2 WHERE id = ?3
               RETURNING id AS "id!: i64", display_name,
                         created_at AS "created_at: DateTime<Utc>",
                         updated_at AS "updated_at: DateTime<Utc>""#,
            display_name,
            Utc::now(),
            user_id.get()
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_err)?;
        row.map(|row| {
            Ok(User::new(
                UserId::new(db_uint(row.id, "user id")?),
                row.display_name,
                row.created_at,
                row.updated_at,
            ))
        })
        .transpose()
    }

    async fn update_platform_username(
        &self,
        user_id: UserId,
        platform_id: PlatformId,
        platform_username: &str,
    ) -> Result<Option<UserPlatform>, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(map_err)?;
        let link = sqlx::query!(
            r#"UPDATE user_platforms SET platform_username = ?1
               WHERE user_id = ?2 AND platform_id = ?3
               RETURNING id AS "id!: i64", user_id AS "user_id!: i64",
                         platform_id AS "platform_id!: i64", platform_user_id"#,
            platform_username,
            user_id.get(),
            platform_id.get()
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_err)?;
        let Some(link) = link else {
            return Ok(None);
        };
        sqlx::query!(
            "UPDATE users SET updated_at = ?1 WHERE id = ?2",
            Utc::now(),
            user_id.get()
        )
        .execute(&mut *tx)
        .await
        .map_err(map_err)?;
        tx.commit().await.map_err(map_err)?;
        Ok(Some(UserPlatform::new(
            UserPlatformId::new(db_uint(link.id, "platform link id")?),
            UserId::new(db_uint(link.user_id, "user id")?),
            PlatformId::new(db_uint(link.platform_id, "platform id")?),
            link.platform_user_id,
            platform_username.to_string(),
        )))
    }

    async fn delete_platform(
        &self,
        user_id: UserId,
        platform_id: PlatformId,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(map_err)?;
        let result = sqlx::query!(
            "DELETE FROM user_platforms WHERE user_id = ? AND platform_id = ?",
            user_id.get(),
            platform_id.get()
        )
        .execute(&mut *tx)
        .await
        .map_err(map_err)?;
        if result.rows_affected() == 0 {
            return Ok(false);
        }
        sqlx::query!(
            "UPDATE users SET updated_at = ?1 WHERE id = ?2",
            Utc::now(),
            user_id.get()
        )
        .execute(&mut *tx)
        .await
        .map_err(map_err)?;
        tx.commit().await.map_err(map_err)?;
        Ok(true)
    }

    async fn delete_user(&self, id: UserId) -> Result<bool, RepositoryError> {
        let result = sqlx::query!("DELETE FROM users WHERE id = ?", id.get())
            .execute(&self.pool)
            .await
            .map_err(map_err)?;
        Ok(result.rows_affected() > 0)
    }

    async fn purge_empty_guests(&self, before: DateTime<Utc>) -> Result<usize, RepositoryError> {
        let result = sqlx::query!(
            r#"DELETE FROM users
               WHERE created_at < ?
                 AND NOT EXISTS (SELECT 1 FROM user_platforms WHERE user_id = users.id)
                 AND NOT EXISTS (SELECT 1 FROM sessions WHERE user_id = users.id)
                 AND NOT EXISTS (SELECT 1 FROM push_subscriptions WHERE user_id = users.id)
                 AND NOT EXISTS (SELECT 1 FROM queue_entries WHERE user_id = users.id)
                 AND NOT EXISTS (SELECT 1 FROM game_orders WHERE user_id = users.id)
                 AND NOT EXISTS (SELECT 1 FROM movie_orders WHERE user_id = users.id)
                 AND NOT EXISTS (SELECT 1 FROM vip_records WHERE user_id = users.id)"#,
            before
        )
        .execute(&self.pool)
        .await
        .map_err(map_err)?;
        Ok(result.rows_affected() as usize)
    }

    async fn merge_users(&self, source: UserId, target: UserId) -> Result<(), RepositoryError> {
        if source == target {
            return Ok(());
        }
        let mut tx = self.pool.begin().await.map_err(map_err)?;
        let target_exists = sqlx::query!("SELECT id FROM users WHERE id = ?", target.get())
            .fetch_optional(&mut *tx)
            .await
            .map_err(map_err)?;
        if target_exists.is_none() {
            return Err(RepositoryError::Database(
                "target user not found".to_string(),
            ));
        }
        for query in [
            "UPDATE user_platforms SET user_id = ? WHERE user_id = ?",
            "UPDATE push_subscriptions SET user_id = ? WHERE user_id = ?",
            "UPDATE queue_entries SET user_id = ? WHERE user_id = ?",
            "UPDATE game_orders SET user_id = ? WHERE user_id = ?",
            "UPDATE movie_orders SET user_id = ? WHERE user_id = ?",
            "UPDATE vip_records SET user_id = ? WHERE user_id = ?",
        ] {
            sqlx::query(query)
                .bind(target.get())
                .bind(source.get())
                .execute(&mut *tx)
                .await
                .map_err(map_err)?;
        }
        sqlx::query!("DELETE FROM users WHERE id = ?", source.get())
            .execute(&mut *tx)
            .await
            .map_err(map_err)?;
        tx.commit().await.map_err(map_err)?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "user.test.rs"]
mod tests;
