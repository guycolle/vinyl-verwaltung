//! Numbers about the collection of a user.

use serde::Serialize;
use sqlx::SqlitePool;

#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct Statistics {
    pub records: i64,
    pub records_without_price: i64,
    /// One entry per currency, because we do not know historical exchange rates.
    pub spent: Vec<Spent>,
    /// Most frequent first. A record can have several genres.
    pub genres: Vec<GenreCount>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct Spent {
    pub currency: String,
    pub cents: i64,
    pub records: i64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct GenreCount {
    /// `null` for records without a genre.
    pub genre: Option<String>,
    pub records: i64,
}

pub async fn load(db: &SqlitePool, user_id: i64) -> Result<Statistics, sqlx::Error> {
    // All numbers from the same moment.
    let mut tx = db.begin().await?;
    let counts = sqlx::query!(
        r#"
        SELECT COUNT(*) AS records, COUNT(*) - COUNT(price_cents) AS "records_without_price: i64"
        FROM collection_items
        WHERE user_id = ?
        "#,
        user_id
    )
    .fetch_one(&mut *tx)
    .await?;
    let spent = sqlx::query_as!(
        Spent,
        r#"
        SELECT currency, SUM(price_cents) AS "cents!: i64", COUNT(*) AS "records!: i64"
        FROM collection_items
        WHERE user_id = ? AND price_cents IS NOT NULL
        GROUP BY currency
        ORDER BY 3 DESC, 1
        "#,
        user_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let genres = sqlx::query_as!(
        GenreCount,
        r#"
        SELECT CAST(g.value AS TEXT) AS "genre: String", COUNT(DISTINCT c.id) AS "records!: i64"
        FROM collection_items c
        JOIN releases r ON r.id = c.release_id
        LEFT JOIN json_each(r.genres) g
        WHERE c.user_id = ?
        GROUP BY 1
        ORDER BY 2 DESC, 1
        "#,
        user_id
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Statistics {
        records: counts.records,
        records_without_price: counts.records_without_price,
        spent,
        genres,
    })
}
