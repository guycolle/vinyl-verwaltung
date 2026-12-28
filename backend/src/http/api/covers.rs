//! Cover images. They are only visible with a session, like everything else.

use axum::{
    body::Body,
    extract::State,
    http::{HeaderValue, Response, header},
};
use serde::Deserialize;

use super::extract::{Path, Query};
use crate::{
    covers::{self, Size},
    error::ApiError,
    releases,
    state::AppState,
};

/// Address of a cover. It changes with the content, so clients never see an old one.
pub fn url(release_id: i64, cover: Option<&str>, size: Size) -> Option<String> {
    let version = cover?.trim_end_matches(".jpg");
    let size = match size {
        Size::Large => "",
        Size::Small => "&small=true",
    };
    Some(format!(
        "/api/releases/{release_id}/cover?v={version}{size}"
    ))
}

#[derive(Debug, Deserialize)]
pub struct CoverQuery {
    #[serde(default)]
    small: bool,
}

pub async fn show(
    State(app): State<AppState>,
    Path(release_id): Path<i64>,
    Query(query): Query<CoverQuery>,
) -> Result<Response<Body>, ApiError> {
    let release = releases::find(&app.db, release_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let name = release.cover_path.ok_or(ApiError::NotFound)?;
    let size = if query.small {
        Size::Small
    } else {
        Size::Large
    };
    let Some(bytes) = covers::load(&app.data_dir, &name, size).await? else {
        tracing::warn!(release_id, "the cover file is missing");
        return Err(ApiError::NotFound);
    };
    let mut response = Response::new(Body::from(bytes));
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("image/jpeg"));
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=31536000, immutable"),
    );
    Ok(response)
}
