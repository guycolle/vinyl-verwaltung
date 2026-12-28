//! Clients for the external services, one module per service.
//!
//! The rest of the app only knows the traits in this file.

mod cache;
mod discogs;
mod images;
mod lastfm;
mod musicbrainz;
#[cfg(test)]
mod testing;
mod upstream;
mod wikipedia;

use std::{fmt::Debug, sync::Arc};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

pub use cache::delete_expired as delete_expired_cache;

use crate::{barcode::Barcode, config::Config};

/// Why a service did not deliver.
#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("{service} does not know the requested record")]
    NotFound { service: &'static str },
    #[error("{service} is busy")]
    Busy { service: &'static str },
    #[error("{service} rejected the credentials")]
    Unauthorized { service: &'static str },
    #[error("{service} failed: {reason}")]
    Unavailable {
        service: &'static str,
        reason: String,
    },
}

type Result<T> = std::result::Result<T, SourceError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub enum Source {
    Discogs,
    Musicbrainz,
}

/// One pressing in a list of search results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct Pressing {
    pub source: Source,
    pub id: String,
    /// Discogs groups all pressings of an album under a master.
    pub master_id: Option<i64>,
    pub artist: String,
    pub title: String,
    pub year: Option<i64>,
    pub country: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub format: Option<String>,
    pub is_vinyl: bool,
    pub thumbnail_url: Option<String>,
    /// Same catalog number as the one that was searched for.
    pub matches_catalog_number: bool,
    /// The user already owns this pressing.
    pub in_collection: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub position: String,
    pub title: String,
    pub duration: Option<String>,
}

/// Everything about one pressing.
#[derive(Debug, Clone, PartialEq)]
pub struct ReleaseDetails {
    pub discogs_release_id: Option<i64>,
    pub discogs_master_id: Option<i64>,
    pub musicbrainz_release_id: Option<String>,
    pub artist: String,
    pub title: String,
    pub year: Option<i64>,
    pub country: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub barcode: Option<String>,
    pub format: Option<String>,
    pub genres: Vec<String>,
    pub styles: Vec<String>,
    pub tracks: Vec<Track>,
    pub cover_url: Option<String>,
    /// The unchanged answer of the source.
    pub raw: serde_json::Value,
}

/// A database of record releases.
#[async_trait]
pub trait ReleaseDatabase: Debug + Send + Sync {
    async fn find_by_barcode(&self, barcode: &Barcode) -> Result<Vec<Pressing>>;
    /// Vinyl only.
    async fn find_by_title(&self, artist: &str, title: &str) -> Result<Vec<Pressing>>;
    /// Vinyl only.
    async fn find_by_catalog_number(&self, number: &str) -> Result<Vec<Pressing>>;
    async fn release(&self, id: &str) -> Result<ReleaseDetails>;
}

/// Pressings of one album.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pressings {
    pub items: Vec<Pressing>,
    /// There are more than we loaded.
    pub truncated: bool,
}

/// Discogs additionally knows all pressings of an album.
#[async_trait]
pub trait DiscogsDatabase: ReleaseDatabase {
    /// Vinyl only.
    async fn pressings(&self, master_id: i64) -> Result<Pressings>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    pub text: String,
    /// ISO 639-1.
    pub language: &'static str,
    /// Where the text comes from. Required by the licence of Wikipedia and Last.fm.
    pub url: Option<String>,
}

/// A source of texts about albums.
#[async_trait]
pub trait DescriptionSource: Debug + Send + Sync {
    /// Value for `releases.description_source`.
    fn name(&self) -> &'static str;
    async fn describe(&self, artist: &str, title: &str) -> Result<Option<Description>>;
}

/// Downloads covers.
#[async_trait]
pub trait ImageSource: Debug + Send + Sync {
    async fn download(&self, url: &str) -> Result<Vec<u8>>;
}

/// All services except OpenRouter, which has limits per user.
#[derive(Debug, Clone)]
pub struct Sources {
    pub discogs: Arc<dyn DiscogsDatabase>,
    pub musicbrainz: Arc<dyn ReleaseDatabase>,
    /// In the order in which they are asked.
    pub descriptions: Vec<Arc<dyn DescriptionSource>>,
    pub images: Arc<dyn ImageSource>,
}

impl Sources {
    pub fn new(config: &Config, db: &SqlitePool) -> anyhow::Result<Self> {
        let http = upstream::HttpFactory::new(config, db.clone())?;
        let mut descriptions: Vec<Arc<dyn DescriptionSource>> = Vec::new();
        let wikipedia = |language| wikipedia::Wikipedia::new(&http, config, language).map(Arc::new);
        // The interface is in German. Last.fm rarely has German texts, but it matches artist and
        // title exactly, so it comes before the English Wikipedia.
        descriptions.push(wikipedia("de")?);
        if let Some(key) = &config.lastfm_api_key {
            descriptions.push(Arc::new(lastfm::LastFm::new(&http, config, key.clone())?));
        }
        descriptions.push(wikipedia("en")?);
        Ok(Self {
            discogs: Arc::new(discogs::Discogs::new(&http, config)?),
            musicbrainz: Arc::new(musicbrainz::MusicBrainz::new(&http, config)?),
            descriptions,
            images: Arc::new(images::Images::new(&http, config)?),
        })
    }
}
