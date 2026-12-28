//! Work without a user: maintenance and the check of the services.

use serde_json::json;
use vinyl_verwaltung::{check, maintenance};

use crate::support::{COVER_PATH, Reply, TestApp, entra::ANNA};

#[tokio::test]
async fn maintenance_creates_a_backup_and_removes_what_nobody_needs() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let kept = anna.import_nirvana().await;
    anna.add(kept, json!({ "notes": "bleibt" })).await;
    let other = anna
        .post(
            "/api/releases/import",
            json!({ "source": "discogs", "id": "249504" }),
        )
        .await
        .ok();
    let recent = anna
        .post_form(
            "/api/releases/manual",
            &[("release", None, br#"{"artist":"x","title":"y"}"#)],
        )
        .await
        .ok();

    // Both were loaded more than a month ago, but only one is in a collection.
    sqlx::raw_sql(
        "UPDATE releases SET fetched_at = fetched_at - 31 * 86400 WHERE discogs_release_id IS NOT NULL;
         UPDATE api_cache SET expires_at = 1;",
    )
    .execute(&app.state.db)
    .await
    .unwrap();
    maintenance::run(&app.state).await;

    anna.get(&format!("/api/releases/{kept}")).await.ok();
    anna.get(&format!("/api/releases/{}", recent["id"]))
        .await
        .ok();
    anna.get(&format!("/api/releases/{}", other["id"]))
        .await
        .assert_error(404, "not_found");
    let cached: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM api_cache")
        .fetch_one(&app.state.db)
        .await
        .unwrap();
    assert_eq!(cached, 0);
    let backups: Vec<_> = std::fs::read_dir(app.state.data_dir.backups())
        .unwrap()
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(backups.len(), 1);
    assert!(
        backups[0].starts_with("vinyl-20") && backups[0].ends_with(".db"),
        "{backups:?}"
    );
    // Nobody is signed out.
    assert_eq!(
        anna.get("/api/collection").await.ok()[0]["artist"],
        "Nirvana"
    );
}

#[tokio::test]
async fn check_tries_all_services_and_notices_empty_answers() {
    let app = TestApp::start().await;
    let services = &app.services;
    let release = include_str!("../fixtures/discogs/release_7445961.json")
        .replace("https://img.discogs.com", &services.images.url);
    let article = json!({ "query": { "pages": [{
        "title": "Nevermind", "index": 1, "fullurl": "https://example.org/Nevermind",
        "extract": "Nevermind ist das zweite Studioalbum der Band Nirvana.",
    }]}})
    .to_string();
    services.discogs.reply("/releases/249504", release.as_str());
    services.musicbrainz.reply(
        "/release",
        include_str!("../fixtures/musicbrainz/search_barcode.json"),
    );
    for id in [
        "1b8a5f3e-0a59-4c1a-9d5c-8f0f9c2f4d11",
        "76df3287-6cda-33eb-8e9a-044b5e15ffdd",
    ] {
        services.musicbrainz.reply(
            &format!("/release/{id}"),
            include_str!("../fixtures/musicbrainz/release.json"),
        );
    }
    services.wikipedia.reply("/de", article.as_str());
    services.wikipedia.reply("/en", article.as_str());
    services
        .lastfm
        .reply("/", include_str!("../fixtures/lastfm/album.json"));
    services.openrouter.reply(
        "/chat/completions",
        include_str!("../fixtures/openrouter/recognition.json"),
    );
    let config = &app.state.config;
    assert!(check::run(config).await.unwrap());
    assert_eq!(services.openrouter.requests().len(), 1);
    assert_eq!(services.images.requests_for(COVER_PATH).len(), 1);

    services.wikipedia.reply("/de", r#"{"batchcomplete":true}"#);
    assert!(!check::run(config).await.unwrap());
    services.wikipedia.reply("/de", article.as_str());

    // The model is tried even if there is no cover from Discogs.
    services
        .discogs
        .reply_in_turn("/releases/249504", vec![Reply::status(401, "{}")]);
    assert!(!check::run(config).await.unwrap());
    assert_eq!(services.openrouter.requests().len(), 3);
    services.discogs.reply("/releases/249504", release.as_str());

    services.openrouter.reply_in_turn(
        "/chat/completions",
        vec![Reply::status(
            404,
            r#"{"error":{"message":"No endpoints found"}}"#,
        )],
    );
    assert!(!check::run(config).await.unwrap());
}
