//! The wishlist of the signed-in user.

use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};

use super::{
    Created,
    collection::found,
    covers::url as cover_url,
    extract::{self, Path},
    input::{self, PurchaseInput},
};
use crate::{
    ai,
    auth::CurrentUser,
    covers::Size,
    error::ApiError,
    releases::{self, Release},
    sources::{Shop, SourceError, WantedRecord},
    state::{App, AppState},
    wishlist,
};

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct WishlistEntry {
    id: i64,
    release_id: i64,
    artist: String,
    title: String,
    year: Option<i64>,
    label: Option<String>,
    catalog_number: Option<String>,
    format: Option<String>,
    genres: Vec<String>,
    cover_url: Option<String>,
    notes: Option<String>,
    created_at: i64,
}

pub async fn list(
    State(app): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<WishlistEntry>>, ApiError> {
    let entries = wishlist::list(&app.db, user.id).await?;
    let entries = entries.into_iter().map(|entry| WishlistEntry {
        id: entry.id,
        release_id: entry.release_id,
        cover_url: cover_url(entry.release_id, entry.cover_path.as_deref(), Size::Small),
        artist: entry.artist,
        title: entry.title,
        year: entry.year,
        label: entry.label,
        catalog_number: entry.catalog_number,
        format: entry.format,
        genres: entry.genres.0,
        notes: entry.notes,
        created_at: entry.created_at,
    });
    Ok(Json(entries.collect()))
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, optional_fields = nullable))]
pub struct WishlistInput {
    release_id: i64,
    notes: Option<String>,
}

pub async fn add(
    State(app): State<AppState>,
    user: CurrentUser,
    extract::Json(input): extract::Json<WishlistInput>,
) -> Result<(StatusCode, Json<Created>), ApiError> {
    let notes = input::notes(input.notes)?;
    let id = wishlist::add(&app.db, user.id, input.release_id, notes.as_deref())
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok((StatusCode::CREATED, Json(Created { id })))
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct NotesInput {
    notes: Option<String>,
}

pub async fn update(
    State(app): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
    extract::Json(input): extract::Json<NotesInput>,
) -> Result<StatusCode, ApiError> {
    let notes = input::notes(input.notes)?;
    found(wishlist::update(&app.db, user.id, id, notes.as_deref()).await?)
}

pub async fn delete(
    State(app): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    found(wishlist::delete(&app.db, user.id, id).await?)
}

/// Moves the entry into the collection.
pub async fn purchase(
    State(app): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
    extract::Json(input): extract::Json<PurchaseInput>,
) -> Result<(StatusCode, Json<Created>), ApiError> {
    let purchase = input.validate()?;
    let id = wishlist::purchase(&app.db, user.id, id, &purchase)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok((StatusCode::CREATED, Json(Created { id })))
}

/// Copies for sale at Discogs.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct OffersView {
    /// Of exactly this pressing.
    count: i64,
    lowest_price_cents: Option<i64>,
    currency: Option<String>,
    url: String,
    /// Not set if there is only one pressing.
    all_pressings_url: Option<String>,
}

/// `null` if Discogs does not know the record.
pub async fn offers(
    State(app): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> Result<Json<Option<OffersView>>, ApiError> {
    let release = wanted(&app, user.id, id).await?;
    let Some(discogs_id) = release.discogs_release_id else {
        return Ok(Json(None));
    };
    let currency = input::DEFAULT_CURRENCY;
    let offers = match app.sources.discogs.offers(discogs_id, currency).await {
        Ok(offers) => offers,
        Err(SourceError::NotFound { .. }) => return Ok(Json(None)),
        Err(error) => return Err(error.into()),
    };
    let (lowest_price_cents, currency) = offers
        .lowest_price
        .map(|price| (price.cents, price.currency))
        .unzip();
    Ok(Json(Some(OffersView {
        count: offers.count,
        lowest_price_cents,
        currency,
        url: format!("https://www.discogs.com/sell/release/{discogs_id}"),
        all_pressings_url: release
            .discogs_master_id
            .map(|id| format!("https://www.discogs.com/sell/list?master_id={id}&format=Vinyl")),
    })))
}

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct ShopList {
    shops: Vec<Shop>,
}

/// Searches the web. `POST`, because every call has a price.
pub async fn find_shops(
    State(app): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> Result<Json<ShopList>, ApiError> {
    let release = wanted(&app, user.id, id).await?;
    let record = WantedRecord {
        artist: &release.artist,
        title: &release.title,
        label: release.label.as_deref(),
        catalog_number: release.catalog_number.as_deref(),
    };
    let shops = ai::find_shops(&app, user.id, &record).await?;
    Ok(Json(ShopList { shops }))
}

async fn wanted(app: &App, user_id: i64, id: i64) -> Result<Release, ApiError> {
    let release_id = wishlist::release_id(&app.db, user_id, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    releases::find(&app.db, release_id)
        .await?
        .ok_or(ApiError::NotFound)
}
