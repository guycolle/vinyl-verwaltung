//! MusicBrainz, the fallback for releases that Discogs does not know.
//! <https://musicbrainz.org/doc/MusicBrainz_API>
//!
//! No key, but at most one request per second and a User-Agent with name and version.
//! Covers come from the Cover Art Archive. <https://musicbrainz.org/doc/Cover_Art_Archive/API>

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use super::{
    Filter, Pressing, ReleaseDatabase, ReleaseDetails, Result, Source, Track,
    upstream::{HttpFactory, Limit, Upstream, lifetime},
};
use crate::{barcode::Barcode, config::Config};

const LIMIT: Limit = Limit {
    per_minute: 60,
    burst: 1,
};
const INCLUDES: &str = "artist-credits+labels+recordings+release-groups+genres";

#[derive(Debug)]
pub struct MusicBrainz {
    api: Upstream,
    cover_art: String,
}

impl MusicBrainz {
    pub fn new(http: &HttpFactory, config: &Config) -> anyhow::Result<Self> {
        Ok(Self {
            api: http.with_contact().service(
                "musicbrainz",
                &config.endpoints.musicbrainz,
                LIMIT,
            )?,
            cover_art: config.endpoints.cover_art.clone(),
        })
    }

    async fn search(&self, query: &str) -> Result<Vec<Pressing>> {
        let parameters = [("query", query), ("limit", "100"), ("fmt", "json")];
        let answer: SearchAnswer = self
            .api
            .get_json("/release", &parameters, lifetime::SEARCH)
            .await?;
        Ok(answer
            .releases
            .into_iter()
            .map(|release| release.into_pressing(&self.cover_art))
            .collect())
    }
}

#[async_trait]
impl ReleaseDatabase for MusicBrainz {
    async fn find_by_barcode(&self, barcode: &Barcode) -> Result<Vec<Pressing>> {
        let query: Vec<_> = barcode
            .notations()
            .iter()
            .map(|notation| format!("barcode:{notation}"))
            .collect();
        let mut hits = self.search(&query.join(" OR ")).await?;
        hits.sort_by_key(|hit| !hit.is_vinyl);
        Ok(hits)
    }

    async fn find_by_title(
        &self,
        artist: &str,
        title: &str,
        filter: &Filter,
    ) -> Result<Vec<Pressing>> {
        // Results of all genres would be wrong.
        if !filter.is_empty() {
            return Ok(Vec::new());
        }
        let mut query = vec!["format:vinyl".to_owned()];
        for (field, value) in [("artist", artist), ("release", title)] {
            if !value.is_empty() {
                query.push(format!("{field}:{}", phrase(value)));
            }
        }
        let mut hits = self.search(&query.join(" AND ")).await?;
        hits.retain(|hit| hit.is_vinyl);
        Ok(hits)
    }

    async fn find_by_catalog_number(&self, number: &str, filter: &Filter) -> Result<Vec<Pressing>> {
        if !filter.is_empty() {
            return Ok(Vec::new());
        }
        let mut hits = self
            .search(&format!("format:vinyl AND catno:{}", phrase(number)))
            .await?;
        hits.retain(|hit| hit.is_vinyl);
        Ok(hits)
    }

    async fn release(&self, id: &str) -> Result<ReleaseDetails> {
        let id = Uuid::parse_str(id).map_err(|_| self.api.not_found())?;
        let raw: Value = self
            .api
            .get_json(
                &format!("/release/{id}"),
                &[("inc", INCLUDES), ("fmt", "json")],
                lifetime::RELEASE,
            )
            .await?;
        let release = Release::deserialize(&raw)
            .map_err(|error| self.api.unavailable(format!("unexpected release: {error}")))?;
        Ok(release.into_details(raw, &self.cover_art))
    }
}

/// A phrase in the query syntax of Lucene.
fn phrase(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

#[derive(Debug, Deserialize)]
struct SearchAnswer {
    releases: Vec<Release>,
}

/// Search and lookup share the structure, but the search leaves out many fields.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Release {
    id: Uuid,
    title: String,
    #[serde(default)]
    artist_credit: Vec<ArtistCredit>,
    date: Option<String>,
    /// ISO 3166-1 plus `XE` for Europe and `XW` for worldwide.
    country: Option<String>,
    barcode: Option<String>,
    #[serde(default)]
    label_info: Vec<LabelInfo>,
    #[serde(default)]
    media: Vec<Medium>,
    #[serde(default)]
    genres: Vec<Genre>,
    release_group: Option<ReleaseGroup>,
    cover_art_archive: Option<CoverArtArchive>,
}

#[derive(Debug, Deserialize)]
struct ArtistCredit {
    /// The search leaves it out when it equals the name of the artist.
    name: Option<String>,
    artist: Artist,
    joinphrase: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Artist {
    name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct LabelInfo {
    catalog_number: Option<String>,
    label: Option<Label>,
}

#[derive(Debug, Deserialize)]
struct Label {
    name: String,
}

#[derive(Debug, Deserialize)]
struct Medium {
    format: Option<String>,
    #[serde(default)]
    tracks: Vec<MediumTrack>,
}

#[derive(Debug, Deserialize)]
struct MediumTrack {
    /// As printed on the record, for example `A1`.
    #[serde(default)]
    number: String,
    title: String,
    /// Milliseconds.
    length: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct Genre {
    name: String,
}

#[derive(Debug, Deserialize)]
struct ReleaseGroup {
    #[serde(default)]
    genres: Vec<Genre>,
}

#[derive(Debug, Deserialize)]
struct CoverArtArchive {
    #[serde(default)]
    front: bool,
}

impl Release {
    fn artist(&self) -> String {
        self.artist_credit
            .iter()
            .flat_map(|credit| {
                [
                    credit.name.as_ref().unwrap_or(&credit.artist.name).as_str(),
                    credit.joinphrase.as_deref().unwrap_or(""),
                ]
            })
            .collect()
    }

    fn year(&self) -> Option<i64> {
        self.date.as_deref()?.get(..4)?.parse().ok()
    }

    fn label(&self) -> Option<String> {
        let mut labels = self
            .label_info
            .iter()
            .filter_map(|info| info.label.as_ref());
        labels.next().map(|label| label.name.clone())
    }

    fn catalog_number(&self) -> Option<String> {
        self.label_info
            .iter()
            .filter_map(|info| info.catalog_number.clone())
            .find(|number| !number.is_empty() && number != "[none]")
    }

    fn is_vinyl(&self) -> bool {
        self.media
            .iter()
            .filter_map(|medium| medium.format.as_deref())
            .any(|format| format.contains("Vinyl"))
    }

    /// For example `2× 12" Vinyl`.
    fn format(&self) -> Option<String> {
        let mut formats: Vec<(&str, usize)> = Vec::new();
        for format in self.media.iter().filter_map(|m| m.format.as_deref()) {
            match formats.iter_mut().find(|(known, _)| *known == format) {
                Some((_, count)) => *count += 1,
                None => formats.push((format, 1)),
            }
        }
        let parts: Vec<_> = formats
            .into_iter()
            .map(|(format, count)| match count {
                1 => format.to_owned(),
                _ => format!("{count}× {format}"),
            })
            .collect();
        (!parts.is_empty()).then(|| parts.join(" + "))
    }

    fn into_pressing(self, cover_art: &str) -> Pressing {
        Pressing {
            source: Source::Musicbrainz,
            id: self.id.to_string(),
            master_id: None,
            artist: self.artist(),
            title: self.title.clone(),
            year: self.year(),
            country: self.country.clone(),
            label: self.label(),
            catalog_number: self.catalog_number(),
            format: self.format(),
            is_vinyl: self.is_vinyl(),
            // The search does not tell whether there is a cover. The client handles missing ones.
            thumbnail_url: Some(format!("{cover_art}/release/{}/front-250", self.id)),
            matches_catalog_number: false,
            in_collection: false,
        }
    }

    fn into_details(self, raw: Value, cover_art: &str) -> ReleaseDetails {
        let has_cover = self.cover_art_archive.as_ref().is_some_and(|a| a.front);
        let group_genres = self.release_group.as_ref().map_or(&[][..], |g| &g.genres);
        let genres = if self.genres.is_empty() {
            group_genres
        } else {
            &self.genres
        };
        ReleaseDetails {
            discogs_release_id: None,
            discogs_master_id: None,
            musicbrainz_release_id: Some(self.id.to_string()),
            artist: self.artist(),
            title: self.title.clone(),
            year: self.year(),
            country: self.country.clone(),
            label: self.label(),
            catalog_number: self.catalog_number(),
            barcode: self.barcode.clone().filter(|barcode| !barcode.is_empty()),
            format: self.format(),
            genres: genres.iter().map(|genre| capitalize(&genre.name)).collect(),
            styles: Vec::new(),
            cover_url: has_cover.then(|| format!("{cover_art}/release/{}/front-1200", self.id)),
            tracks: tracks(self.media),
            raw,
        }
    }
}

fn tracks(media: Vec<Medium>) -> Vec<Track> {
    let several = media.len() > 1;
    let mut tracks = Vec::new();
    for (index, medium) in media.into_iter().enumerate() {
        for track in medium.tracks {
            // Vinyl sides are unique across records, plain numbers start again on every medium.
            let is_plain = track.number.bytes().all(|b| b.is_ascii_digit());
            tracks.push(Track {
                position: if several && is_plain {
                    format!("{}-{}", index + 1, track.number)
                } else {
                    track.number
                },
                title: track.title,
                duration: track.length.map(duration),
            });
        }
    }
    tracks
}

/// `3:07` from milliseconds.
fn duration(milliseconds: u64) -> String {
    let seconds = (milliseconds + 500) / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// `Hard Bop` from `hard bop`, so genres look the same as those from Discogs.
fn capitalize(genre: &str) -> String {
    genre
        .split(' ')
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::{SourceError, testing::MockService};

    const ID: &str = "76df3287-6cda-33eb-8e9a-044b5e15ffdd";

    async fn client() -> (MockService, MusicBrainz) {
        let mock = MockService::start().await;
        let (http, config) = mock.setup().await;
        (mock, MusicBrainz::new(&http, &config).unwrap())
    }

    #[tokio::test]
    async fn finds_releases_by_barcode_in_both_notations() {
        let (mock, musicbrainz) = client().await;
        mock.reply(
            "/release",
            include_str!("../../tests/fixtures/musicbrainz/search_barcode.json"),
        );

        let barcode = "602547378781".parse().unwrap();
        let hits = musicbrainz.find_by_barcode(&barcode).await.unwrap();

        // Vinyl first, although the CD has the higher score.
        assert_eq!(
            hits[0],
            Pressing {
                source: Source::Musicbrainz,
                id: ID.to_owned(),
                master_id: None,
                artist: "Portishead & Guest".to_owned(),
                title: "Dummy".to_owned(),
                year: Some(2014),
                country: Some("XE".to_owned()),
                label: Some("Go! Beat".to_owned()),
                catalog_number: Some("828 522-1".to_owned()),
                format: Some("12\" Vinyl".to_owned()),
                is_vinyl: true,
                thumbnail_url: Some(format!("{}/release/{ID}/front-250", mock.url)),
                matches_catalog_number: false,
                in_collection: false,
            }
        );
        assert!(!hits[1].is_vinyl);
        assert_eq!(
            mock.requests()[0].query["query"],
            "barcode:602547378781 OR barcode:0602547378781"
        );
    }

    #[tokio::test]
    async fn escapes_the_search_syntax() {
        let (mock, musicbrainz) = client().await;
        mock.reply("/release", r#"{"releases":[]}"#);
        musicbrainz
            .find_by_title(r#""Weird Al" Yankovic"#, r"AC\DC", &Filter::default())
            .await
            .unwrap();
        assert_eq!(
            mock.requests()[0].query["query"],
            r#"format:vinyl AND artist:"\"Weird Al\" Yankovic" AND release:"AC\\DC""#
        );
    }

    #[tokio::test]
    async fn loads_a_release() {
        let (mock, musicbrainz) = client().await;
        mock.reply(
            &format!("/release/{ID}"),
            include_str!("../../tests/fixtures/musicbrainz/release.json"),
        );
        let release = musicbrainz.release(ID).await.unwrap();
        assert_eq!(release.musicbrainz_release_id.as_deref(), Some(ID));
        assert_eq!(
            (release.artist.as_str(), release.title.as_str()),
            ("Portishead & Guest", "Dummy")
        );
        assert_eq!(release.format.as_deref(), Some("2× 12\" Vinyl"));
        // From the release group, because the release has none.
        assert_eq!(release.genres, ["Trip Hop", "Downtempo"]);
        assert_eq!(
            release.cover_url,
            Some(format!("{}/release/{ID}/front-1200", mock.url))
        );
        let tracks: Vec<_> = release
            .tracks
            .iter()
            .map(|t| (t.position.as_str(), t.title.as_str(), t.duration.as_deref()))
            .collect();
        assert_eq!(
            tracks,
            [
                ("A1", "Mysterons", Some("5:06")),
                ("A2", "Sour Times", Some("4:14")),
                ("C1", "Glory Box", None)
            ]
        );
    }

    #[test]
    fn numbers_tracks_across_several_media() {
        let medium = |number: &str| Medium {
            format: None,
            tracks: vec![MediumTrack {
                number: number.to_owned(),
                title: "x".to_owned(),
                length: None,
            }],
        };
        let positions = |media| {
            tracks(media)
                .into_iter()
                .map(|t| t.position)
                .collect::<Vec<_>>()
        };
        assert_eq!(positions(vec![medium("1"), medium("1")]), ["1-1", "2-1"]);
        assert_eq!(positions(vec![medium("1")]), ["1"]);
        assert_eq!(positions(vec![medium("A1"), medium("C1")]), ["A1", "C1"]);
    }

    #[tokio::test]
    async fn does_not_send_invalid_ids() {
        let (mock, musicbrainz) = client().await;
        assert!(matches!(
            musicbrainz.release("../artist/1").await,
            Err(SourceError::NotFound { .. })
        ));
        assert!(mock.requests().is_empty());
    }
}
