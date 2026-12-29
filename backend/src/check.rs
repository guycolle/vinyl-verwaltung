//! `vinyl-verwaltung check-sources`: tries every external service with the configured credentials.
//!
//! The output is for the person who runs the app, so it is in German.

use crate::{
    auth::OidcClient,
    config::Config,
    db, images,
    sources::{Filter, Pressing, ReleaseDetails, SourceError, Sources, WantedRecord},
};

/// A well-known release that is also the example in the documentation of Discogs.
const DISCOGS_ID: i64 = 249_504;
/// Every service has this album. An empty answer means that the app cannot read the answers.
const ARTIST: &str = "Nirvana";
const TITLE: &str = "Nevermind";
const NOTHING: &str =
    "antwortet, aber ohne Treffer für ein bekanntes Album. Vielleicht hat sich das Format geändert";

/// Returns whether everything works.
pub async fn run(config: &Config) -> anyhow::Result<bool> {
    // Without the cache of the real database, otherwise old answers would hide a problem.
    let db = db::open_in_memory().await?;
    let sources = Sources::new(config, &db)?;
    let mut report = Report { is_ok: true };

    let entra = OidcClient::new(config)?.check().await;
    report.line(
        "Microsoft Entra",
        entra
            .map(|()| {
                "Mandant gefunden. Das Client Secret zeigt sich erst bei der Anmeldung.".to_owned()
            })
            .map_err(|error| format!("{error:#}")),
    );

    let pressings = sources
        .discogs
        .find_by_title(ARTIST, TITLE, &Filter::default())
        .await;
    report.source(
        "Discogs, Suche",
        pressings.map(|found| pressing_count(&found)),
    );
    let jazz = Filter {
        genre: "Jazz".to_owned(),
        year: None,
    };
    let albums = sources.discogs.browse(&jazz, 1).await;
    report.source(
        "Discogs, Genre",
        albums.map(|albums| {
            let first = albums.items.first()?;
            Some(format!(
                "{} Alben, das erste ist «{}» von {} ({})",
                albums.items.len(),
                first.title,
                first.artist,
                first
                    .year
                    .map_or("ohne Jahr".to_owned(), |year| year.to_string()),
            ))
        }),
    );
    let offers = sources.discogs.offers(DISCOGS_ID, "CHF").await;
    report.source(
        "Discogs, Angebote",
        offers.map(|offers| Some(format!("{} Exemplare zu kaufen", offers.count))),
    );
    let release = sources.discogs.release(&DISCOGS_ID.to_string()).await;
    let cover_url = release.as_ref().ok().and_then(|r| r.cover_url.clone());
    report.source(
        "Discogs, Platte",
        release.map(|release| track_count(&release)),
    );

    let pressings = sources
        .musicbrainz
        .find_by_title(ARTIST, TITLE, &Filter::default())
        .await;
    let id = pressings
        .as_ref()
        .ok()
        .and_then(|found| found.first())
        .map(|hit| hit.id.clone());
    report.source(
        "MusicBrainz, Suche",
        pressings.map(|found| pressing_count(&found)),
    );
    if let Some(id) = id {
        let release = sources.musicbrainz.release(&id).await;
        report.source(
            "MusicBrainz, Platte",
            release.map(|release| track_count(&release)),
        );
    }

    for source in &sources.descriptions {
        let text = source.describe(ARTIST, TITLE).await;
        report.source(
            &format!("Beschreibung, {}", source.label()),
            text.map(|text| text.map(|_| "Text gefunden".to_owned())),
        );
    }
    if config.lastfm_api_key.is_none() {
        println!("-- Last.fm: nicht eingerichtet, das ist freiwillig");
    }

    let mut photo = None;
    if let Some(url) = cover_url {
        let cover = sources.images.download(&url).await;
        photo = cover.as_ref().ok().cloned();
        report.source(
            "Cover",
            cover.map(|bytes| Some(format!("{} KB geladen", bytes.len() / 1024))),
        );
    } else {
        let problem = "Discogs hat keine Adresse geliefert. Ohne gültiges Token fehlen die Bilder.";
        report.line("Cover", Err(problem.to_owned()));
    }

    // Without a cover, an empty picture still shows whether key and model work.
    let photo = photo.map_or_else(images::blank, Ok)?;
    let jpeg = images::to_jpeg(photo, 1024).await?;
    let name = format!("OpenRouter, {}", config.openrouter_model);
    match sources.language_model.recognize(&jpeg).await {
        Ok(completion) => report.line(
            &name,
            completion
                .answer
                .map_err(|error| error.to_string())
                .map(|seen| {
                    format!(
                        "Interpret {}, Titel {} ({} Tokens)",
                        seen.artist.as_deref().unwrap_or("nicht erkannt"),
                        seen.title.as_deref().unwrap_or("nicht erkannt"),
                        completion.usage.prompt_tokens + completion.usage.completion_tokens,
                    )
                }),
        ),
        Err(error) => {
            if matches!(error, SourceError::Rejected { .. }) {
                println!(
                    "-- Das Modell muss Bilder und «structured outputs» beherrschen. Anbieter, die Anfragen dauerhaft speichern, sind ausgeschlossen."
                );
            }
            report.source(&name, Err(error));
        }
    }
    let record = WantedRecord {
        artist: ARTIST,
        title: TITLE,
        label: None,
        catalog_number: None,
    };
    let name = "OpenRouter, Websuche nach Shops";
    match sources.language_model.find_shops(&record).await {
        Ok(completion) => report.line(
            name,
            match completion.answer {
                Ok(shops) if shops.is_empty() => {
                    Err("antwortet, aber ohne Shop für ein bekanntes Album".to_owned())
                }
                Ok(shops) => {
                    let confirmed = shops.iter().filter(|shop| shop.is_confirmed).count();
                    Ok(format!(
                        "{} Shops gefunden, davon {confirmed} aus der Suche bestätigt",
                        shops.len()
                    ))
                }
                Err(error) => Err(error.to_string()),
            },
        ),
        Err(error) => report.source(name, Err(error)),
    }
    Ok(report.is_ok)
}

fn pressing_count(found: &[Pressing]) -> Option<String> {
    (!found.is_empty()).then(|| format!("{} Pressungen gefunden", found.len()))
}

fn track_count(release: &ReleaseDetails) -> Option<String> {
    let count = release.tracks.len();
    (count > 0).then(|| format!("«{}» mit {count} Titeln", release.title))
}

struct Report {
    is_ok: bool,
}

impl Report {
    fn line(&mut self, name: &str, result: Result<String, String>) {
        match result {
            Ok(text) => println!("OK {name}: {text}"),
            Err(problem) => {
                self.is_ok = false;
                println!("FEHLER {name}: {problem}");
            }
        }
    }

    /// `None` stands for an answer without content.
    fn source(&mut self, name: &str, result: Result<Option<String>, SourceError>) {
        self.line(
            name,
            result
                .map_err(|error| match error {
                    SourceError::NotFound { .. } => "kennt den Testeintrag nicht".to_owned(),
                    SourceError::Busy { .. } => "ist überlastet, versuche es später".to_owned(),
                    SourceError::Unauthorized { .. } => "lehnt die Zugangsdaten ab".to_owned(),
                    SourceError::Rejected { reason, .. } => {
                        format!("lehnt die Anfrage ab ({reason})")
                    }
                    SourceError::Unavailable { reason, .. } => {
                        format!("antwortet nicht ({reason})")
                    }
                })
                .and_then(|text| text.ok_or_else(|| NOTHING.to_owned())),
        );
    }
}
