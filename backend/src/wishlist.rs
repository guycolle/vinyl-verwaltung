//! The records that a user wants. Every query is restricted to the user.

use sqlx::{SqlitePool, types::Json};

use crate::{
    collection::{self, Purchase},
    releases,
};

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
    pub notes: Option<String>,
    pub created_at: i64,
}

pub async fn list(db: &SqlitePool, user_id: i64) -> Result<Vec<Entry>, sqlx::Error> {
    sqlx::query_as!(
        Entry,
        r#"
        SELECT w.id, w.release_id, r.artist, r.title, r.year, r.label, r.catalog_number, r.format,
               r.genres AS "genres: Json<Vec<String>>", r.cover_path, w.notes, w.created_at
        FROM wishlist_items w
        JOIN releases r ON r.id = w.release_id
        WHERE w.user_id = ?
        ORDER BY w.id DESC
        "#,
        user_id
    )
    .fetch_all(db)
    .await
}

/// Entry for a release.
#[derive(Debug)]
pub struct Wish {
    pub id: i64,
    pub notes: Option<String>,
}

pub async fn find_by_release(
    db: &SqlitePool,
    user_id: i64,
    release_id: i64,
) -> Result<Option<Wish>, sqlx::Error> {
    sqlx::query_as!(
        Wish,
        "SELECT id, notes FROM wishlist_items WHERE user_id = ? AND release_id = ?",
        user_id,
        release_id
    )
    .fetch_optional(db)
    .await
}

/// The release of an entry of this user.
pub async fn release_id(
    db: &SqlitePool,
    user_id: i64,
    id: i64,
) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT release_id FROM wishlist_items WHERE id = ? AND user_id = ?",
        id,
        user_id
    )
    .fetch_optional(db)
    .await
}

/// Adds a release, or changes the note if it is already on the list.
///
/// Returns `None` if the release does not exist.
pub async fn add(
    db: &SqlitePool,
    user_id: i64,
    release_id: i64,
    notes: Option<&str>,
) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        INSERT INTO wishlist_items (user_id, release_id, notes)
        SELECT ?, id, ? FROM releases WHERE id = ?
        ON CONFLICT (user_id, release_id) DO UPDATE SET notes = coalesce(excluded.notes, notes)
        RETURNING id AS "id!"
        "#,
        user_id,
        notes,
        release_id
    )
    .fetch_optional(db)
    .await
}

/// Returns whether the user has such an entry.
pub async fn update(
    db: &SqlitePool,
    user_id: i64,
    id: i64,
    notes: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!(
        "UPDATE wishlist_items SET notes = ? WHERE id = ? AND user_id = ?",
        notes,
        id,
        user_id
    )
    .execute(db)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Returns whether the user had such an entry.
pub async fn delete(db: &SqlitePool, user_id: i64, id: i64) -> Result<bool, sqlx::Error> {
    let mut tx = db.begin().await?;
    let release_id = sqlx::query_scalar!(
        "DELETE FROM wishlist_items WHERE id = ? AND user_id = ? RETURNING release_id",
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

/// Moves an entry into the collection. Returns the ID there.
///
/// Returns `None` if the user has no such entry.
pub async fn purchase(
    db: &SqlitePool,
    user_id: i64,
    id: i64,
    purchase: &Purchase,
) -> Result<Option<i64>, sqlx::Error> {
    let mut tx = db.begin().await?;
    let release_id = sqlx::query_scalar!(
        "DELETE FROM wishlist_items WHERE id = ? AND user_id = ? RETURNING release_id",
        id,
        user_id
    )
    .fetch_optional(&mut *tx)
    .await?;
    let Some(release_id) = release_id else {
        return Ok(None);
    };
    let item_id = collection::add(&mut tx, user_id, release_id, purchase).await?;
    tx.commit().await?;
    Ok(item_id)
}
