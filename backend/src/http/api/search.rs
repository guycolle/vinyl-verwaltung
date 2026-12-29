//! Search in the external databases.

use axum::{Json, extract::State};
use serde::{Deserialize, Serialize};

use super::{
    extract::{Path, Query},
    input,
};
use crate::{
    auth::CurrentUser,
    barcode::Barcode,
    catalog::{self, Album},
    error::ApiError,
    sources::{Filter, Pressing},
    state::AppState,
};

const MAX_TERM: usize = 200;

#[derive(Debug, Deserialize)]
pub struct BarcodeQuery {
    barcode: String,
}

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct PressingList {
    pressings: Vec<Pressing>,
    /// There are more pressings than listed.
    truncated: bool,
}

pub async fn by_barcode(
    State(app): State<AppState>,
    user: CurrentUser,
    Query(query): Query<BarcodeQuery>,
) -> Result<Json<PressingList>, ApiError> {
    let barcode: Barcode = query
        .barcode
        .parse()
        .map_err(|_| ApiError::Invalid { field: "barcode" })?;
    let pressings = catalog::find_by_barcode(&app, user.id, &barcode).await?;
    Ok(Json(PressingList {
        pressings,
        truncated: false,
    }))
}

#[derive(Debug, Deserialize)]
pub struct TextQuery {
    artist: Option<String>,
    title: Option<String>,
    catalog_number: Option<String>,
    genre: Option<String>,
    year: Option<i32>,
    /// Only counts without a text. Starts with 1.
    page: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct AlbumList {
    albums: Vec<Album>,
    /// Not set on the last page.
    next_page: Option<u32>,
}

pub async fn by_text(
    State(app): State<AppState>,
    user: CurrentUser,
    Query(query): Query<TextQuery>,
) -> Result<Json<AlbumList>, ApiError> {
    let page = query.page.unwrap_or(1).max(1);
    let term = |value, field| input::text(value, MAX_TERM, field).map(Option::unwrap_or_default);
    let query = catalog::Query {
        artist: term(query.artist, "artist")?,
        title: term(query.title, "title")?,
        catalog_number: term(query.catalog_number, "catalog_number")?,
        filter: Filter {
            genre: term(query.genre, "genre")?,
            year: input::year(query.year, "year")?,
        },
    };
    if query == catalog::Query::default() {
        return Err(ApiError::Invalid { field: "title" });
    }
    let found = catalog::find_albums(&app, user.id, &query, page).await?;
    Ok(Json(AlbumList {
        albums: found.items,
        next_page: found.has_more.then_some(page + 1),
    }))
}

#[derive(Debug, Deserialize)]
pub struct PressingsQuery {
    catalog_number: Option<String>,
}

pub async fn pressings(
    State(app): State<AppState>,
    user: CurrentUser,
    Path(master_id): Path<u32>,
    Query(query): Query<PressingsQuery>,
) -> Result<Json<PressingList>, ApiError> {
    let catalog_number = query.catalog_number.unwrap_or_default();
    let found = catalog::pressings(&app, user.id, master_id.into(), &catalog_number).await?;
    Ok(Json(PressingList {
        pressings: found.items,
        truncated: found.truncated,
    }))
}
