//! Clients for the external services, one module per service.
//!
//! The rest of the app only knows the traits in this file.

mod cache;
mod discogs;
mod images;
mod lastfm;
mod musicbrainz;
mod openrouter;
#[cfg(test)]
mod testing;
mod upstream;
mod wikipedia;

use std::{fmt::Debug, sync::Arc};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

pub use cache::delete_expired as delete_expired_cache;
pub use upstream::lifetime;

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
    /// Our request is wrong or not allowed, so a repetition does not help.
    #[error("{service} rejected the request: {reason}")]
    Rejected {
        service: &'static str,
        reason: String,
    },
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

/// Narrows a search. Only Discogs knows these genres.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// Name at Discogs, for example `Folk, World, & Country`. Empty for all.
    pub genre: String,
    pub year: Option<i32>,
}

impl Filter {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// A database of record releases.
#[async_trait]
pub trait ReleaseDatabase: Debug + Send + Sync {
    async fn find_by_barcode(&self, barcode: &Barcode) -> Result<Vec<Pressing>>;
    /// Vinyl only.
    async fn find_by_title(
        &self,
        artist: &str,
        title: &str,
        filter: &Filter,
    ) -> Result<Vec<Pressing>>;
    /// Vinyl only.
    async fn find_by_catalog_number(&self, number: &str, filter: &Filter) -> Result<Vec<Pressing>>;
    async fn release(&self, id: &str) -> Result<ReleaseDetails>;
}

/// Pressings of one album.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pressings {
    pub items: Vec<Pressing>,
    /// There are more than we loaded.
    pub truncated: bool,
}

/// An album without its pressings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Master {
    pub id: i64,
    pub artist: String,
    pub title: String,
    /// Of the first pressing.
    pub year: Option<i64>,
    pub thumbnail_url: Option<String>,
}

/// One page of a list of albums.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Masters {
    pub items: Vec<Master>,
    pub has_more: bool,
}

/// Copies of a pressing that are for sale at Discogs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offers {
    pub count: i64,
    pub lowest_price: Option<Price>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Price {
    pub cents: i64,
    pub currency: String,
}

/// Discogs additionally knows all pressings of an album.
#[async_trait]
pub trait DiscogsDatabase: ReleaseDatabase {
    /// Vinyl only.
    async fn pressings(&self, master_id: i64) -> Result<Pressings>;
    /// Albums on vinyl, without knowing the artist or the title. The first page is 1.
    async fn browse(&self, filter: &Filter, page: u32) -> Result<Masters>;
    /// What is for sale on the marketplace right now, with prices in this currency.
    async fn offers(&self, release_id: i64, currency: &str) -> Result<Offers>;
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
    /// Name for people.
    fn label(&self) -> String;
    async fn describe(&self, artist: &str, title: &str) -> Result<Option<Description>>;
}

/// Downloads covers.
#[async_trait]
pub trait ImageSource: Debug + Send + Sync {
    async fn download(&self, url: &str) -> Result<Vec<u8>>;
}

/// What a language model read on a photo. Only used as search terms.
#[derive(Debug, Clone, PartialEq)]
pub struct Recognition {
    pub artist: Option<String>,
    pub title: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub visible_text: Option<String>,
    /// From 0 to 1.
    pub confidence: f64,
}

/// Everything a language model may use for a description.
#[derive(Debug, Clone, Serialize)]
pub struct Facts<'a> {
    pub artist: &'a str,
    pub title: &'a str,
    pub year: Option<i64>,
    pub country: Option<&'a str>,
    pub label: Option<&'a str>,
    pub format: Option<&'a str>,
    pub genres: &'a [String],
    pub styles: &'a [String],
    pub tracks: Vec<&'a str>,
}

/// The record for which shops are wanted.
#[derive(Debug, Clone, Serialize)]
pub struct WantedRecord<'a> {
    pub artist: &'a str,
    pub title: &'a str,
    pub label: Option<&'a str>,
    pub catalog_number: Option<&'a str>,
}

/// A page of a shop that offers the wanted record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct Shop {
    pub name: String,
    pub url: String,
    /// The search engine really returned this page. Otherwise the model may have made it up.
    pub is_confirmed: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub struct Usage {
    #[serde(default)]
    pub prompt_tokens: u32,
    #[serde(default)]
    pub completion_tokens: u32,
}

/// The model answered, but not in the required form.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unusable answer: {0}")]
pub struct Malformed(pub String);

/// Result of a paid call. It has a price even if the answer is unusable.
#[derive(Debug)]
pub struct Completion<T> {
    pub usage: Usage,
    pub answer: std::result::Result<T, Malformed>,
}

impl<T> Completion<T> {
    fn and_then<U>(
        self,
        check: impl FnOnce(T) -> std::result::Result<U, Malformed>,
    ) -> Completion<U> {
        Completion {
            usage: self.usage,
            answer: self.answer.and_then(check),
        }
    }
}

/// A language model that can read images. Use it through `crate::ai`, which enforces the limit.
#[async_trait]
pub trait LanguageModel: Debug + Send + Sync {
    fn model(&self) -> &str;
    async fn recognize(&self, jpeg: &[u8]) -> Result<Completion<Recognition>>;
    async fn describe(&self, facts: &Facts<'_>) -> Result<Completion<String>>;
    /// Searches the web.
    async fn find_shops(&self, record: &WantedRecord<'_>) -> Result<Completion<Vec<Shop>>>;
}

#[derive(Debug, Clone)]
pub struct Sources {
    pub discogs: Arc<dyn DiscogsDatabase>,
    pub musicbrainz: Arc<dyn ReleaseDatabase>,
    /// In the order in which they are asked.
    pub descriptions: Vec<Arc<dyn DescriptionSource>>,
    pub images: Arc<dyn ImageSource>,
    pub language_model: Arc<dyn LanguageModel>,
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
            language_model: Arc::new(openrouter::OpenRouter::new(&http, config)?),
        })
    }
}
