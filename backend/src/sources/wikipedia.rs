//! Wikipedia, texts about albums. <https://www.mediawiki.org/wiki/API:Main_page>
//!
//! The search also finds bands, songs and lists, so the result is checked strictly. No text is
//! better than a text about something else.

use async_trait::async_trait;
use serde::Deserialize;

use super::{
    Description, DescriptionSource, Result, SourceError,
    upstream::{HttpFactory, Limit, Upstream, lifetime},
};
use crate::{config::Config, text};

const LIMIT: Limit = Limit {
    per_minute: 60,
    burst: 5,
};
const MAX_CHARACTERS: usize = 1200;
/// The definition of the subject is always at the beginning of an article.
const DEFINITION_CHARACTERS: usize = 300;

#[derive(Debug)]
pub struct Wikipedia {
    api: Upstream,
    language: &'static str,
}

impl Wikipedia {
    pub fn new(
        http: &HttpFactory,
        config: &Config,
        language: &'static str,
    ) -> anyhow::Result<Self> {
        let url = config.endpoints.wikipedia.replace("{lang}", language);
        let name = match language {
            "de" => "wikipedia-de",
            _ => "wikipedia-en",
        };
        Ok(Self {
            api: http.with_contact().service(name, &url, LIMIT)?,
            language,
        })
    }
}

#[derive(Debug, Deserialize)]
struct Answer {
    /// Missing without any result.
    query: Option<QueryResult>,
    /// MediaWiki reports most problems with the status 200.
    error: Option<Problem>,
}

#[derive(Debug, Deserialize)]
struct Problem {
    code: String,
    #[serde(default)]
    info: String,
}

#[derive(Debug, Deserialize)]
struct QueryResult {
    #[serde(default)]
    pages: Vec<Page>,
}

#[derive(Debug, Deserialize)]
struct Page {
    title: String,
    /// Position in the search result. Pages are sorted by ID.
    #[serde(default)]
    index: u32,
    #[serde(default)]
    extract: String,
    fullurl: String,
}

#[async_trait]
impl DescriptionSource for Wikipedia {
    fn name(&self) -> &'static str {
        "wikipedia"
    }

    fn label(&self) -> String {
        format!("Wikipedia ({})", self.language)
    }

    async fn describe(&self, artist: &str, title: &str) -> Result<Option<Description>> {
        let title = text::without_suffix(title);
        let search = format!("{title} {artist} Album");
        let answer: Result<Answer> = self
            .api
            .get_json_if(
                "",
                &[
                    ("action", "query"),
                    ("format", "json"),
                    ("formatversion", "2"),
                    ("generator", "search"),
                    ("gsrsearch", &search),
                    ("gsrlimit", "5"),
                    ("prop", "extracts|info"),
                    ("inprop", "url"),
                    ("exintro", "1"),
                    ("explaintext", "1"),
                    ("exlimit", "5"),
                    ("redirects", "1"),
                ],
                lifetime::SEARCH,
                |answer: &Answer| answer.error.is_none(),
            )
            .await;
        let answer = match answer {
            Ok(Answer {
                error: Some(problem),
                ..
            }) => {
                let reason = format!("{}: {}", problem.code, problem.info);
                return Err(self.api.unavailable(reason));
            }
            // There are no credentials that could be wrong, so this is a block for some time.
            Err(SourceError::Unauthorized { .. }) => {
                return Err(self.api.unavailable("access denied"));
            }
            other => other?,
        };
        let mut pages = answer.query.map_or_else(Vec::new, |query| query.pages);
        pages.sort_by_key(|page| page.index);
        let page = pages
            .into_iter()
            .find(|page| page.is_about_album(artist, title));
        Ok(page.map(|page| Description {
            text: text::excerpt(&page.paragraphs(), MAX_CHARACTERS),
            language: self.language,
            url: Some(page.fullurl),
        }))
    }
}

impl Page {
    fn is_about_album(&self, artist: &str, title: &str) -> bool {
        let name = text::without_suffix(&self.title);
        let addition = &self.title[name.len()..];
        // `Nirvana` is the band, `Nirvana (Album)` is the album.
        let is_ambiguous = text::fold(artist) == text::fold(title);
        let addition_fits = if addition.is_empty() {
            !is_ambiguous
        } else {
            mentions_album(addition)
        };
        let definition: String = self.extract.chars().take(DEFINITION_CHARACTERS).collect();
        addition_fits
            && text::fold(name) == text::fold(title)
            && mentions_album(&definition)
            && contains_words(&self.extract, artist)
    }

    fn paragraphs(&self) -> String {
        let lines: Vec<_> = self
            .extract
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        lines.join("\n\n")
    }
}

/// Includes German compounds such as `Studioalbum`.
fn mentions_album(value: &str) -> bool {
    text::fold(value).split(' ').any(|word| {
        word.contains("album")
            || word.contains("soundtrack")
            || ["ep", "single", "kompilation", "compilation", "mixtape"].contains(&word)
    })
}

fn contains_words(text: &str, words: &str) -> bool {
    let words = text::fold(words);
    !words.is_empty() && format!(" {} ", text::fold(text)).contains(&format!(" {words} "))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::sources::testing::{MockService, Reply};

    async fn describe(answer: &str, artist: &str, title: &str) -> Option<Description> {
        let mock = MockService::start().await;
        let (http, config) = mock.setup().await;
        mock.reply("/de", answer);
        let wikipedia = Wikipedia::new(&http, &config, "de").unwrap();
        wikipedia.describe(artist, title).await.unwrap()
    }

    fn page(title: &str, extract: &str) -> String {
        json!({ "query": { "pages": [{
            "pageid": 1, "ns": 0, "title": title, "index": 1, "extract": extract,
            "fullurl": "https://de.wikipedia.org/wiki/X",
        }]}})
        .to_string()
    }

    #[tokio::test]
    async fn picks_the_article_about_the_album() {
        let answer = include_str!("../../tests/fixtures/wikipedia/nevermind.json");
        let description = describe(answer, "Nirvana", "Nevermind (Remastered)")
            .await
            .unwrap();
        assert!(
            description
                .text
                .starts_with("Nevermind ist das zweite Studioalbum")
        );
        assert_eq!(description.language, "de");
        assert_eq!(
            description.url.as_deref(),
            Some("https://de.wikipedia.org/wiki/Nevermind")
        );
    }

    #[tokio::test]
    async fn an_error_is_not_the_same_as_no_article() {
        let mock = MockService::start().await;
        let (http, config) = mock.setup().await;
        let wikipedia = Wikipedia::new(&http, &config, "de").unwrap();
        mock.reply_in_turn(
            "/de",
            vec![
                Reply::ok(r#"{"error":{"code":"cirrussearch-too-busy-error","info":"Too busy"}}"#),
                Reply::status(403, "blocked"),
                Reply::ok(include_str!(
                    "../../tests/fixtures/wikipedia/nevermind.json"
                )),
            ],
        );
        for _ in 0..2 {
            let error = wikipedia
                .describe("Nirvana", "Nevermind")
                .await
                .unwrap_err();
            assert!(matches!(error, SourceError::Unavailable { .. }), "{error}");
        }
        // The errors are not in the cache.
        assert!(
            wikipedia
                .describe("Nirvana", "Nevermind")
                .await
                .unwrap()
                .is_some()
        );
    }

    #[tokio::test]
    async fn does_not_confuse_the_band_with_its_album() {
        let band = "Nirvana war eine US-amerikanische Rockband. Das erste Album erschien 1989.";
        assert_eq!(
            describe(&page("Nirvana", band), "Nirvana", "Nirvana").await,
            None
        );
        assert_eq!(
            describe(
                &page("Nirvana (US-amerikanische Band)", band),
                "Nirvana",
                "Nirvana"
            )
            .await,
            None
        );
        let album = "Nirvana ist ein Kompilationsalbum der US-amerikanischen Band Nirvana.";
        assert!(
            describe(&page("Nirvana (Album)", album), "Nirvana", "Nirvana")
                .await
                .is_some()
        );
    }

    #[tokio::test]
    async fn requires_title_and_artist_to_match() {
        let text = "Greatest Hits ist ein Album der Rockband Queen.";
        assert!(
            describe(
                &page("Greatest Hits (Queen-Album)", text),
                "Queen",
                "Greatest Hits"
            )
            .await
            .is_some()
        );
        assert_eq!(
            describe(
                &page("Greatest Hits (Queen-Album)", text),
                "ABBA",
                "Greatest Hits"
            )
            .await,
            None
        );
        assert_eq!(
            describe(&page("Greatest Hits II", text), "Queen", "Greatest Hits").await,
            None
        );
        // Part of a word is not enough.
        assert_eq!(
            describe(&page("Greatest Hits", text), "Que", "Greatest Hits").await,
            None
        );
    }

    #[tokio::test]
    async fn accepts_an_empty_result() {
        assert_eq!(describe(r#"{"batchcomplete":true}"#, "a", "b").await, None);
    }
}
