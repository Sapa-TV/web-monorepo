use sqlx::SqlitePool;

use crate::{db_uint, map_err};
use model::error::RepositoryError;
use model::platform::{Platform, PlatformId, PlatformRepository};

#[non_exhaustive]
pub struct SqlitePlatformRepository {
    pool: SqlitePool,
}

impl SqlitePlatformRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

impl PlatformRepository for SqlitePlatformRepository {
    async fn find_by_name(&self, name: &str) -> Result<Option<Platform>, RepositoryError> {
        let row = sqlx::query!("SELECT id, name FROM platforms WHERE name = ?", name)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_err)?;
        row.map(|row| {
            Ok(Platform::new(
                PlatformId::new(db_uint(row.id, "platform id")?),
                row.name,
            ))
        })
        .transpose()
    }

    async fn load_all(&self) -> Result<Vec<Platform>, RepositoryError> {
        let rows = sqlx::query!("SELECT id, name FROM platforms ORDER BY id")
            .fetch_all(&self.pool)
            .await
            .map_err(map_err)?;
        rows.into_iter()
            .map(|row| {
                Ok(Platform::new(
                    PlatformId::new(db_uint(row.id, "platform id")?),
                    row.name,
                ))
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "platform.test.rs"]
mod tests;
