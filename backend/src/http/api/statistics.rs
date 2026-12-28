use axum::{Json, extract::State};

use crate::{
    auth::CurrentUser,
    error::ApiError,
    state::AppState,
    statistics::{self, Statistics},
};

pub async fn show(
    State(app): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Statistics>, ApiError> {
    Ok(Json(statistics::load(&app.db, user.id).await?))
}
