//! State shared by all request handlers.

use std::sync::Arc;

use sqlx::SqlitePool;

use crate::{
    auth::{OidcClient, RequestLimits},
    config::Config,
    data_dir::DataDir,
    db,
    sources::Sources,
};

pub type AppState = Arc<App>;

#[derive(Debug)]
pub struct App {
    pub config: Config,
    pub data_dir: DataDir,
    pub db: SqlitePool,
    pub oidc: OidcClient,
    pub limits: RequestLimits,
    pub sources: Sources,
}

impl App {
    /// Prepares the data directory, opens the database and sets up all clients.
    pub async fn start(config: Config) -> anyhow::Result<AppState> {
        let data_dir = DataDir::prepare(&config.data_dir).await?;
        let db = db::open(data_dir.root()).await?;
        Ok(Arc::new(Self {
            oidc: OidcClient::new(&config)?,
            limits: RequestLimits::default(),
            sources: Sources::new(&config, &db)?,
            config,
            data_dir,
            db,
        }))
    }
}
