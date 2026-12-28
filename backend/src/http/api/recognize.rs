//! Recognition of an album on a photo.

use axum::{Json, extract::State};
use serde::Serialize;

use super::{extract, input};
use crate::{ai, auth::CurrentUser, error::ApiError, images, state::AppState};

/// Larger images cost more without better results.
const MAX_EDGE: u32 = 1024;

/// Search terms for the databases. The user can correct them.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct RecognitionView {
    artist: Option<String>,
    title: Option<String>,
    label: Option<String>,
    catalog_number: Option<String>,
    visible_text: Option<String>,
    /// From 0 to 1.
    confidence: f64,
    /// Calls that the user still has today.
    remaining: i64,
}

/// Form with the field `photo`. The photo is not stored.
pub async fn photo(
    State(app): State<AppState>,
    user: CurrentUser,
    extract::Multipart(mut form): extract::Multipart,
) -> Result<Json<RecognitionView>, ApiError> {
    let mut photo = None;
    while let Some(field) = form.next_field().await? {
        if field.name() == Some("photo") {
            photo = Some(input::image(field).await?);
        }
    }
    let photo = photo.ok_or(ApiError::Invalid { field: "photo" })?;
    // Also removes the metadata with the place where the photo was taken.
    let jpeg = images::to_jpeg(photo, MAX_EDGE).await?;
    let recognition = ai::recognize(&app, user.id, &jpeg).await?;
    Ok(Json(RecognitionView {
        artist: recognition.artist,
        title: recognition.title,
        label: recognition.label,
        catalog_number: recognition.catalog_number,
        visible_text: recognition.visible_text,
        confidence: recognition.confidence,
        remaining: ai::remaining(&app, user.id).await?,
    }))
}
