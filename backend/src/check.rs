//! `vinyl-verwaltung check-sources`: tries every external service with the configured credentials.
//!
//! The output is for the person who runs the app, so it is in German.

use crate::{
    auth::OidcClient,
    config::Config,
    db, images,
    sources::{SourceError, Sources},
};

/// A well-known release that is also the example in the documentation of Discogs.
const DISCOGS_RELEASE: &str = "249504";
const ARTIST: &str = "Nirvana";
const TITLE: &str = "Nevermind";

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

    let release = sources.discogs.release(DISCOGS_RELEASE).await;
    let cover_url = release
        .as_ref()
        .ok()
        .and_then(|release| release.cover_url.clone());
    report.source(
        "Discogs",
        release.map(|release| format!("«{}» gefunden", release.title)),
    );

    let pressings = sources.musicbrainz.find_by_title(ARTIST, TITLE).await;
    report.source(
        "MusicBrainz",
        pressings.map(|found| format!("{} Pressungen gefunden", found.len())),
    );

    for source in &sources.descriptions {
        let text = source.describe(ARTIST, TITLE).await;
        let name = format!("Beschreibung ({})", source.name());
        report.source(
            &name,
            text.map(|text| text.map_or("kein Text", |_| "Text gefunden").to_owned()),
        );
    }
    if config.lastfm_api_key.is_none() {
        println!("-- Last.fm: nicht eingerichtet, das ist freiwillig");
    }

    let Some(url) = cover_url else {
        report.line(
            "Cover",
            Err(
                "Discogs hat keine Adresse geliefert. Ohne gültiges Token fehlen die Bilder."
                    .to_owned(),
            ),
        );
        return Ok(false);
    };
    let cover = sources.images.download(&url).await;
    let photo = cover.as_ref().ok().cloned();
    report.source(
        "Cover",
        cover.map(|bytes| format!("{} KB geladen", bytes.len() / 1024)),
    );

    let Some(photo) = photo else {
        return Ok(false);
    };
    let jpeg = images::to_jpeg(photo, 1024).await?;
    let model = &config.openrouter_model;
    let name = format!("OpenRouter ({model})");
    match sources.language_model.recognize(&jpeg).await {
        Ok(completion) => report.line(
            &name,
            completion
                .answer
                .map_err(|error| error.to_string())
                .map(|seen| {
                    format!(
                        "erkannt: {}, {} ({} Tokens)",
                        seen.artist.as_deref().unwrap_or("?"),
                        seen.title.as_deref().unwrap_or("?"),
                        completion.usage.prompt_tokens + completion.usage.completion_tokens,
                    )
                }),
        ),
        Err(error) => {
            if matches!(error, SourceError::Rejected { .. }) {
                println!(
                    "-- Das Modell muss Bilder und «structured outputs» beherrschen. Anbieter, die Anfragen speichern, sind ausgeschlossen."
                );
            }
            report.source(&name, Err(error));
        }
    }
    Ok(report.is_ok)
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

    fn source(&mut self, name: &str, result: Result<String, SourceError>) {
        self.line(
            name,
            result.map_err(|error| match error {
                SourceError::NotFound { .. } => "kennt den Testeintrag nicht".to_owned(),
                SourceError::Busy { .. } => "ist überlastet, versuche es später".to_owned(),
                SourceError::Unauthorized { .. } => "lehnt die Zugangsdaten ab".to_owned(),
                SourceError::Rejected { reason, .. } => format!("lehnt die Anfrage ab ({reason})"),
                SourceError::Unavailable { reason, .. } => format!("antwortet nicht ({reason})"),
            }),
        );
    }
}
