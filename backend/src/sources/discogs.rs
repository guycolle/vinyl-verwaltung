//! Discogs, the main source. <https://www.discogs.com/developers>
//!
//! Authentication with a personal access token. The limit is 60 requests in any 60 seconds.

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::Value;

use super::{
    DiscogsDatabase, Filter, Master, Masters, Offers, Pressing, Pressings, Price, ReleaseDatabase,
    ReleaseDetails, Result, Source, Track,
    upstream::{HttpFactory, Limit, Upstream, lifetime},
};
use crate::{barcode::Barcode, config::Config};

/// The burst and the refill within a minute add up to the allowed 60 requests.
const LIMIT: Limit = Limit {
    per_minute: 50,
    burst: 10,
};
const PAGE_SIZE: &str = "100";
/// Famous albums have more than a thousand pressings.
const MAX_PAGES: u32 = 5;
const VINYL: &str = "Vinyl";
/// Albums without a search term, for one page on the screen.
const BROWSE_PAGE_SIZE: u32 = 50;
/// Discogs does not go beyond 10'000 results.
const MAX_BROWSE_PAGES: u32 = 10_000 / BROWSE_PAGE_SIZE;

#[derive(Debug)]
pub struct Discogs {
    api: Upstream,
}

impl Discogs {
    pub fn new(http: &HttpFactory, config: &Config) -> anyhow::Result<Self> {
        let api = http
            .with_contact()
            .service("discogs", &config.endpoints.discogs, LIMIT)?
            .with_authorization("Discogs token=", &config.discogs_token)?;
        Ok(Self { api })
    }

    async fn search(&self, parameters: &[(&str, &str)]) -> Result<Vec<Pressing>> {
        let mut all = vec![("type", "release"), ("per_page", PAGE_SIZE)];
        all.extend(parameters);
        let answer: SearchAnswer = self
            .api
            .get_json("/database/search", &all, lifetime::SEARCH)
            .await?;
        Ok(answer.results.into_iter().map(Pressing::from).collect())
    }
}

#[async_trait]
impl ReleaseDatabase for Discogs {
    async fn find_by_barcode(&self, barcode: &Barcode) -> Result<Vec<Pressing>> {
        for notation in barcode.notations() {
            let mut hits = self.search(&[("barcode", &notation)]).await?;
            if !hits.is_empty() {
                // The same barcode can be on a CD. Stable, so the relevance is kept.
                hits.sort_by_key(|hit| !hit.is_vinyl);
                return Ok(hits);
            }
        }
        Ok(Vec::new())
    }

    async fn find_by_title(
        &self,
        artist: &str,
        title: &str,
        filter: &Filter,
    ) -> Result<Vec<Pressing>> {
        let year = year_parameter(filter);
        let narrow = [("format", VINYL), ("genre", &filter.genre), ("year", &year)];
        let exact = [("artist", artist), ("release_title", title)];
        let hits = self.search(&filled_in(&[&exact, &narrow])).await?;
        if !hits.is_empty() {
            return Ok(hits);
        }
        // Finds spelling variants that the search in single fields misses.
        let all_words = format!("{artist} {title}");
        self.search(&filled_in(&[&[("q", all_words.trim())], &narrow]))
            .await
    }

    async fn find_by_catalog_number(&self, number: &str, filter: &Filter) -> Result<Vec<Pressing>> {
        let year = year_parameter(filter);
        self.search(&filled_in(&[&[
            ("catno", number),
            ("format", VINYL),
            ("genre", &filter.genre),
            ("year", &year),
        ]]))
        .await
    }

    async fn release(&self, id: &str) -> Result<ReleaseDetails> {
        // The ID comes from the client and ends up in the path.
        let id: u32 = id.parse().map_err(|_| self.api.not_found())?;
        let raw: Value = self
            .api
            .get_json(&format!("/releases/{id}"), &[], lifetime::RELEASE)
            .await?;
        let release = Release::deserialize(&raw)
            .map_err(|error| self.api.unavailable(format!("unexpected release: {error}")))?;
        Ok(release.into_details(raw))
    }
}

#[async_trait]
impl DiscogsDatabase for Discogs {
    async fn pressings(&self, master_id: i64) -> Result<Pressings> {
        let mut items = Vec::new();
        let mut page = 1;
        loop {
            let answer: VersionsAnswer = self
                .api
                .get_json(
                    &format!("/masters/{master_id}/versions"),
                    &[
                        ("format", VINYL),
                        ("per_page", PAGE_SIZE),
                        ("page", &page.to_string()),
                    ],
                    lifetime::SEARCH,
                )
                .await?;
            items.extend(
                answer
                    .versions
                    .into_iter()
                    .map(|version| version.into_pressing(master_id))
                    .filter(|pressing| pressing.is_vinyl),
            );
            let pages = answer.pagination.pages;
            if page >= pages.min(MAX_PAGES) {
                return Ok(Pressings {
                    items,
                    truncated: pages > MAX_PAGES,
                });
            }
            page += 1;
        }
    }

    async fn browse(&self, filter: &Filter, page: u32) -> Result<Masters> {
        let year = year_parameter(filter);
        let mut parameters = filled_in(&[&[
            ("type", "master"),
            ("format", VINYL),
            ("genre", &filter.genre),
            ("year", &year),
        ]]);
        if filter.year.is_none() {
            // Not part of the documentation, but other clients use it. Nothing depends on it.
            parameters.extend([("sort", "year"), ("sort_order", "desc")]);
        }
        let (size, number) = (BROWSE_PAGE_SIZE.to_string(), page.to_string());
        parameters.extend([("per_page", size.as_str()), ("page", number.as_str())]);
        let answer: BrowseAnswer = self
            .api
            .get_json("/database/search", &parameters, lifetime::SEARCH)
            .await?;
        Ok(Masters {
            items: answer.results.into_iter().map(Master::from).collect(),
            has_more: page < answer.pagination.pages.min(MAX_BROWSE_PAGES),
        })
    }

    async fn offers(&self, release_id: i64, currency: &str) -> Result<Offers> {
        let answer: OffersAnswer = self
            .api
            .get_json(
                &format!("/marketplace/stats/{release_id}"),
                &[("curr_abbr", currency)],
                lifetime::OFFERS,
            )
            .await?;
        Ok(Offers {
            count: answer.num_for_sale.unwrap_or(0),
            lowest_price: answer.lowest_price.and_then(|price| {
                Some(Price {
                    cents: format!("{:.0}", price.value * 100.0).parse().ok()?,
                    currency: price.currency,
                })
            }),
        })
    }
}

fn year_parameter(filter: &Filter) -> String {
    filter.year.map(|year| year.to_string()).unwrap_or_default()
}

/// Leaves out the parameters without a value.
fn filled_in<'a>(parameters: &[&[(&'a str, &'a str)]]) -> Vec<(&'a str, &'a str)> {
    parameters
        .concat()
        .into_iter()
        .filter(|(_, value)| !value.is_empty())
        .collect()
}

/// Both are missing if there is nothing for sale or if the release must not be sold.
#[derive(Debug, Deserialize)]
struct OffersAnswer {
    num_for_sale: Option<i64>,
    lowest_price: Option<PriceAnswer>,
}

#[derive(Debug, Deserialize)]
struct PriceAnswer {
    value: f64,
    currency: String,
}

#[derive(Debug, Deserialize)]
struct BrowseAnswer {
    pagination: Pagination,
    results: Vec<SearchResult>,
}

#[derive(Debug, Deserialize)]
struct SearchAnswer {
    results: Vec<SearchResult>,
}

#[derive(Debug, Deserialize)]
struct SearchResult {
    id: i64,
    /// `Artist - Title`
    title: String,
    master_id: Option<i64>,
    year: Option<String>,
    country: Option<String>,
    catno: Option<String>,
    thumb: Option<String>,
    #[serde(default)]
    label: Vec<String>,
    #[serde(default)]
    format: Vec<String>,
}

impl SearchResult {
    fn artist_and_title(&self) -> (String, String) {
        let (artist, title) = self.title.split_once(" - ").unwrap_or(("", &self.title));
        (artist_name(artist), title.trim().to_owned())
    }
}

impl From<SearchResult> for Master {
    fn from(result: SearchResult) -> Self {
        let (artist, title) = result.artist_and_title();
        Self {
            id: result.id,
            artist,
            title,
            year: result.year.as_deref().and_then(year),
            thumbnail_url: filled(result.thumb),
        }
    }
}

impl From<SearchResult> for Pressing {
    fn from(result: SearchResult) -> Self {
        let (artist, title) = result.artist_and_title();
        Self {
            source: Source::Discogs,
            id: result.id.to_string(),
            master_id: result.master_id.filter(|id| *id > 0),
            artist,
            title,
            year: result.year.as_deref().and_then(year),
            country: filled(result.country),
            label: result.label.into_iter().next().map(|l| strip_number(&l)),
            catalog_number: catalog_number(result.catno),
            is_vinyl: result.format.iter().any(|format| format == VINYL),
            format: filled(Some(result.format.join(", "))),
            thumbnail_url: filled(result.thumb),
            matches_catalog_number: false,
            in_collection: false,
        }
    }
}

#[derive(Debug, Deserialize)]
struct Pagination {
    pages: u32,
}

#[derive(Debug, Deserialize)]
struct VersionsAnswer {
    pagination: Pagination,
    versions: Vec<Version>,
}

#[derive(Debug, Deserialize)]
struct Version {
    id: i64,
    title: String,
    label: Option<String>,
    country: Option<String>,
    catno: Option<String>,
    released: Option<String>,
    format: Option<String>,
    thumb: Option<String>,
    #[serde(default)]
    major_formats: Vec<String>,
}

impl Version {
    fn into_pressing(self, master_id: i64) -> Pressing {
        let mut formats = self.major_formats.clone();
        formats.extend(self.format);
        Pressing {
            source: Source::Discogs,
            id: self.id.to_string(),
            master_id: Some(master_id),
            // Not part of this answer. The client knows it from the search.
            artist: String::new(),
            title: self.title,
            year: self.released.as_deref().and_then(year),
            country: filled(self.country),
            label: filled(self.label).map(|label| strip_number(&label)),
            catalog_number: catalog_number(self.catno),
            is_vinyl: self.major_formats.iter().any(|format| format == VINYL),
            format: filled(Some(formats.join(", "))),
            thumbnail_url: filled(self.thumb),
            matches_catalog_number: false,
            in_collection: false,
        }
    }
}

#[derive(Debug, Deserialize)]
struct Release {
    id: i64,
    title: String,
    master_id: Option<i64>,
    year: Option<i64>,
    country: Option<String>,
    #[serde(default)]
    artists: Vec<Artist>,
    #[serde(default)]
    labels: Vec<Label>,
    #[serde(default)]
    formats: Vec<Format>,
    #[serde(default)]
    identifiers: Vec<Identifier>,
    #[serde(default)]
    genres: Vec<String>,
    #[serde(default)]
    styles: Vec<String>,
    #[serde(default)]
    tracklist: Vec<TracklistEntry>,
    #[serde(default)]
    images: Vec<Image>,
}

#[derive(Debug, Deserialize)]
struct Artist {
    name: String,
    /// Artist name variation: how the name is printed on this release.
    #[serde(default)]
    anv: String,
    #[serde(default)]
    join: String,
}

#[derive(Debug, Deserialize)]
struct Label {
    name: String,
    catno: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Format {
    name: String,
    #[serde(default)]
    qty: String,
    text: Option<String>,
    #[serde(default)]
    descriptions: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Identifier {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    value: String,
}

#[derive(Debug, Deserialize)]
struct TracklistEntry {
    #[serde(rename = "type_", default)]
    kind: String,
    #[serde(default)]
    position: String,
    title: String,
    #[serde(default)]
    duration: String,
    #[serde(default)]
    sub_tracks: Vec<TracklistEntry>,
}

#[derive(Debug, Deserialize)]
struct Image {
    #[serde(rename = "type", default)]
    kind: String,
    /// Empty without authentication.
    #[serde(default)]
    uri: String,
}

impl Release {
    fn into_details(self, raw: Value) -> ReleaseDetails {
        let label = self.labels.first();
        let cover = self
            .images
            .iter()
            .find(|image| image.kind == "primary")
            .or(self.images.first());
        ReleaseDetails {
            discogs_release_id: Some(self.id),
            discogs_master_id: self.master_id.filter(|id| *id > 0),
            musicbrainz_release_id: None,
            artist: credit(&self.artists),
            title: self.title.trim().to_owned(),
            year: self.year.filter(|year| *year > 0),
            country: filled(self.country),
            label: label.map(|label| strip_number(&label.name)),
            catalog_number: label.and_then(|label| catalog_number(label.catno.clone())),
            barcode: self
                .identifiers
                .iter()
                .filter(|identifier| identifier.kind == "Barcode")
                .find_map(|identifier| identifier.value.parse::<Barcode>().ok())
                .map(|barcode| barcode.to_string()),
            format: filled(Some(
                self.formats
                    .iter()
                    .map(Format::describe)
                    .collect::<Vec<_>>()
                    .join(" + "),
            )),
            tracks: tracks(self.tracklist),
            cover_url: cover.and_then(|image| filled(Some(image.uri.clone()))),
            genres: self.genres,
            styles: self.styles,
            raw,
        }
    }
}

impl Format {
    /// For example `2× Vinyl, LP, Album, 180 Gram`.
    fn describe(&self) -> String {
        let quantity = match self.qty.trim() {
            "" | "0" | "1" => String::new(),
            several => format!("{several}× "),
        };
        let details = self.descriptions.iter().chain(&self.text);
        std::iter::once(format!("{quantity}{}", self.name))
            .chain(details.cloned())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Joins artists the way the sleeve does, for example `Miles Davis & John Coltrane`.
fn credit(artists: &[Artist]) -> String {
    let mut credit = String::new();
    for (index, artist) in artists.iter().enumerate() {
        credit.push_str(if artist.anv.is_empty() {
            strip_number_ref(&artist.name)
        } else {
            artist.anv.trim()
        });
        if index + 1 < artists.len() {
            credit.push_str(&match artist.join.trim() {
                "" | "," => ", ".to_owned(),
                word => format!(" {word} "),
            });
        }
    }
    credit
}

fn tracks(entries: Vec<TracklistEntry>) -> Vec<Track> {
    let mut tracks = Vec::new();
    for entry in entries {
        match entry.kind.as_str() {
            "heading" => {}
            // A work with several parts.
            "index" if !entry.sub_tracks.is_empty() => {
                tracks.extend(entry.sub_tracks.into_iter().map(|part| {
                    let title = format!("{}: {}", entry.title.trim(), part.title.trim());
                    Track::new(part.position, title, part.duration)
                }));
            }
            _ => tracks.push(Track::new(entry.position, entry.title, entry.duration)),
        }
    }
    tracks
}

impl Track {
    fn new(position: String, title: String, duration: String) -> Self {
        Self {
            position: position.trim().to_owned(),
            title: title.trim().to_owned(),
            duration: filled(Some(duration)),
        }
    }
}

/// Trims and turns empty strings into `None`.
fn filled(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// Discogs writes `none` when nothing is printed on the record.
fn catalog_number(value: Option<String>) -> Option<String> {
    filled(value).filter(|value| !value.eq_ignore_ascii_case("none"))
}

/// The year of `1998`, `1998-06-00` or an empty string.
fn year(value: &str) -> Option<i64> {
    value.get(..4)?.parse().ok().filter(|year| *year > 0)
}

/// Artists in search results: `Nirvana (2)`, and `*` marks a name variation.
fn artist_name(value: &str) -> String {
    let is_number = |word: &str| {
        word.strip_prefix('(')
            .and_then(|rest| rest.trim_end_matches(',').strip_suffix(')'))
            .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
    };
    value
        .split_whitespace()
        .filter(|word| !is_number(word))
        .map(|word| word.trim_end_matches('*'))
        .collect::<Vec<_>>()
        .join(" ")
}

fn strip_number(value: &str) -> String {
    strip_number_ref(value).to_owned()
}

/// Removes the number that tells artists or labels of the same name apart: `Nirvana (2)`.
fn strip_number_ref(value: &str) -> &str {
    let value = value.trim();
    value
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once(" ("))
        .filter(|(_, number)| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
        .map_or(value, |(name, _)| name)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::sources::{SourceError, testing::MockService};

    async fn client() -> (MockService, Discogs) {
        let mock = MockService::start().await;
        let (http, config) = mock.setup().await;
        (mock, Discogs::new(&http, &config).unwrap())
    }

    #[tokio::test]
    async fn finds_pressings_by_barcode() {
        let (mock, discogs) = client().await;
        mock.reply(
            "/database/search",
            include_str!("../../tests/fixtures/discogs/search_barcode.json"),
        );

        let hits = discogs
            .find_by_barcode(&"602547378781".parse().unwrap())
            .await
            .unwrap();

        assert_eq!(hits.len(), 2);
        assert_eq!(
            Pressing {
                thumbnail_url: None,
                ..hits[0].clone()
            },
            Pressing {
                source: Source::Discogs,
                id: "7445961".to_owned(),
                master_id: Some(42476),
                artist: "Nirvana".to_owned(),
                title: "Nirvana".to_owned(),
                year: Some(2015),
                country: Some("Europe".to_owned()),
                label: Some("DGC".to_owned()),
                catalog_number: Some("0602547378781".to_owned()),
                format: Some("Vinyl, LP, Compilation, Reissue".to_owned()),
                is_vinyl: true,
                thumbnail_url: None,
                matches_catalog_number: false,
                in_collection: false,
            }
        );
        let request = &mock.requests()[0];
        assert_eq!(request.query["barcode"], "602547378781");
        assert_eq!(request.query["type"], "release");
        assert_eq!(
            request.headers["authorization"],
            "Discogs token=discogs-token"
        );
        assert!(
            request.headers["user-agent"]
                .to_str()
                .unwrap()
                .starts_with("VinylVerwaltung/")
        );
    }

    #[tokio::test]
    async fn tries_the_other_notation_of_the_barcode() {
        let (mock, discogs) = client().await;
        mock.reply(
            "/database/search",
            include_str!("../../tests/fixtures/discogs/search_empty.json"),
        );
        let hits = discogs
            .find_by_barcode(&"0602547378781".parse().unwrap())
            .await
            .unwrap();
        assert!(hits.is_empty());
        let tried: Vec<_> = mock
            .requests()
            .iter()
            .map(|r| r.query["barcode"].clone())
            .collect();
        assert_eq!(tried, ["0602547378781", "602547378781"]);
    }

    #[tokio::test]
    async fn searches_vinyl_by_artist_and_title() {
        let (mock, discogs) = client().await;
        mock.reply(
            "/database/search",
            include_str!("../../tests/fixtures/discogs/search_title.json"),
        );
        let hits = discogs
            .find_by_title("Nirvana", "Nirvana", &Filter::default())
            .await
            .unwrap();
        assert_eq!(hits.len(), 6);
        // Without a master and with numbered artists.
        assert_eq!(hits[5].master_id, None);
        assert_eq!(hits[5].artist, "Black Bird By Ghönsso & Tazz");
        let request = &mock.requests()[0];
        assert_eq!(
            (
                request.query["artist"].as_str(),
                request.query["format"].as_str()
            ),
            ("Nirvana", "Vinyl")
        );
        assert!(!request.query.contains_key("genre") && !request.query.contains_key("year"));
    }

    #[tokio::test]
    async fn narrows_every_search_by_genre_and_year() {
        let (mock, discogs) = client().await;
        mock.reply(
            "/database/search",
            include_str!("../../tests/fixtures/discogs/search_empty.json"),
        );
        let filter = Filter {
            genre: "Folk, World, & Country".to_owned(),
            year: Some(2026),
        };
        // Two requests, because the first one finds nothing.
        discogs.find_by_title("", "Eis", &filter).await.unwrap();
        discogs
            .find_by_catalog_number("NO 1", &filter)
            .await
            .unwrap();
        let requests = mock.requests();
        assert_eq!(requests.len(), 3);
        for request in requests {
            assert_eq!(request.query["genre"], "Folk, World, & Country");
            assert_eq!(request.query["year"], "2026");
            assert_eq!(request.query["format"], "Vinyl");
        }
    }

    #[tokio::test]
    async fn knows_what_is_for_sale() {
        let (mock, discogs) = client().await;
        mock.reply(
            "/marketplace/stats/1",
            r#"{"lowest_price":{"currency":"CHF","value":18.29},"num_for_sale":26,"blocked_from_sale":false}"#,
        );
        mock.reply(
            "/marketplace/stats/2",
            r#"{"lowest_price":null,"num_for_sale":null,"blocked_from_sale":true}"#,
        );
        assert_eq!(
            discogs.offers(1, "CHF").await.unwrap(),
            Offers {
                count: 26,
                lowest_price: Some(Price {
                    cents: 1829,
                    currency: "CHF".to_owned()
                }),
            }
        );
        assert_eq!(mock.requests()[0].query["curr_abbr"], "CHF");
        assert_eq!(
            discogs.offers(2, "CHF").await.unwrap(),
            Offers {
                count: 0,
                lowest_price: None
            }
        );
    }

    #[tokio::test]
    async fn browses_albums_page_by_page() {
        let (mock, discogs) = client().await;
        mock.reply(
            "/database/search",
            include_str!("../../tests/fixtures/discogs/search_masters.json"),
        );
        let jazz = Filter {
            genre: "Jazz".to_owned(),
            year: None,
        };
        let first = discogs.browse(&jazz, 1).await.unwrap();
        assert!(first.has_more);
        assert_eq!(
            first.items[0],
            Master {
                id: 5460,
                artist: "Miles Davis".to_owned(),
                title: "Kind Of Blue".to_owned(),
                year: Some(1959),
                thumbnail_url: Some("https://i.discogs.com/kind-of-blue.jpeg".to_owned()),
            }
        );
        // Without a year and without a picture.
        assert_eq!(first.items[1].year, None);
        assert_eq!(first.items[1].thumbnail_url, None);
        assert!(!discogs.browse(&jazz, 2).await.unwrap().has_more);

        let requests = mock.requests();
        assert_eq!(requests[0].query["type"], "master");
        assert_eq!(requests[0].query["genre"], "Jazz");
        assert_eq!(requests[1].query["page"], "2");
    }

    #[tokio::test]
    async fn widens_the_search_when_nothing_matches_exactly() {
        let (mock, discogs) = client().await;
        mock.reply(
            "/database/search",
            include_str!("../../tests/fixtures/discogs/search_empty.json"),
        );
        discogs
            .find_by_title("Sigur Ros", "()", &Filter::default())
            .await
            .unwrap();
        assert_eq!(mock.requests()[1].query["q"], "Sigur Ros ()");
    }

    #[tokio::test]
    async fn loads_all_pressings_of_an_album() {
        let (mock, discogs) = client().await;
        mock.reply(
            "/masters/42476/versions",
            include_str!("../../tests/fixtures/discogs/versions_42476.json"),
        );
        let pressings = discogs.pressings(42476).await.unwrap();
        assert_eq!(pressings.items.len(), 5);
        assert!(!pressings.truncated);
        assert_eq!(
            pressings.items[0].catalog_number.as_deref(),
            Some("493 523-1")
        );
        assert_eq!(
            pressings.items[0].format.as_deref(),
            Some("Vinyl, LP, Compilation, Remastered")
        );
        assert_eq!(mock.requests()[0].query["format"], "Vinyl");
    }

    #[tokio::test]
    async fn leaves_out_other_formats_even_if_discogs_ignores_the_filter() {
        let (mock, discogs) = client().await;
        mock.reply(
            "/masters/1000/versions",
            include_str!("../../tests/fixtures/discogs/versions_1000.json"),
        );
        assert!(discogs.pressings(1000).await.unwrap().items.is_empty());
    }

    #[tokio::test]
    async fn stops_after_a_few_pages() {
        let (mock, discogs) = client().await;
        let page = json!({ "pagination": { "pages": 14 }, "versions": [
            { "id": 1, "title": "Rumours", "major_formats": ["Vinyl"], "format": "LP", "released": "1977" },
        ]});
        mock.reply("/masters/5/versions", page.to_string());
        let pressings = discogs.pressings(5).await.unwrap();
        assert_eq!((pressings.items.len(), pressings.truncated), (5, true));
        let pages: Vec<_> = mock
            .requests()
            .iter()
            .map(|r| r.query["page"].clone())
            .collect();
        assert_eq!(pages, ["1", "2", "3", "4", "5"]);
    }

    #[tokio::test]
    async fn loads_a_release() {
        let (mock, discogs) = client().await;
        mock.reply(
            "/releases/249504",
            include_str!("../../tests/fixtures/discogs/release_249504.json"),
        );
        let release = discogs.release("249504").await.unwrap();
        assert_eq!(release.artist, "Rick Astley");
        assert_eq!(release.title, "Never Gonna Give You Up");
        assert_eq!(
            (release.year, release.country.as_deref()),
            (Some(1987), Some("UK"))
        );
        assert_eq!(
            (release.label.as_deref(), release.catalog_number.as_deref()),
            (Some("RCA"), Some("PB 41447"))
        );
        assert_eq!(release.barcode.as_deref(), Some("5012394144777"));
        assert_eq!(
            release.format.as_deref(),
            Some("Vinyl, 7\", 45 RPM, Single")
        );
        assert_eq!(release.genres, ["Electronic", "Pop"]);
        assert_eq!(release.styles, ["Euro-Disco"]);
        assert_eq!(release.discogs_master_id, Some(96559));
        // Recorded without authentication, so the image addresses are empty.
        assert_eq!(release.cover_url, None);
        assert_eq!(
            release.tracks,
            [
                Track {
                    position: "A".into(),
                    title: "Never Gonna Give You Up".into(),
                    duration: Some("3:32".into())
                },
                Track {
                    position: "B".into(),
                    title: "Never Gonna Give You Up (Instrumental)".into(),
                    duration: Some("3:30".into())
                },
            ]
        );
    }

    #[test]
    fn reads_unusual_releases() {
        let raw = json!({
            "id": 1,
            "title": " Kind Of Blue ",
            "master_id": 0,
            "year": 0,
            "artists": [
                { "name": "Miles Davis", "anv": "", "join": "&" },
                { "name": "Coltrane (2)", "anv": "J. Coltrane", "join": "," },
                { "name": "Bill Evans (3)", "anv": "", "join": "" },
            ],
            "labels": [{ "name": "Columbia (5)", "catno": "none" }],
            "formats": [
                { "name": "Vinyl", "qty": "2", "text": "180 Gram", "descriptions": ["LP", "Album"] },
                { "name": "CD", "qty": "1" },
            ],
            "identifiers": [{ "type": "Barcode", "value": "none" }],
            "tracklist": [
                { "type_": "heading", "position": "", "title": "Side One", "duration": "" },
                { "type_": "index", "position": "A1", "title": "Suite", "duration": "9:00", "sub_tracks": [
                    { "type_": "track", "position": "A1.a", "title": "Part One", "duration": "4:00" },
                    { "type_": "track", "position": "A1.b", "title": "Part Two", "duration": "" },
                ]},
            ],
            "images": [
                { "type": "secondary", "uri": "https://i.discogs.com/back.jpeg" },
                { "type": "primary", "uri": "https://i.discogs.com/front.jpeg" },
            ],
        });
        let release = Release::deserialize(&raw).unwrap().into_details(raw);
        assert_eq!(release.artist, "Miles Davis & J. Coltrane, Bill Evans");
        assert_eq!(release.title, "Kind Of Blue");
        assert_eq!(
            (release.year, release.discogs_master_id, release.barcode),
            (None, None, None)
        );
        assert_eq!(
            (release.label.as_deref(), release.catalog_number),
            (Some("Columbia"), None)
        );
        assert_eq!(
            release.format.as_deref(),
            Some("2× Vinyl, LP, Album, 180 Gram + CD")
        );
        assert_eq!(
            release.cover_url.as_deref(),
            Some("https://i.discogs.com/front.jpeg")
        );
        let titles: Vec<_> = release
            .tracks
            .iter()
            .map(|t| (t.title.as_str(), t.duration.as_deref()))
            .collect();
        assert_eq!(
            titles,
            [("Suite: Part One", Some("4:00")), ("Suite: Part Two", None)]
        );
    }

    #[tokio::test]
    async fn does_not_send_invalid_ids() {
        let (mock, discogs) = client().await;
        for id in ["", "abc", "1/../../oauth/identity", "-1"] {
            assert!(
                matches!(discogs.release(id).await, Err(SourceError::NotFound { .. })),
                "{id}"
            );
        }
        assert!(mock.requests().is_empty());
    }
}
