//! Finds records in the sources and takes them over into the catalog.

use std::collections::HashSet;

use chrono::{TimeDelta, Utc};
use serde::Serialize;

use crate::{
    ai,
    barcode::Barcode,
    covers,
    error::ApiError,
    releases,
    sources::{
        Description, Facts, Filter, Master, Pressing, Pressings, ReleaseDatabase, ReleaseDetails,
        Source, SourceError, lifetime,
    },
    state::App,
    text::{fold, fold_catalog_number},
};

/// How long the details of a release stay valid.
const RELEASE_LIFETIME: TimeDelta = TimeDelta::seconds(lifetime::RELEASE.as_secs().cast_signed());

/// An album with the pressings found by a search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct Album {
    /// All pressings can be loaded with this ID.
    pub master_id: Option<i64>,
    pub artist: String,
    pub title: String,
    /// Of the oldest pressing among the results.
    pub year: Option<i64>,
    pub thumbnail_url: Option<String>,
    /// The user owns a pressing of it.
    pub in_collection: bool,
    /// Empty if the search was only for albums.
    pub pressings: Vec<Pressing>,
}

/// A page of a search result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Albums {
    pub items: Vec<Album>,
    pub has_more: bool,
}

/// What is known about a record without a barcode.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    pub artist: String,
    pub title: String,
    pub catalog_number: String,
    pub filter: Filter,
}

impl Query {
    fn has_text(&self) -> bool {
        [&self.artist, &self.title, &self.catalog_number]
            .iter()
            .any(|text| !text.is_empty())
    }
}

/// Discogs first, MusicBrainz if Discogs has nothing.
pub async fn find_by_barcode(
    app: &App,
    user_id: i64,
    barcode: &Barcode,
) -> Result<Vec<Pressing>, ApiError> {
    let sources = &app.sources;
    let first = sources.discogs.find_by_barcode(barcode).await;
    let mut hits = or_else_ask(first, || sources.musicbrainz.find_by_barcode(barcode)).await?;
    mark_owned(app, user_id, &mut hits).await?;
    Ok(hits)
}

/// With a text, all results grouped by album. Those with the wanted catalog number come first.
/// With nothing but a genre or a year, the albums page by page.
pub async fn find_albums(
    app: &App,
    user_id: i64,
    query: &Query,
    page: u32,
) -> Result<Albums, ApiError> {
    let sources = &app.sources;
    let (mut items, has_more) = if query.has_text() {
        (find_by_text(app, user_id, query).await?, false)
    } else {
        let found = sources.discogs.browse(&query.filter, page).await?;
        let albums = found.items.into_iter().map(Album::from).collect();
        (albums, found.has_more)
    };
    let owned = owned_masters(app, user_id).await?;
    for album in &mut items {
        album.in_collection = album.master_id.is_some_and(|id| owned.contains(&id))
            || album
                .pressings
                .iter()
                .any(|pressing| pressing.in_collection);
    }
    Ok(Albums { items, has_more })
}

async fn find_by_text(app: &App, user_id: i64, query: &Query) -> Result<Vec<Album>, ApiError> {
    let sources = &app.sources;
    let first = search(&*sources.discogs, query).await;
    let mut hits = or_else_ask(first, || search(&*sources.musicbrainz, query)).await?;
    put_catalog_number_first(&mut hits, &query.catalog_number);
    mark_owned(app, user_id, &mut hits).await?;
    Ok(group_by_album(hits))
}

/// All vinyl pressings of an album, oldest first.
pub async fn pressings(
    app: &App,
    user_id: i64,
    master_id: i64,
    catalog_number: &str,
) -> Result<Pressings, ApiError> {
    let mut pressings = app.sources.discogs.pressings(master_id).await?;
    pressings
        .items
        .sort_by_key(|pressing| pressing.year.unwrap_or(i64::MAX));
    put_catalog_number_first(&mut pressings.items, catalog_number);
    mark_owned(app, user_id, &mut pressings.items).await?;
    Ok(pressings)
}

/// Asks the second source when the first one has nothing or is out of order.
async fn or_else_ask<F>(
    first: Result<Vec<Pressing>, SourceError>,
    second: impl FnOnce() -> F,
) -> Result<Vec<Pressing>, ApiError>
where
    F: Future<Output = Result<Vec<Pressing>, SourceError>>,
{
    match first {
        Ok(hits) if !hits.is_empty() => Ok(hits),
        Ok(_) => Ok(second().await?),
        Err(error) => {
            tracing::warn!(%error, "asking the second source");
            match second().await {
                Ok(hits) if !hits.is_empty() => Ok(hits),
                // "Nothing found" would be wrong as long as the main source is missing.
                _ => Err(error.into()),
            }
        }
    }
}

async fn search(source: &dyn ReleaseDatabase, query: &Query) -> Result<Vec<Pressing>, SourceError> {
    let has_name = !query.artist.is_empty() || !query.title.is_empty();
    let mut hits = Vec::new();
    if !query.catalog_number.is_empty() {
        // Different labels use the same numbers.
        hits = source
            .find_by_catalog_number(&query.catalog_number, &query.filter)
            .await?;
        hits.retain(|hit| !has_name || is_related(hit, query));
    }
    if has_name {
        let known: HashSet<_> = hits.iter().map(|hit| hit.id.clone()).collect();
        let more = source
            .find_by_title(&query.artist, &query.title, &query.filter)
            .await?;
        hits.extend(more.into_iter().filter(|hit| !known.contains(&hit.id)));
    }
    Ok(hits)
}

fn is_related(hit: &Pressing, query: &Query) -> bool {
    let related = |a: &str, b: &str| {
        let (a, b) = (fold(a), fold(b));
        !a.is_empty() && !b.is_empty() && (a.contains(&b) || b.contains(&a))
    };
    related(&hit.artist, &query.artist) || related(&hit.title, &query.title)
}

fn put_catalog_number_first(pressings: &mut [Pressing], wanted: &str) {
    let wanted = fold_catalog_number(wanted);
    if wanted.is_empty() {
        return;
    }
    for pressing in pressings.iter_mut() {
        // Several labels are listed as `SUB 4841.2, SPIRIT ZONE 027`.
        pressing.matches_catalog_number = pressing
            .catalog_number
            .iter()
            .flat_map(|numbers| numbers.split(','))
            .any(|number| fold_catalog_number(number) == wanted);
    }
    // Stable, so the order within the two groups stays.
    pressings.sort_by_key(|pressing| !pressing.matches_catalog_number);
}

impl From<Master> for Album {
    fn from(master: Master) -> Self {
        Self {
            master_id: Some(master.id),
            artist: master.artist,
            title: master.title,
            year: master.year,
            thumbnail_url: master.thumbnail_url,
            in_collection: false,
            pressings: Vec::new(),
        }
    }
}

fn group_by_album(pressings: Vec<Pressing>) -> Vec<Album> {
    let mut albums: Vec<Album> = Vec::new();
    for pressing in pressings {
        let existing = pressing
            .master_id
            .and_then(|id| albums.iter_mut().find(|album| album.master_id == Some(id)));
        if let Some(album) = existing {
            album.year = album.year.into_iter().chain(pressing.year).min();
            if album.thumbnail_url.is_none() {
                album.thumbnail_url.clone_from(&pressing.thumbnail_url);
            }
            album.pressings.push(pressing);
        } else {
            albums.push(Album {
                master_id: pressing.master_id,
                artist: pressing.artist.clone(),
                title: pressing.title.clone(),
                year: pressing.year,
                thumbnail_url: pressing.thumbnail_url.clone(),
                in_collection: false,
                pressings: vec![pressing],
            });
        }
    }
    albums
}

/// Albums of which the user has at least one pressing.
async fn owned_masters(app: &App, user_id: i64) -> Result<HashSet<i64>, sqlx::Error> {
    let ids = sqlx::query_scalar!(
        r#"
        SELECT DISTINCT r.discogs_master_id AS "id!"
        FROM collection_items c
        JOIN releases r ON r.id = c.release_id
        WHERE c.user_id = ? AND r.discogs_master_id IS NOT NULL
        "#,
        user_id
    )
    .fetch_all(&app.db)
    .await?;
    Ok(ids.into_iter().collect())
}

async fn mark_owned(
    app: &App,
    user_id: i64,
    pressings: &mut [Pressing],
) -> Result<(), sqlx::Error> {
    let owned = sqlx::query!(
        r#"
        SELECT DISTINCT r.discogs_release_id, r.musicbrainz_release_id
        FROM collection_items c
        JOIN releases r ON r.id = c.release_id
        WHERE c.user_id = ?
        "#,
        user_id
    )
    .fetch_all(&app.db)
    .await?;
    let owned: HashSet<(Source, String)> = owned
        .into_iter()
        .flat_map(|row| {
            let discogs = row
                .discogs_release_id
                .map(|id| (Source::Discogs, id.to_string()));
            let musicbrainz = row
                .musicbrainz_release_id
                .map(|id| (Source::Musicbrainz, id));
            [discogs, musicbrainz]
        })
        .flatten()
        .collect();
    for pressing in pressings {
        pressing.in_collection = owned.contains(&(pressing.source, pressing.id.clone()));
    }
    Ok(())
}

/// Takes a release with tracks and cover over into the catalog. Returns its ID there.
pub async fn import(app: &App, source: Source, source_id: &str) -> Result<i64, ApiError> {
    let known = releases::find_by_source(&app.db, source, source_id).await?;
    let oldest = (Utc::now() - RELEASE_LIFETIME).timestamp();
    // The file can be missing after a restore.
    let has_cover = match known.as_ref().and_then(|known| known.cover.as_deref()) {
        Some(cover) => covers::exists(&app.data_dir, cover).await,
        None => false,
    };
    if let Some(known) = &known
        && has_cover
        && known.fetched_at.is_some_and(|at| at > oldest)
    {
        return Ok(known.id);
    }

    let database: &dyn ReleaseDatabase = match source {
        Source::Discogs => &*app.sources.discogs,
        Source::Musicbrainz => &*app.sources.musicbrainz,
    };
    let details = match (database.release(source_id).await, &known) {
        (Ok(details), _) => details,
        (Err(error), Some(known)) => {
            tracing::warn!(%error, "using the stored release");
            return Ok(known.id);
        }
        (Err(error), None) => return Err(error.into()),
    };
    let id = releases::save(&app.db, &details).await?;
    if !has_cover && let Err(error) = load_cover(app, id, &details).await {
        // The record can be added without a cover. The next import tries again.
        tracing::warn!(release_id = id, error = format!("{error:#}"), "no cover");
    }
    Ok(id)
}

async fn load_cover(app: &App, id: i64, details: &ReleaseDetails) -> anyhow::Result<()> {
    let Some(url) = &details.cover_url else {
        return Ok(());
    };
    let image = app.sources.images.download(url).await?;
    let name = covers::store(&app.data_dir, image).await?;
    releases::set_cover(&app.db, id, &name).await?;
    Ok(())
}

/// Looks for a text about the album. Does nothing if there already is one.
pub async fn describe(app: &App, user_id: i64, release_id: i64) -> Result<(), ApiError> {
    // Somebody else waits here for the first one, and then finds the text below.
    let _guard = app.describing.lock(release_id).await;
    let release = releases::find(&app.db, release_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if release.description.is_some() || release.is_manual() {
        return Ok(());
    }
    let mut may_have_text_later = false;
    for source in &app.sources.descriptions {
        match source.describe(&release.artist, &release.title).await {
            Ok(Some(description)) => {
                releases::set_description(&app.db, release.id, source.name(), &description).await?;
                return Ok(());
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error, "no description from this source");
                may_have_text_later |= !matches!(error, SourceError::Unauthorized { .. });
            }
        }
    }
    // A written text is better than a generated one, so we rather try again next time.
    if may_have_text_later {
        return Ok(());
    }

    let tracks = releases::tracks(&app.db, release.id).await?;
    let facts = Facts {
        artist: &release.artist,
        title: &release.title,
        year: release.year,
        country: release.country.as_deref(),
        label: release.label.as_deref(),
        format: release.format.as_deref(),
        genres: &release.genres.0,
        styles: &release.styles.0,
        tracks: tracks.iter().map(|track| track.title.as_str()).collect(),
    };
    match ai::describe(app, user_id, &facts).await {
        Ok(text) => {
            let description = Description {
                text,
                language: "de",
                url: None,
            };
            releases::set_description(&app.db, release.id, "ai", &description).await?;
        }
        Err(ApiError::Internal(error)) => return Err(ApiError::Internal(error)),
        // The release is complete without a description.
        Err(error) => tracing::info!(%error, "no generated description"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pressing(id: &str, master_id: Option<i64>, year: i64, catalog_number: &str) -> Pressing {
        Pressing {
            source: Source::Discogs,
            id: id.to_owned(),
            master_id,
            artist: "Svek".to_owned(),
            title: "Stockholm".to_owned(),
            year: Some(year),
            country: None,
            label: None,
            catalog_number: Some(catalog_number.to_owned()),
            format: None,
            is_vinyl: true,
            thumbnail_url: None,
            matches_catalog_number: false,
            in_collection: false,
        }
    }

    #[test]
    fn puts_the_wanted_catalog_number_first() {
        let mut pressings = vec![
            pressing("1", None, 1998, "SK 025"),
            pressing("2", None, 1998, "ABC 1, SK-026"),
            pressing("3", None, 1998, "SK 0261"),
            pressing("4", None, 1998, "sk026"),
        ];
        put_catalog_number_first(&mut pressings, "SK 026");
        let order: Vec<_> = pressings
            .iter()
            .map(|p| (p.id.as_str(), p.matches_catalog_number))
            .collect();
        assert_eq!(
            order,
            [("2", true), ("4", true), ("1", false), ("3", false)]
        );
    }

    #[test]
    fn ignores_an_empty_catalog_number() {
        let mut pressings = vec![
            pressing("1", None, 1998, ""),
            pressing("2", None, 1998, "X"),
        ];
        put_catalog_number_first(&mut pressings, " - ");
        assert!(pressings.iter().all(|p| !p.matches_catalog_number));
        assert_eq!(pressings[0].id, "1");
    }

    #[test]
    fn groups_pressings_by_master() {
        let albums = group_by_album(vec![
            pressing("1", Some(7), 2015, ""),
            pressing("2", None, 1999, ""),
            pressing("3", Some(7), 1991, ""),
            pressing("4", None, 1999, ""),
        ]);
        let groups: Vec<_> = albums
            .iter()
            .map(|a| {
                (
                    a.master_id,
                    a.year,
                    a.pressings
                        .iter()
                        .map(|p| p.id.as_str())
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        assert_eq!(
            groups,
            [
                (Some(7), Some(1991), vec!["1", "3"]),
                (None, Some(1999), vec!["2"]),
                (None, Some(1999), vec!["4"]),
            ]
        );
    }
}
