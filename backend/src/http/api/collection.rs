//! The collection of the signed-in user.

use axum::{Json, extract::State, http::StatusCode};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::{
    Created,
    covers::url as cover_url,
    extract::{self, Path},
    input::PurchaseInput,
    releases::ReleaseView,
};
use crate::{
    auth::CurrentUser,
    collection::{self, Condition, Purchase},
    covers::Size,
    error::ApiError,
    state::AppState,
};

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct CollectionEntry {
    id: i64,
    artist: String,
    title: String,
    year: Option<i64>,
    label: Option<String>,
    catalog_number: Option<String>,
    format: Option<String>,
    genres: Vec<String>,
    cover_url: Option<String>,
    purchase_date: Option<NaiveDate>,
    media_condition: Option<Condition>,
    created_at: i64,
}

pub async fn list(
    State(app): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<CollectionEntry>>, ApiError> {
    let entries = collection::list(&app.db, user.id).await?;
    let entries = entries.into_iter().map(|entry| CollectionEntry {
        id: entry.id,
        cover_url: cover_url(entry.release_id, entry.cover_path.as_deref(), Size::Small),
        artist: entry.artist,
        title: entry.title,
        year: entry.year,
        label: entry.label,
        catalog_number: entry.catalog_number,
        format: entry.format,
        genres: entry.genres.0,
        purchase_date: entry.purchase_date,
        media_condition: entry.media_condition,
        created_at: entry.created_at,
    });
    Ok(Json(entries.collect()))
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct CollectionInput {
    release_id: i64,
    #[serde(flatten)]
    purchase: PurchaseInput,
}

pub async fn add(
    State(app): State<AppState>,
    user: CurrentUser,
    extract::Json(input): extract::Json<CollectionInput>,
) -> Result<(StatusCode, Json<Created>), ApiError> {
    let purchase = input.purchase.validate()?;
    let mut tx = app.db.begin().await?;
    let id = collection::add(&mut tx, user.id, input.release_id, &purchase)
        .await?
        .ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Created { id })))
}

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct CollectionItem {
    id: i64,
    created_at: i64,
    purchase: Purchase,
    release: ReleaseView,
}

pub async fn show(
    State(app): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> Result<Json<CollectionItem>, ApiError> {
    let item = collection::find(&app.db, user.id, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(CollectionItem {
        id: item.id,
        created_at: item.created_at,
        purchase: item.purchase,
        release: ReleaseView::load(&app, user.id, item.release_id).await?,
    }))
}

pub async fn update(
    State(app): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
    extract::Json(input): extract::Json<PurchaseInput>,
) -> Result<StatusCode, ApiError> {
    let purchase = input.validate()?;
    found(collection::update(&app.db, user.id, id, &purchase).await?)
}

pub async fn delete(
    State(app): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    found(collection::delete(&app.db, user.id, id).await?)
}

/// Shops from earlier entries for the autocompletion.
pub async fn shops(
    State(app): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<String>>, ApiError> {
    Ok(Json(collection::shops(&app.db, user.id).await?))
}

pub fn found(found: bool) -> Result<StatusCode, ApiError> {
    if found {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::NotFound)
    }
}
