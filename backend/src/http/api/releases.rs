//! Releases of the shared catalog.

use axum::{Json, extract::State};
use serde::{Deserialize, Serialize};

use super::{Created, covers::url as cover_url, extract, extract::Path, input};
use crate::{
    auth::CurrentUser,
    barcode::Barcode,
    catalog, collection,
    covers::{self, Size},
    error::ApiError,
    releases::{self, ManualRelease, Release},
    sources::{Source, Track},
    state::{App, AppState},
    wishlist,
};

const MAX_NAME: usize = 300;
const MAX_DETAIL: usize = 100;
const MAX_DESCRIPTION: usize = 5000;
const MAX_TRACKS: usize = 200;
const MAX_GENRES: usize = 20;
const YEARS: std::ops::RangeInclusive<i64> = 1880..=2100;

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct TrackView {
    position: String,
    title: String,
    duration: Option<String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct DescriptionView {
    text: String,
    /// `lastfm`, `wikipedia`, `ai` or `manual`
    source: String,
    /// Where the text comes from.
    url: Option<String>,
    language: Option<String>,
}

/// A release with everything the user can see about it.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct ReleaseView {
    id: i64,
    /// `null` for manual entries.
    source: Option<Source>,
    source_url: Option<String>,
    artist: String,
    title: String,
    year: Option<i64>,
    country: Option<String>,
    label: Option<String>,
    catalog_number: Option<String>,
    barcode: Option<String>,
    format: Option<String>,
    genres: Vec<String>,
    styles: Vec<String>,
    cover_url: Option<String>,
    description: Option<DescriptionView>,
    tracks: Vec<TrackView>,
    /// Copies of exactly this release in the collection of the user.
    copies: i64,
    /// Copies of other pressings of the same album.
    other_pressings: i64,
    wishlist_item_id: Option<i64>,
    wishlist_notes: Option<String>,
}

impl ReleaseView {
    pub async fn load(app: &App, user_id: i64, id: i64) -> Result<Self, ApiError> {
        let release = releases::find(&app.db, id)
            .await?
            .ok_or(ApiError::NotFound)?;
        let tracks = releases::tracks(&app.db, id).await?;
        let copies = collection::count_copies(&app.db, user_id, id).await?;
        let wish = wishlist::find_by_release(&app.db, user_id, id).await?;
        let (source, source_url) = origin(&release).unzip();
        Ok(Self {
            id,
            source,
            source_url,
            description: description(&release),
            cover_url: cover_url(id, release.cover_path.as_deref(), Size::Large),
            artist: release.artist,
            title: release.title,
            year: release.year,
            country: release.country,
            label: release.label,
            catalog_number: release.catalog_number,
            barcode: release.barcode,
            format: release.format,
            genres: release.genres.0,
            styles: release.styles.0,
            tracks: tracks
                .into_iter()
                .map(|track| TrackView {
                    position: track.position,
                    title: track.title,
                    duration: track.duration,
                })
                .collect(),
            copies: copies.same,
            other_pressings: copies.other_pressings,
            wishlist_item_id: wish.as_ref().map(|wish| wish.id),
            wishlist_notes: wish.and_then(|wish| wish.notes),
        })
    }
}

fn origin(release: &Release) -> Option<(Source, String)> {
    if let Some(id) = release.discogs_release_id {
        let url = format!("https://www.discogs.com/release/{id}");
        return Some((Source::Discogs, url));
    }
    release.musicbrainz_release_id.as_ref().map(|id| {
        let url = format!("https://musicbrainz.org/release/{id}");
        (Source::Musicbrainz, url)
    })
}

fn description(release: &Release) -> Option<DescriptionView> {
    let origin = |field: &str| {
        let raw = release.raw_source.as_ref()?;
        Some(raw["description"][field].as_str()?.to_owned())
    };
    Some(DescriptionView {
        text: release.description.clone()?,
        source: release.description_source.clone()?,
        url: origin("url"),
        language: origin("language"),
    })
}

pub async fn show(
    State(app): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> Result<Json<ReleaseView>, ApiError> {
    ReleaseView::load(&app, user.id, id).await.map(Json)
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct ImportInput {
    source: Source,
    id: String,
}

/// Loads a release from its source into the catalog.
pub async fn import(
    State(app): State<AppState>,
    user: CurrentUser,
    extract::Json(input): extract::Json<ImportInput>,
) -> Result<Json<ReleaseView>, ApiError> {
    let id = catalog::import(&app, input.source, &input.id).await?;
    ReleaseView::load(&app, user.id, id).await.map(Json)
}

/// Looks for a description. Separate from the import, because it can take several seconds.
pub async fn describe(
    State(app): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> Result<Json<ReleaseView>, ApiError> {
    // In a task of its own: if the user leaves the page, the text is still saved. An answer of the AI
    // has to be paid in any case.
    let task = tokio::spawn({
        let app = app.clone();
        async move { catalog::describe(&app, user.id, id).await }
    });
    task.await.map_err(anyhow::Error::from)??;
    ReleaseView::load(&app, user.id, id).await.map(Json)
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields = nullable))]
pub struct TrackInput {
    position: Option<String>,
    title: String,
    duration: Option<String>,
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields = nullable))]
pub struct ManualInput {
    artist: Option<String>,
    title: Option<String>,
    year: Option<i64>,
    country: Option<String>,
    label: Option<String>,
    catalog_number: Option<String>,
    barcode: Option<String>,
    format: Option<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(as = "Option<Vec<String>>"))]
    genres: Vec<String>,
    description: Option<String>,
    #[serde(default)]
    #[cfg_attr(test, ts(as = "Option<Vec<TrackInput>>"))]
    tracks: Vec<TrackInput>,
}

impl ManualInput {
    fn validate(self) -> Result<ManualRelease, ApiError> {
        if !self.year.is_none_or(|year| YEARS.contains(&year)) {
            return Err(ApiError::Invalid { field: "year" });
        }
        if self.genres.len() > MAX_GENRES {
            return Err(ApiError::Invalid { field: "genres" });
        }
        if self.tracks.len() > MAX_TRACKS {
            return Err(ApiError::Invalid { field: "tracks" });
        }
        let barcode = input::text(self.barcode, MAX_DETAIL, "barcode")?
            .map(|barcode| barcode.parse::<Barcode>())
            .transpose()
            .map_err(|_| ApiError::Invalid { field: "barcode" })?;
        let mut genres = Vec::new();
        for genre in self.genres {
            genres.extend(input::text(Some(genre), MAX_DETAIL, "genres")?);
        }
        let mut tracks = Vec::new();
        for track in self.tracks {
            // Empty lines of the form.
            let Some(title) = input::text(Some(track.title), MAX_NAME, "tracks")? else {
                continue;
            };
            tracks.push(Track {
                position: input::text(track.position, 20, "tracks")?.unwrap_or_default(),
                title,
                duration: input::text(track.duration, 20, "tracks")?,
            });
        }
        Ok(ManualRelease {
            artist: input::required_text(self.artist, MAX_NAME, "artist")?,
            title: input::required_text(self.title, MAX_NAME, "title")?,
            year: self.year,
            country: input::text(self.country, MAX_DETAIL, "country")?,
            label: input::text(self.label, MAX_DETAIL, "label")?,
            catalog_number: input::text(self.catalog_number, MAX_DETAIL, "catalog_number")?,
            barcode: barcode.map(|barcode| barcode.to_string()),
            format: input::text(self.format, MAX_DETAIL, "format")?,
            genres,
            description: input::text(self.description, MAX_DESCRIPTION, "description")?,
            tracks,
            cover: None,
        })
    }
}

/// Form with the fields `release` (JSON) and `cover` (image, optional).
pub async fn create_manual(
    State(app): State<AppState>,
    extract::Multipart(mut form): extract::Multipart,
) -> Result<Json<Created>, ApiError> {
    let mut release = None;
    let mut image = None;
    while let Some(field) = form.next_field().await? {
        match field.name() {
            Some("release") => {
                let input: ManualInput = serde_json::from_slice(&field.bytes().await?)
                    .map_err(|_| ApiError::Invalid { field: "release" })?;
                release = Some(input.validate()?);
            }
            Some("cover") => image = Some(input::image(field).await?),
            _ => {}
        }
    }
    let mut release = release.ok_or(ApiError::Invalid { field: "release" })?;
    if let Some(image) = image {
        release.cover = Some(covers::store(&app.data_dir, image).await?);
    }
    let id = releases::create_manual(&app.db, &release).await?;
    Ok(Json(Created { id }))
}
