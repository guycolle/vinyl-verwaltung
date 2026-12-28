//! SQLite connection pool and migrations.

use std::{path::Path, time::Duration};

use sqlx::{
    SqlitePool,
    migrate::Migrator,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};

pub const DATABASE_FILE: &str = "vinyl.db";

static MIGRATOR: Migrator = sqlx::migrate!();

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("cannot open the database: {0}")]
    Open(#[from] sqlx::Error),
    #[error("cannot migrate the database: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
}

/// Opens the database in `data_dir`, creates it if needed and applies pending migrations.
pub async fn open(data_dir: &Path) -> Result<SqlitePool, DbError> {
    let options = SqliteConnectOptions::new()
        .filename(data_dir.join(DATABASE_FILE))
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        // Safe in WAL mode: a power cut can lose the last commits but not corrupt the file.
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(10));

    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await?;
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

/// An empty database that disappears with the pool.
pub async fn open_in_memory() -> Result<SqlitePool, DbError> {
    // One connection, because every connection has its own database in memory.
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect("sqlite::memory:")
        .await?;
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

/// Fails if the database cannot answer a query.
pub async fn ping(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT 1").execute(pool).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use sqlx::{AssertSqlSafe, Row};
    use tempfile::TempDir;

    use super::*;

    async fn database() -> (TempDir, SqlitePool) {
        let dir = tempfile::tempdir().unwrap();
        let pool = open(dir.path()).await.unwrap();
        (dir, pool)
    }

    async fn run(pool: &SqlitePool, sql: &str) -> Result<(), sqlx::Error> {
        sqlx::query(AssertSqlSafe(sql.to_owned()))
            .execute(pool)
            .await?;
        Ok(())
    }

    async fn seed(pool: &SqlitePool) {
        run(pool, "INSERT INTO users (id, entra_oid, email, display_name) VALUES (1, 'oid', 'a@example.com', 'A')").await.unwrap();
        run(
            pool,
            "INSERT INTO releases (id, artist, title) VALUES (1, 'Artist', 'Title')",
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn creates_all_tables_of_the_data_model() {
        let (_dir, pool) = database().await;
        let tables: Vec<String> = sqlx::query(
            "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE '\\_sqlx%' ESCAPE '\\' AND name NOT LIKE 'sqlite%' ORDER BY name",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
        .iter()
        .map(|row| row.get(0))
        .collect();
        assert_eq!(
            tables,
            [
                "ai_usage",
                "api_cache",
                "collection_items",
                "releases",
                "tracks",
                "users",
                "wishlist_items"
            ]
        );
    }

    #[tokio::test]
    async fn enables_wal_and_foreign_keys() {
        let (_dir, pool) = database().await;
        let journal: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(&pool)
            .await
            .unwrap();
        let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!((journal.as_str(), foreign_keys), ("wal", 1));
    }

    #[tokio::test]
    async fn keeps_data_when_opened_again() {
        let (dir, pool) = database().await;
        seed(&pool).await;
        pool.close().await;
        let pool = open(dir.path()).await.unwrap();
        let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(users, 1);
    }

    #[tokio::test]
    async fn accepts_valid_collection_items() {
        let (_dir, pool) = database().await;
        seed(&pool).await;
        for values in [
            "NULL, NULL, 'CHF', NULL",
            "'2024-02-29', 3490, 'CHF', 'VG+'",
            "'2026-12-28', 0, 'EUR', 'M'",
        ] {
            run(&pool, &format!("INSERT INTO collection_items (user_id, release_id, purchase_date, price_cents, currency, media_condition) VALUES (1, 1, {values})"))
                .await
                .unwrap_or_else(|error| panic!("{values}: {error}"));
        }
    }

    #[tokio::test]
    async fn rejects_invalid_rows() {
        let (_dir, pool) = database().await;
        seed(&pool).await;
        for sql in [
            "INSERT INTO collection_items (user_id, release_id, purchase_date) VALUES (1, 1, '2026-02-30')",
            "INSERT INTO collection_items (user_id, release_id, purchase_date) VALUES (1, 1, '28.12.2026')",
            "INSERT INTO collection_items (user_id, release_id, price_cents) VALUES (1, 1, -1)",
            "INSERT INTO collection_items (user_id, release_id, currency) VALUES (1, 1, 'Fr.')",
            "INSERT INTO collection_items (user_id, release_id, media_condition) VALUES (1, 1, 'Mint')",
            "INSERT INTO collection_items (user_id, release_id) VALUES (2, 1)",
            "INSERT INTO collection_items (user_id, release_id) VALUES (1, 2)",
            "INSERT INTO releases (artist, title, genres) VALUES ('A', 'B', 'Rock')",
            "INSERT INTO releases (artist, title, description) VALUES ('A', 'B', 'text without source')",
            "INSERT INTO users (entra_oid, email, display_name) VALUES ('oid', 'b@example.com', 'B')",
        ] {
            assert!(run(&pool, sql).await.is_err(), "accepted: {sql}");
        }
    }

    #[tokio::test]
    async fn allows_a_release_on_the_wishlist_only_once_per_user() {
        let (_dir, pool) = database().await;
        seed(&pool).await;
        let sql = "INSERT INTO wishlist_items (user_id, release_id) VALUES (1, 1)";
        run(&pool, sql).await.unwrap();
        assert!(run(&pool, sql).await.is_err());
    }
}
