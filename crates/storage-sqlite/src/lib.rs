use std::time::Duration;

#[cfg(any(test, feature = "test-support"))]
use std::path::{Path, PathBuf};

use sqlx::migrate::{MigrateError, Migrator};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Error, SqlitePool};

#[cfg(any(test, feature = "test-support"))]
use tokio::fs;

use model::consts::sqlite;
use model::error::RepositoryError;

pub mod action;
pub mod admin;
pub mod config;
pub mod game_order;
pub mod movie_order;
pub mod platform;
pub mod platform_credential;
pub mod push;
pub mod queue;
pub mod rarity;
pub mod roulette_slot;
mod row;
pub mod rule;
pub mod session;
pub mod user;
pub mod vip_record;

pub(crate) use row::{db_opt_uint, db_uint, parse_db_enum, parse_db_json};

pub async fn connect_from_env() -> Result<SqlitePool, RepositoryError> {
    use std::env;

    let url = match env::var("DATABASE_URL") {
        Ok(url) => url,
        Err(_) => sqlite::DEFAULT_DATABASE_URL.into(),
    };
    connect_url(&url).await
}

pub async fn connect_url(url: &str) -> Result<SqlitePool, RepositoryError> {
    let options: SqliteConnectOptions = url
        .parse()
        .map_err(|e| RepositoryError::Database(format!("invalid sqlite url: {e}")))?;
    open(with_pragmas(options)).await
}

#[cfg(any(test, feature = "test-support"))]
pub(crate) async fn connect_path(path: &Path) -> Result<SqlitePool, RepositoryError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .await
            .map_err(|e| RepositoryError::Database(format!("failed to create db dir: {e}")))?;
    }
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true);
    open(with_pragmas(options)).await
}

fn with_pragmas(options: SqliteConnectOptions) -> SqliteConnectOptions {
    options
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5))
}

async fn open(options: SqliteConnectOptions) -> Result<SqlitePool, RepositoryError> {
    let pool = SqlitePoolOptions::new()
        .connect_with(options)
        .await
        .map_err(map_err)?;
    run_migrations(&pool).await?;
    Ok(pool)
}

async fn run_migrations(pool: &SqlitePool) -> Result<(), RepositoryError> {
    static MIGRATOR: Migrator = sqlx::migrate!();
    MIGRATOR.run(pool).await.map_err(|e| match e {
        MigrateError::Execute(inner) => map_err(inner),
        other => RepositoryError::Database(other.to_string()),
    })
}

pub(crate) fn map_err(e: Error) -> RepositoryError {
    RepositoryError::Database(e.to_string())
}

pub(crate) fn conflict_on_unique(e: Error, message: &str) -> RepositoryError {
    match &e {
        Error::Database(db) if db.is_unique_violation() => {
            RepositoryError::Conflict(message.to_string())
        }
        _ => map_err(e),
    }
}

#[cfg(any(test, feature = "test-support"))]
pub async fn reset_roulette_seed_data(pool: &SqlitePool) -> Result<(), Error> {
    sqlx::query("DELETE FROM roulette_slots")
        .execute(pool)
        .await?;
    sqlx::query("DELETE FROM rarities").execute(pool).await?;
    Ok(())
}

#[cfg(any(test, feature = "test-support"))]
pub async fn test_pool() -> (SqlitePool, PathBuf) {
    use std::env;

    let path = env::temp_dir().join(format!("sapa-test-{}.db", uuid::Uuid::now_v7().simple()));
    let pool = connect_path(&path)
        .await
        .unwrap_or_else(|e| panic!("failed to open test db: {e}"));
    (pool, path)
}
