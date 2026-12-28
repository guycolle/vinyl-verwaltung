//! Serves the frontend build that is embedded into the binary.

use axum::{
    body::Body,
    http::{HeaderMap, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use rust_embed::{Embed, EmbeddedFile};

use crate::error::ApiError;

#[derive(Embed)]
#[folder = "../frontend/dist"]
#[allow_missing = true]
pub struct Frontend;

const INDEX: &str = "index.html";
/// Vite puts a content hash into these file names, so they never change.
const HASHED_ASSETS: &str = "assets/";

pub async fn serve<F: Embed>(method: Method, uri: Uri, headers: HeaderMap) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return ApiError::MethodNotAllowed.into_response();
    }
    let path = uri.path().trim_start_matches('/');
    if let Some(file) = F::get(path) {
        return respond(path, file, &headers);
    }
    // Paths of the single-page app have no file extension. Anything else is a missing file, and
    // answering with HTML would only hide the mistake.
    let is_page = !path.rsplit('/').next().unwrap_or_default().contains('.');
    match F::get(INDEX) {
        Some(index) if is_page => respond(INDEX, index, &headers),
        _ => (StatusCode::NOT_FOUND, "Not found").into_response(),
    }
}

fn respond(path: &str, file: EmbeddedFile, request_headers: &HeaderMap) -> Response {
    let etag = format!("\"{}\"", hex(&file.metadata.sha256_hash()));
    let cache_control = if path.starts_with(HASHED_ASSETS) {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let caching = [
        (header::ETAG, etag.clone()),
        (header::CACHE_CONTROL, cache_control.to_owned()),
    ];

    let unchanged = request_headers
        .get(header::IF_NONE_MATCH)
        .is_some_and(|value| value.as_bytes() == etag.as_bytes());
    if unchanged {
        return (StatusCode::NOT_MODIFIED, caching).into_response();
    }
    let content_type = [(header::CONTENT_TYPE, content_type(path))];
    (caching, content_type, Body::from(file.data)).into_response()
}

fn content_type(path: &str) -> String {
    if path.ends_with(".webmanifest") {
        return "application/manifest+json".to_owned();
    }
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    if mime.type_() == mime_guess::mime::TEXT || mime.subtype() == mime_guess::mime::JAVASCRIPT {
        format!("{}; charset=utf-8", mime.essence_str())
    } else {
        mime.essence_str().to_owned()
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
