use axum::{Json, extract::State};
use serde::Serialize;

use crate::{auth::CurrentUser, error::ApiError, state::AppState, users};

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct Me {
    display_name: String,
    email: String,
    /// Send as `X-CSRF-Token` with every writing request.
    csrf_token: String,
}

pub async fn show(State(app): State<AppState>, user: CurrentUser) -> Result<Json<Me>, ApiError> {
    let record = users::find(&app.db, user.id)
        .await?
        .ok_or(ApiError::Unauthorized)?;
    Ok(Json(Me {
        display_name: record.display_name,
        email: record.email,
        csrf_token: user.csrf_token.to_string(),
    }))
}
