//! JSON API below `/api`. Every route needs a session, see `auth::guard`.

use axum::{Json, Router, extract::State, routing::get};
use serde::Serialize;

use crate::{auth::CurrentUser, error::ApiError, state::AppState, users};

pub fn routes() -> Router<AppState> {
    Router::new().route("/me", get(me))
}

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
struct Me {
    display_name: String,
    email: String,
    /// Send as `X-CSRF-Token` with every writing request.
    csrf_token: String,
}

async fn me(State(app): State<AppState>, user: CurrentUser) -> Result<Json<Me>, ApiError> {
    let record = users::find(&app.db, user.id)
        .await?
        .ok_or(ApiError::Unauthorized)?;
    Ok(Json(Me {
        display_name: record.display_name,
        email: record.email,
        csrf_token: user.csrf_token.to_string(),
    }))
}
