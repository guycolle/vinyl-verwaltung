//! JSON API below `/api`. Every route needs a session, see `auth::guard`.

mod collection;
mod covers;
mod extract;
mod input;
mod me;
mod recognize;
mod releases;
mod search;
mod statistics;
mod wishlist;

use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{get, post, put},
};
use serde::Serialize;

use crate::state::AppState;

/// 10 MB for the image, and some room for the other fields of the form.
const MAX_UPLOAD_BYTES: usize = input::MAX_IMAGE_BYTES + 256 * 1024;

pub fn routes() -> Router<AppState> {
    let uploads = Router::new()
        .route("/releases/manual", post(releases::create_manual))
        .route("/recognize", post(recognize::photo))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES));
    Router::new()
        .route("/me", get(me::show))
        .route("/search/barcode", get(search::by_barcode))
        .route("/search/text", get(search::by_text))
        .route("/masters/{id}/pressings", get(search::pressings))
        .route("/releases/import", post(releases::import))
        .route("/releases/{id}", get(releases::show))
        .route("/releases/{id}/description", post(releases::describe))
        .route("/releases/{id}/cover", get(covers::show))
        .route("/collection", get(collection::list).post(collection::add))
        .route("/collection/shops", get(collection::shops))
        .route(
            "/collection/{id}",
            put(collection::update)
                .get(collection::show)
                .delete(collection::delete),
        )
        .route("/statistics", get(statistics::show))
        .route("/wishlist", get(wishlist::list).post(wishlist::add))
        .route(
            "/wishlist/{id}",
            put(wishlist::update).delete(wishlist::delete),
        )
        .route("/wishlist/{id}/purchase", post(wishlist::purchase))
        .route("/wishlist/{id}/offers", get(wishlist::offers))
        .route("/wishlist/{id}/shops", post(wishlist::find_shops))
        .merge(uploads)
}

/// The ID of a new record.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
struct Created {
    id: i64,
}
