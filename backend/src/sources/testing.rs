//! Helpers for the unit tests of the clients.

#[path = "../../tests/api/support/service.rs"]
#[allow(dead_code)]
mod service;

use std::{collections::HashMap, time::Duration};

pub use service::{MockService, Reply};

use super::upstream::HttpFactory;
use crate::config::Config;

impl MockService {
    /// Everything a client needs, with this service in place of all real ones.
    pub async fn setup(&self) -> (HttpFactory, Config) {
        let vars = HashMap::from([
            ("APP_URL", "https://vinyl.example.com"),
            ("ENTRA_TENANT_ID", "aaaaaaaa-0000-0000-0000-000000000001"),
            ("ENTRA_CLIENT_ID", "bbbbbbbb-0000-0000-0000-000000000002"),
            ("ENTRA_CLIENT_SECRET", "secret"),
            ("ALLOWED_USERS", "anna@example.com"),
            ("SESSION_SECRET", "0123456789abcdef0123456789abcdef"),
            ("OPENROUTER_API_KEY", "openrouter-key"),
            ("OPENROUTER_MODEL", "vendor/vision-model"),
            ("DISCOGS_TOKEN", "discogs-token"),
            ("LASTFM_API_KEY", "lastfm-key"),
        ]);
        let mut config =
            Config::from_lookup(|name| vars.get(name).map(|v| (*v).to_owned())).unwrap();
        let endpoints = &mut config.endpoints;
        for url in [
            &mut endpoints.discogs,
            &mut endpoints.musicbrainz,
            &mut endpoints.cover_art,
            &mut endpoints.lastfm,
            &mut endpoints.openrouter,
        ] {
            self.url.clone_into(url);
        }
        endpoints.wikipedia = format!("{}/{{lang}}", self.url);
        endpoints.image_hosts = vec!["127.0.0.1".to_owned()];
        endpoints.backoff = Duration::from_millis(5);

        // One connection, because every connection has its own database in memory.
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!().run(&db).await.unwrap();
        (HttpFactory::new(&config, db).unwrap(), config)
    }
}
