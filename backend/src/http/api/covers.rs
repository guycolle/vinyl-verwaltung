use axum::{
    body::Body,
    extract::State,
    http::{HeaderValue, Response, header},
};

use super::extract::Path;
use crate::{covers, error::ApiError, releases, state::AppState};

/// Address of a cover. It changes with the content, so clients never see an old one.
pub fn url(release_id: i64, cover: Option<&str>) -> Option<String> {
    cover.map(|name| {
        let version = name.trim_end_matches(".jpg");
        format!("/api/releases/{release_id}/cover?v={version}")
    })
}

pub async fn show(
    State(app): State<AppState>,
    Path(release_id): Path<i64>,
) -> Result<Response<Body>, ApiError> {
    let release = releases::find(&app.db, release_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let name = release.cover_path.ok_or(ApiError::NotFound)?;
    let bytes = match tokio::fs::read(covers::path(&app.data_dir, &name)).await {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            tracing::warn!(release_id, "the cover file is missing");
            return Err(ApiError::NotFound);
        }
        Err(error) => {
            return Err(anyhow::Error::new(error)
                .context("cannot read a cover")
                .into());
        }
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
