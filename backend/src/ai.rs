//! Calls to the language model within the daily limit of each user.

use std::pin::Pin;

use chrono::{DateTime, Days, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;

use crate::{
    error::ApiError,
    sources::{Completion, Facts, Recognition, Shop, SourceError, WantedRecord},
    state::App,
};

/// The first answer plus one repetition if it is unusable.
const ATTEMPTS: u32 = 2;

/// Reads artist and title from a photo.
pub async fn recognize(app: &App, user_id: i64, jpeg: &[u8]) -> Result<Recognition, ApiError> {
    call(app, user_id, || app.sources.language_model.recognize(jpeg)).await
}

/// Writes a short text from facts.
pub async fn describe(app: &App, user_id: i64, facts: &Facts<'_>) -> Result<String, ApiError> {
    call(app, user_id, || app.sources.language_model.describe(facts)).await
}

/// Searches the web for shops that offer a record.
pub async fn find_shops(
    app: &App,
    user_id: i64,
    record: &WantedRecord<'_>,
) -> Result<Vec<Shop>, ApiError> {
    call(app, user_id, || {
        app.sources.language_model.find_shops(record)
    })
    .await
}

type Call<'a, T> = Pin<Box<dyn Future<Output = Result<Completion<T>, SourceError>> + Send + 'a>>;

async fn call<'a, T>(
    app: &App,
    user_id: i64,
    request: impl Fn() -> Call<'a, T>,
) -> Result<T, ApiError> {
    for attempt in 1..=ATTEMPTS {
        let reservation = reserve(app, user_id).await?;
        let completion = match request().await {
            Ok(completion) => completion,
            Err(error) => {
                if is_free(&error) {
                    give_back(app, reservation).await?;
                }
                tracing::error!(%error, "the language model did not answer");
                return Err(ApiError::AiUnavailable);
            }
        };
        let usage = completion.usage;
        sqlx::query!(
            "UPDATE ai_usage SET prompt_tokens = ?, completion_tokens = ? WHERE id = ?",
            usage.prompt_tokens,
            usage.completion_tokens,
            reservation,
        )
        .execute(&app.db)
        .await?;
        match completion.answer {
            Ok(answer) => return Ok(answer),
            Err(error) => tracing::warn!(%error, attempt, "the language model"),
        }
    }
    Err(ApiError::AiUnusable)
}

/// The request was rejected before a model saw it. After a timeout we cannot know.
fn is_free(error: &SourceError) -> bool {
    !matches!(error, SourceError::Unavailable { .. })
}

/// Counts a call before it is made, so that parallel requests cannot exceed the limit.
async fn reserve(app: &App, user_id: i64) -> Result<i64, ApiError> {
    let since = start_of_day(Utc::now(), app.config.time_zone).timestamp();
    let model = app.sources.language_model.model();
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    let used = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM ai_usage WHERE user_id = ? AND created_at >= ?",
        user_id,
        since,
    )
    .fetch_one(&mut *tx)
    .await?;
    if used >= i64::from(app.config.ai_daily_limit) {
        return Err(ApiError::AiLimitReached);
    }
    let id = sqlx::query_scalar!(
        "INSERT INTO ai_usage (user_id, model) VALUES (?, ?) RETURNING id AS \"id!\"",
        user_id,
        model,
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(id)
}

async fn give_back(app: &App, reservation: i64) -> Result<(), ApiError> {
    sqlx::query!("DELETE FROM ai_usage WHERE id = ?", reservation)
        .execute(&app.db)
        .await?;
    Ok(())
}

/// How many calls the user still has today.
pub async fn remaining(app: &App, user_id: i64) -> Result<i64, ApiError> {
    let since = start_of_day(Utc::now(), app.config.time_zone).timestamp();
    let used = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM ai_usage WHERE user_id = ? AND created_at >= ?",
        user_id,
        since,
    )
    .fetch_one(&app.db)
    .await?;
    Ok((i64::from(app.config.ai_daily_limit) - used).max(0))
}

/// Midnight in the time zone of the household.
fn start_of_day(now: DateTime<Utc>, zone: Tz) -> DateTime<Utc> {
    let midnight = now
        .with_timezone(&zone)
        .date_naive()
        .and_time(NaiveTime::MIN);
    zone.from_local_datetime(&midnight)
        .earliest()
        // Some countries change to summer time at midnight, then this time does not exist.
        .or_else(|| {
            zone.from_local_datetime(&(midnight + chrono::Duration::hours(1)))
                .earliest()
        })
        .map_or_else(|| now - Days::new(1), |start| start.with_timezone(&Utc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_starts_at_local_midnight() {
        let start = |now: &str, zone: Tz| {
            let start = start_of_day(now.parse().unwrap(), zone);
            assert!(start <= now.parse::<DateTime<Utc>>().unwrap());
            start.to_rfc3339()
        };
        let zurich = chrono_tz::Europe::Zurich;
        assert_eq!(
            start("2026-07-10T21:59:00Z", zurich),
            "2026-07-09T22:00:00+00:00"
        );
        assert_eq!(
            start("2026-07-10T22:00:00Z", zurich),
            "2026-07-10T22:00:00+00:00"
        );
        assert_eq!(
            start("2026-01-10T12:00:00Z", zurich),
            "2026-01-09T23:00:00+00:00"
        );
        // Midnight does not exist on this day in Chile.
        let santiago = chrono_tz::America::Santiago;
        assert_eq!(
            start("2026-09-06T12:00:00Z", santiago),
            "2026-09-06T04:00:00+00:00"
        );
    }
}
