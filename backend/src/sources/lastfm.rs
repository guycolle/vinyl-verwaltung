//! Last.fm, texts about albums. <https://www.last.fm/api/show/album.getInfo>
//!
//! The API key is part of the URL. `Upstream` keeps it out of logs and cache keys.

use std::time::Duration;

use async_trait::async_trait;
use secrecy::SecretString;
use serde::Deserialize;

use super::{
    Description, DescriptionSource, Result, SourceError,
    upstream::{HttpFactory, Limit, Upstream, lifetime},
};
use crate::{config::Config, text};

/// The terms allow a few requests per second.
const LIMIT: Limit = Limit {
    per_minute: 60,
    burst: 5,
};
const MAX_CHARACTERS: usize = 1200;
/// Shorter texts are placeholders.
const MIN_CHARACTERS: usize = 60;
const CACHE: Duration = lifetime::SEARCH;

const ALBUM_NOT_FOUND: u32 = 6;
const INVALID_KEY: u32 = 10;
const SUSPENDED_KEY: u32 = 26;
const RATE_LIMIT_EXCEEDED: u32 = 29;

#[derive(Debug)]
pub struct LastFm {
    api: Upstream,
}

impl LastFm {
    pub fn new(http: &HttpFactory, config: &Config, key: SecretString) -> anyhow::Result<Self> {
        let api = http
            .service("lastfm", &config.endpoints.lastfm, LIMIT)?
            .with_secret_parameter("api_key", key);
        Ok(Self { api })
    }
}

/// Errors can also come with status 200.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Answer {
    Failure { error: u32, message: String },
    Album { album: Album },
}

impl Answer {
    /// A wrong key or an exceeded limit must not be remembered.
    fn is_final(&self) -> bool {
        match self {
            Self::Album { .. } => true,
            Self::Failure { error, .. } => *error == ALBUM_NOT_FOUND,
        }
    }
}

#[derive(Debug, Deserialize)]
struct Album {
    url: String,
    wiki: Option<Wiki>,
}

#[derive(Debug, Deserialize)]
struct Wiki {
    #[serde(default)]
    content: String,
    #[serde(default)]
    summary: String,
}

#[async_trait]
impl DescriptionSource for LastFm {
    fn name(&self) -> &'static str {
        "lastfm"
    }

    fn label(&self) -> String {
        "Last.fm".to_owned()
    }

    async fn describe(&self, artist: &str, title: &str) -> Result<Option<Description>> {
        let answer = self
            .api
            .get_json_if(
                "/",
                &[
                    ("method", "album.getinfo"),
                    ("artist", artist),
                    ("album", text::without_suffix(title)),
                    ("autocorrect", "1"),
                    ("format", "json"),
                ],
                CACHE,
                Answer::is_final,
            )
            .await;
        let service = self.api.name;
        let album = match answer {
            Ok(Answer::Album { album }) => album,
            Ok(Answer::Failure { error, .. }) if error == ALBUM_NOT_FOUND => return Ok(None),
            Err(SourceError::NotFound { .. }) => return Ok(None),
            Ok(Answer::Failure { error, message }) => {
                return Err(match error {
                    INVALID_KEY | SUSPENDED_KEY => SourceError::Unauthorized { service },
                    RATE_LIMIT_EXCEEDED => SourceError::Busy { service },
                    _ => self.api.unavailable(format!("error {error}: {message}")),
                });
            }
            Err(error) => return Err(error),
        };
        let text = album.wiki.and_then(|wiki| {
            [wiki.content, wiki.summary]
                .iter()
                .map(|raw| text::excerpt(&plain_text(raw), MAX_CHARACTERS))
                .find(|text| text.chars().count() >= MIN_CHARACTERS)
        });
        Ok(text.map(|text| Description {
            text,
            language: "en",
            url: Some(album.url),
        }))
    }
}

/// Removes the link and the licence note at the end and decodes entities.
fn plain_text(raw: &str) -> String {
    let raw = raw
        .split("<a href=\"https://www.last.fm/")
        .next()
        .unwrap_or(raw);
    let mut text = String::new();
    let mut in_tag = false;
    for c in raw.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    let text = text
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    let paragraphs: Vec<_> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    paragraphs.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::testing::{MockService, Reply};

    async fn client() -> (MockService, LastFm) {
        let mock = MockService::start().await;
        let (http, config) = mock.setup().await;
        let key = config.lastfm_api_key.clone().unwrap();
        (mock, LastFm::new(&http, &config, key).unwrap())
    }

    #[tokio::test]
    async fn describes_an_album() {
        let (mock, lastfm) = client().await;
        mock.reply("/", include_str!("../../tests/fixtures/lastfm/album.json"));
        let description = lastfm
            .describe("Radiohead", "OK Computer (Remastered)")
            .await
            .unwrap()
            .unwrap();
        assert!(
            description
                .text
                .starts_with("OK Computer is the third album"),
            "{}",
            description.text
        );
        assert!(
            description
                .text
                .contains("\"Paranoid Android\", \"Karma Police\"")
        );
        for unwanted in ["Read more", "User-contributed", "&quot;", "<a"] {
            assert!(!description.text.contains(unwanted), "{unwanted}");
        }
        assert!(description.text.chars().count() <= MAX_CHARACTERS);
        assert!(
            description.text.ends_with(['.', '!', '?']),
            "{}",
            description.text
        );
        assert_eq!(
            description.url.as_deref(),
            Some("https://www.last.fm/music/Radiohead/OK+Computer")
        );
        let query = &mock.requests()[0].query;
        assert_eq!(
            (query["album"].as_str(), query["api_key"].as_str()),
            ("OK Computer", "lastfm-key")
        );
    }

    #[tokio::test]
    async fn accepts_albums_without_a_text() {
        let (mock, lastfm) = client().await;
        mock.reply(
            "/",
            r#"{"album":{"name":"x","artist":"y","url":"https://www.last.fm/music/y/x"}}"#,
        );
        assert_eq!(lastfm.describe("y", "x").await.unwrap(), None);
    }

    #[tokio::test]
    async fn understands_errors() {
        let failure = |code: u32| format!(r#"{{"error":{code},"message":"text"}}"#);
        for (status, code) in [(200, 6), (400, 6), (404, 6)] {
            let (mock, lastfm) = client().await;
            mock.reply_in_turn("/", vec![Reply::status(status, failure(code))]);
            assert_eq!(
                lastfm.describe("a", "b").await.unwrap(),
                None,
                "status {status}"
            );
        }
        let (mock, lastfm) = client().await;
        mock.reply("/", failure(10));
        assert!(matches!(
            lastfm.describe("a", "b").await,
            Err(SourceError::Unauthorized { .. })
        ));
        // The same request again: the wrong key was not remembered.
        mock.reply("/", include_str!("../../tests/fixtures/lastfm/album.json"));
        assert!(lastfm.describe("a", "b").await.unwrap().is_some());
        mock.reply("/", failure(29));
        assert!(matches!(
            lastfm.describe("a", "c").await,
            Err(SourceError::Busy { .. })
        ));
    }
}
