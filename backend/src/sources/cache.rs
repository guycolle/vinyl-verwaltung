//! Answers of the external services, stored in `api_cache`.

use std::time::Duration;

use chrono::Utc;
use sqlx::SqlitePool;

/// The answer, unless it is missing or too old.
pub async fn load(
    db: &SqlitePool,
    source: &str,
    key: &str,
) -> std::result::Result<Option<String>, sqlx::Error> {
    let now = Utc::now().timestamp();
    sqlx::query_scalar!(
        "SELECT payload FROM api_cache WHERE source = ? AND key = ? AND expires_at > ?",
        source,
        key,
        now
    )
    .fetch_optional(db)
    .await
}

pub async fn store(
    db: &SqlitePool,
    source: &str,
    key: &str,
    payload: &str,
    lifetime: Duration,
) -> std::result::Result<(), sqlx::Error> {
    let expires_at = Utc::now().timestamp() + i64::try_from(lifetime.as_secs()).unwrap_or(0);
    sqlx::query!(
        "INSERT OR REPLACE INTO api_cache (source, key, payload, expires_at) VALUES (?, ?, ?, ?)",
        source,
        key,
        payload,
        expires_at
    )
    .execute(db)
    .await?;
    Ok(())
}

pub async fn delete_expired(db: &SqlitePool) -> std::result::Result<u64, sqlx::Error> {
    let now = Utc::now().timestamp();
    let result = sqlx::query!("DELETE FROM api_cache WHERE expires_at <= ?", now)
        .execute(db)
        .await?;
    Ok(result.rows_affected())
}
