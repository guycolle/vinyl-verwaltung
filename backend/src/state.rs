//! State shared by all request handlers.

use std::sync::Arc;

use sqlx::SqlitePool;

use crate::{config::Config, data_dir::DataDir};

pub type AppState = Arc<App>;

#[derive(Debug)]
pub struct App {
    pub config: Config,
    pub data_dir: DataDir,
    pub db: SqlitePool,
}
