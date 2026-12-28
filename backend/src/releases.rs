//! The catalog shared by all users: releases with their tracks.

use std::collections::HashSet;

use chrono::Utc;
use serde_json::{Value, json};
use sqlx::{Sqlite, SqliteConnection, SqlitePool, Transaction, types::Json};

use crate::sources::{Description, ReleaseDetails, Source, Track, lifetime};

/// Releases that nobody keeps are deleted after this time. Longer than their details stay valid, so
/// none disappears while somebody looks at it.
const UNUSED_LIFETIME_SECONDS: i64 = lifetime::RELEASE.as_secs().cast_signed() + 10 * 24 * 3600;

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub id: i64,
    pub discogs_release_id: Option<i64>,
    pub discogs_master_id: Option<i64>,
    pub musicbrainz_release_id: Option<String>,
    pub artist: String,
    pub title: String,
    pub year: Option<i64>,
    pub country: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub barcode: Option<String>,
    pub format: Option<String>,
    pub genres: Json<Vec<String>>,
    pub styles: Json<Vec<String>>,
    pub description: Option<String>,
    pub description_source: Option<String>,
    /// `{"release": …, "description": {"url": …, "language": …}}`
    pub raw_source: Option<Json<Value>>,
    pub cover_path: Option<String>,
    pub fetched_at: Option<i64>,
}

impl Release {
    /// Entered by hand, so no source knows it.
    pub fn is_manual(&self) -> bool {
        self.discogs_release_id.is_none() && self.musicbrainz_release_id.is_none()
    }
}

pub async fn find(db: &SqlitePool, id: i64) -> Result<Option<Release>, sqlx::Error> {
    sqlx::query_as!(
        Release,
        r#"
        SELECT id, discogs_release_id, discogs_master_id, musicbrainz_release_id, artist, title,
               year, country, label, catalog_number, barcode, format,
               genres AS "genres: Json<Vec<String>>", styles AS "styles: Json<Vec<String>>",
               description, description_source, raw_source AS "raw_source: Json<Value>",
               cover_path, fetched_at
        FROM releases
        WHERE id = ?
        "#,
        id
    )
    .fetch_optional(db)
    .await
}

pub async fn tracks(db: &SqlitePool, release_id: i64) -> Result<Vec<Track>, sqlx::Error> {
    sqlx::query_as!(
        Track,
        "SELECT position, title, duration FROM tracks WHERE release_id = ? ORDER BY id",
        release_id
    )
    .fetch_all(db)
    .await
}

/// A release that was imported before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub id: i64,
    pub cover: Option<String>,
    pub fetched_at: Option<i64>,
}

pub async fn find_by_source(
    db: &SqlitePool,
    source: Source,
    source_id: &str,
) -> Result<Option<Known>, sqlx::Error> {
    let (discogs_id, musicbrainz_id) = match source {
        Source::Discogs => (source_id.parse::<i64>().ok(), None),
        Source::Musicbrainz => (None, Some(source_id.to_lowercase())),
    };
    sqlx::query_as!(
        Known,
        r#"
        SELECT id, cover_path AS cover, fetched_at
        FROM releases
        WHERE discogs_release_id = ? OR musicbrainz_release_id = ?
        "#,
        discogs_id,
        musicbrainz_id
    )
    .fetch_optional(db)
    .await
}

/// Creates or updates a release. Cover and description are kept.
pub async fn save(db: &SqlitePool, details: &ReleaseDetails) -> Result<i64, sqlx::Error> {
    let now = Utc::now().timestamp();
    let genres = Json(&details.genres);
    let styles = Json(&details.styles);
    let raw = Json(json!({ "release": details.raw }));

    let mut tx = db.begin().await?;
    let id = sqlx::query_scalar!(
        r#"
        INSERT INTO releases (
            discogs_release_id, discogs_master_id, musicbrainz_release_id, artist, title, year,
            country, label, catalog_number, barcode, format, genres, styles, raw_source, fetched_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        ON CONFLICT DO UPDATE
        SET discogs_master_id = excluded.discogs_master_id,
            artist = excluded.artist,
            title = excluded.title,
            year = excluded.year,
            country = excluded.country,
            label = excluded.label,
            catalog_number = excluded.catalog_number,
            barcode = excluded.barcode,
            format = excluded.format,
            genres = excluded.genres,
            styles = excluded.styles,
            -- Where the description comes from is still needed.
            raw_source = json_patch(
                excluded.raw_source,
                json_object('description', releases.raw_source -> '$.description')
            ),
            fetched_at = excluded.fetched_at
        RETURNING id AS "id!"
        "#,
        details.discogs_release_id,
        details.discogs_master_id,
        details.musicbrainz_release_id,
        details.artist,
        details.title,
        details.year,
        details.country,
        details.label,
        details.catalog_number,
        details.barcode,
        details.format,
        genres,
        styles,
        raw,
        now,
    )
    .fetch_one(&mut *tx)
    .await?;
    replace_tracks(&mut tx, id, &details.tracks).await?;
    tx.commit().await?;
    Ok(id)
}

async fn replace_tracks(
    tx: &mut Transaction<'_, Sqlite>,
    release_id: i64,
    tracks: &[Track],
) -> Result<(), sqlx::Error> {
    sqlx::query!("DELETE FROM tracks WHERE release_id = ?", release_id)
        .execute(&mut **tx)
        .await?;
    for track in tracks {
        sqlx::query!(
            "INSERT INTO tracks (release_id, position, title, duration) VALUES (?, ?, ?, ?)",
            release_id,
            track.position,
            track.title,
            track.duration,
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

pub async fn set_cover(db: &SqlitePool, id: i64, name: &str) -> Result<(), sqlx::Error> {
    sqlx::query!("UPDATE releases SET cover_path = ? WHERE id = ?", name, id)
        .execute(db)
        .await?;
    Ok(())
}

/// Keeps an existing description, so nobody can replace a text that others see.
pub async fn set_description(
    db: &SqlitePool,
    id: i64,
    source: &str,
    description: &Description,
) -> Result<(), sqlx::Error> {
    let origin = Json(json!({
        "url": description.url,
        "language": description.language,
    }));
    sqlx::query!(
        r#"
        UPDATE releases
        SET description = ?,
            description_source = ?,
            raw_source = json_set(coalesce(raw_source, '{}'), '$.description', json(?))
        WHERE id = ? AND description IS NULL
        "#,
        description.text,
        source,
        origin,
        id,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// What a person typed in for a record that no source knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualRelease {
    pub artist: String,
    pub title: String,
    pub year: Option<i64>,
    pub country: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub barcode: Option<String>,
    pub format: Option<String>,
    pub genres: Vec<String>,
    pub description: Option<String>,
    pub tracks: Vec<Track>,
    /// File name from `covers::store`.
    pub cover: Option<String>,
}

pub async fn create_manual(db: &SqlitePool, release: &ManualRelease) -> Result<i64, sqlx::Error> {
    let now = Utc::now().timestamp();
    let genres = Json(&release.genres);
    let description_source = release.description.as_ref().map(|_| "manual");
    let mut tx = db.begin().await?;
    let id = sqlx::query_scalar!(
        r#"
        INSERT INTO releases (
            artist, title, year, country, label, catalog_number, barcode, format, genres,
            description, description_source, cover_path, fetched_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        RETURNING id AS "id!"
        "#,
        release.artist,
        release.title,
        release.year,
        release.country,
        release.label,
        release.catalog_number,
        release.barcode,
        release.format,
        genres,
        release.description,
        description_source,
        release.cover,
        now,
    )
    .fetch_one(&mut *tx)
    .await?;
    replace_tracks(&mut tx, id, &release.tracks).await?;
    tx.commit().await?;
    Ok(id)
}

/// Deletes a manual release as soon as nobody has it in a collection or wishlist anymore.
///
/// Other releases stay, because they can be loaded again from their source.
pub async fn delete_unused_manual(
    connection: &mut SqliteConnection,
    id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        DELETE FROM releases
        WHERE id = ?
          AND discogs_release_id IS NULL
          AND musicbrainz_release_id IS NULL
          AND NOT EXISTS (SELECT 1 FROM collection_items WHERE release_id = releases.id)
          AND NOT EXISTS (SELECT 1 FROM wishlist_items WHERE release_id = releases.id)
        "#,
        id
    )
    .execute(connection)
    .await?;
    Ok(())
}

/// Deletes releases that were only looked at.
pub async fn delete_unused(db: &SqlitePool) -> Result<u64, sqlx::Error> {
    let limit = Utc::now().timestamp() - UNUSED_LIFETIME_SECONDS;
    let result = sqlx::query!(
        r#"
        DELETE FROM releases
        WHERE coalesce(fetched_at, 0) < ?
          AND NOT EXISTS (SELECT 1 FROM collection_items WHERE release_id = releases.id)
          AND NOT EXISTS (SELECT 1 FROM wishlist_items WHERE release_id = releases.id)
        "#,
        limit
    )
    .execute(db)
    .await?;
    Ok(result.rows_affected())
}

/// All covers that are in use.
pub async fn cover_names(db: &SqlitePool) -> Result<HashSet<String>, sqlx::Error> {
    let names = sqlx::query_scalar!(
        r#"SELECT DISTINCT cover_path AS "cover!" FROM releases WHERE cover_path IS NOT NULL"#
    )
    .fetch_all(db)
    .await?;
    Ok(names.into_iter().collect())
}
