//! The records that a user owns. Every query is restricted to the user.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, SqlitePool, Transaction, types::Json};

use crate::releases;

/// Goldmine grading, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub enum Condition {
    M,
    #[serde(rename = "NM")]
    #[sqlx(rename = "NM")]
    NearMint,
    #[serde(rename = "VG+")]
    #[sqlx(rename = "VG+")]
    VeryGoodPlus,
    #[serde(rename = "VG")]
    #[sqlx(rename = "VG")]
    VeryGood,
    #[serde(rename = "G+")]
    #[sqlx(rename = "G+")]
    GoodPlus,
    G,
    F,
    P,
}

/// What the user notes about a copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct Purchase {
    pub purchase_date: Option<NaiveDate>,
    pub shop: Option<String>,
    pub price_cents: Option<i64>,
    pub currency: String,
    pub media_condition: Option<Condition>,
    pub sleeve_condition: Option<Condition>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: i64,
    pub release_id: i64,
    pub created_at: i64,
    pub purchase: Purchase,
}

/// One entry of the library.
#[derive(Debug, Clone)]
pub struct Entry {
    pub id: i64,
    pub release_id: i64,
    pub artist: String,
    pub title: String,
    pub year: Option<i64>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub format: Option<String>,
    pub genres: Json<Vec<String>>,
    pub cover_path: Option<String>,
    pub purchase_date: Option<NaiveDate>,
    pub media_condition: Option<Condition>,
    pub created_at: i64,
}

pub async fn list(db: &SqlitePool, user_id: i64) -> Result<Vec<Entry>, sqlx::Error> {
    sqlx::query_as!(
        Entry,
        r#"
        SELECT c.id, c.release_id, r.artist, r.title, r.year, r.label, r.catalog_number, r.format,
               r.genres AS "genres: Json<Vec<String>>", r.cover_path,
               c.purchase_date AS "purchase_date: NaiveDate",
               c.media_condition AS "media_condition: Condition", c.created_at
        FROM collection_items c
        JOIN releases r ON r.id = c.release_id
        WHERE c.user_id = ?
        ORDER BY c.id DESC
        "#,
        user_id
    )
    .fetch_all(db)
    .await
}

pub async fn find(db: &SqlitePool, user_id: i64, id: i64) -> Result<Option<Item>, sqlx::Error> {
    let row = sqlx::query!(
        r#"
        SELECT id, release_id, purchase_date AS "purchase_date: NaiveDate", shop, price_cents,
               currency, media_condition AS "media_condition: Condition",
               sleeve_condition AS "sleeve_condition: Condition", notes, created_at
        FROM collection_items
        WHERE id = ? AND user_id = ?
        "#,
        id,
        user_id
    )
    .fetch_optional(db)
    .await?;
    Ok(row.map(|row| Item {
        id: row.id,
        release_id: row.release_id,
        created_at: row.created_at,
        purchase: Purchase {
            purchase_date: row.purchase_date,
            shop: row.shop,
            price_cents: row.price_cents,
            currency: row.currency,
            media_condition: row.media_condition,
            sleeve_condition: row.sleeve_condition,
            notes: row.notes,
        },
    }))
}

/// Returns `None` if the release does not exist.
pub async fn add(
    tx: &mut Transaction<'_, Sqlite>,
    user_id: i64,
    release_id: i64,
    purchase: &Purchase,
) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        INSERT INTO collection_items (
            user_id, release_id, purchase_date, shop, price_cents, currency, media_condition,
            sleeve_condition, notes
        )
        SELECT ?, id, ?, ?, ?, ?, ?, ?, ? FROM releases WHERE id = ?
        RETURNING id AS "id!"
        "#,
        user_id,
        purchase.purchase_date,
        purchase.shop,
        purchase.price_cents,
        purchase.currency,
        purchase.media_condition,
        purchase.sleeve_condition,
        purchase.notes,
        release_id,
    )
    .fetch_optional(&mut **tx)
    .await
}

/// Returns whether the user has such an item.
pub async fn update(
    db: &SqlitePool,
    user_id: i64,
    id: i64,
    purchase: &Purchase,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!(
        r#"
        UPDATE collection_items
        SET purchase_date = ?, shop = ?, price_cents = ?, currency = ?, media_condition = ?,
            sleeve_condition = ?, notes = ?
        WHERE id = ? AND user_id = ?
        "#,
        purchase.purchase_date,
        purchase.shop,
        purchase.price_cents,
        purchase.currency,
        purchase.media_condition,
        purchase.sleeve_condition,
        purchase.notes,
        id,
        user_id,
    )
    .execute(db)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Returns whether the user had such an item.
pub async fn delete(db: &SqlitePool, user_id: i64, id: i64) -> Result<bool, sqlx::Error> {
    let mut tx = db.begin().await?;
    let release_id = sqlx::query_scalar!(
        "DELETE FROM collection_items WHERE id = ? AND user_id = ? RETURNING release_id",
        id,
        user_id
    )
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(release_id) = release_id {
        releases::delete_unused_manual(&mut tx, release_id).await?;
    }
    tx.commit().await?;
    Ok(release_id.is_some())
}

/// Shops from earlier entries, the most frequent first.
pub async fn shops(db: &SqlitePool, user_id: i64) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT shop AS "shop!"
        FROM collection_items
        WHERE user_id = ? AND shop IS NOT NULL
        GROUP BY shop
        ORDER BY count(*) DESC, max(id) DESC
        "#,
        user_id
    )
    .fetch_all(db)
    .await
}

/// How many copies the user owns: of this release, and of other pressings of the same album.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Copies {
    pub same: i64,
    pub other_pressings: i64,
}

pub async fn count_copies(
    db: &SqlitePool,
    user_id: i64,
    release_id: i64,
) -> Result<Copies, sqlx::Error> {
    sqlx::query_as!(
        Copies,
        r#"
        SELECT count(*) FILTER (WHERE owned.id = wanted.id) AS "same!: i64",
               count(*) FILTER (WHERE owned.id <> wanted.id) AS "other_pressings!: i64"
        FROM releases wanted
        JOIN releases owned
          ON owned.id = wanted.id OR owned.discogs_master_id = wanted.discogs_master_id
        JOIN collection_items c ON c.release_id = owned.id AND c.user_id = ?
        WHERE wanted.id = ?
        "#,
        user_id,
        release_id
    )
    .fetch_one(db)
    .await
}
