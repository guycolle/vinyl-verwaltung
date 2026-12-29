//! From the barcode or title to the release in the catalog.

use serde_json::{Value, json};

use crate::support::{
    COVER_PATH, Reply, TestApp,
    entra::{ANNA, BERT},
};

#[tokio::test]
async fn finds_pressings_by_barcode_without_any_ai_call() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    // As scanned from a UPC with a leading zero.
    let result = anna
        .get("/api/search/barcode?barcode=0602547378781")
        .await
        .ok();
    let pressings = result["pressings"].as_array().unwrap();
    assert_eq!(pressings.len(), 2);
    assert_eq!(pressings[0]["id"], "7445961");
    assert_eq!(pressings[0]["country"], "Europe");
    assert_eq!(pressings[0]["in_collection"], false);
    assert!(app.services.openrouter.requests().is_empty());
    assert!(app.services.musicbrainz.requests().is_empty());
}

#[tokio::test]
async fn shows_that_a_pressing_is_already_in_the_collection() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let release = anna.import_nirvana().await;
    anna.add(release, json!({})).await;
    let result = anna
        .get("/api/search/barcode?barcode=602547378781")
        .await
        .ok();
    assert_eq!(result["pressings"][0]["in_collection"], true);
    assert_eq!(result["pressings"][1]["in_collection"], false);
}

#[tokio::test]
async fn asks_musicbrainz_when_discogs_has_nothing() {
    let app = TestApp::start().await;
    app.services.musicbrainz.reply(
        "/release",
        include_str!("../fixtures/musicbrainz/search_barcode.json"),
    );
    let mut anna = app.login(ANNA).await;
    let result = anna
        .get("/api/search/barcode?barcode=042282852229")
        .await
        .ok();
    assert_eq!(result["pressings"][0]["source"], "musicbrainz");

    let id = result["pressings"][0]["id"].as_str().unwrap();
    app.services.musicbrainz.reply(
        &format!("/release/{id}"),
        include_str!("../fixtures/musicbrainz/release.json"),
    );
    app.services
        .images
        .on(&format!("/release/{id}/front-1200"), |_| {
            Reply::ok(crate::support::JPEG)
        });
    let release = anna
        .post(
            "/api/releases/import",
            json!({ "source": "musicbrainz", "id": id }),
        )
        .await
        .ok();
    assert_eq!(release["title"], "Dummy");
    assert_eq!(
        release["source_url"],
        format!("https://musicbrainz.org/release/{id}")
    );
    assert!(release["cover_url"].is_string());
}

#[tokio::test]
async fn reports_a_failure_instead_of_no_results() {
    let app = TestApp::start().await;
    app.services
        .discogs
        .reply_in_turn("/database/search", vec![Reply::status(500, "")]);
    let mut anna = app.login(ANNA).await;
    anna.get("/api/search/barcode?barcode=602547378781")
        .await
        .assert_error(502, "source_unavailable");
    app.services.discogs.reply_in_turn(
        "/database/search",
        vec![Reply::status(429, "").header("retry-after", "3600")],
    );
    anna.get("/api/search/barcode?barcode=602547378781")
        .await
        .assert_error(503, "source_busy");
    // But if the second source has an answer, it is used.
    app.services.musicbrainz.reply(
        "/release",
        include_str!("../fixtures/musicbrainz/search_barcode.json"),
    );
    let result = anna
        .get("/api/search/barcode?barcode=5012394144777")
        .await
        .ok();
    assert_eq!(result["pressings"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn rejects_invalid_barcodes() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    for barcode in ["", "123", "abcdefgh"] {
        let answer = anna
            .get(&format!("/api/search/barcode?barcode={barcode}"))
            .await;
        answer.assert_error(422, "invalid");
        assert_eq!(answer.json()["field"], "barcode");
    }
    anna.get("/api/search/barcode")
        .await
        .assert_error(422, "invalid");
    assert!(app.services.discogs.requests().is_empty());
}

#[tokio::test]
async fn groups_text_results_by_album_and_prefers_the_catalog_number() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let result = anna
        .get("/api/search/text?artist=Nirvana&title=Nirvana&catalog_number=493%20523-1")
        .await
        .ok();
    let albums = result["albums"].as_array().unwrap();
    assert_eq!(albums.len(), 3);
    assert_eq!(albums[0]["master_id"], 42476);
    assert_eq!(albums[0]["year"], 2002);
    assert_eq!(albums[0]["pressings"].as_array().unwrap().len(), 3);
    assert_eq!(albums[0]["pressings"][0]["matches_catalog_number"], true);
    assert_eq!(albums[0]["pressings"][0]["id"], "1156083");
    assert_eq!(albums[2]["master_id"], json!(null));

    let pressings = anna
        .get("/api/masters/42476/pressings?catalog_number=B0023396-01")
        .await
        .ok();
    let order: Vec<_> = pressings["pressings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    // The match first, then by year.
    assert_eq!(
        order,
        ["7802791", "1156083", "7445961", "7807206", "7710040"]
    );
}

#[tokio::test]
async fn finds_albums_by_genre_without_a_name() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let result = anna.get("/api/search/text?genre=Jazz").await.ok();
    assert_eq!(result["next_page"], 2);
    assert_eq!(result["albums"][0]["title"], "Kind Of Blue");
    assert_eq!(result["albums"][0]["pressings"], json!([]));
    let last = anna.get("/api/search/text?genre=Jazz&page=2").await.ok();
    assert_eq!(last["next_page"], json!(null));

    let owned = |result: &Value| -> Vec<bool> {
        let albums = result["albums"].as_array().unwrap();
        let owned = albums.iter().map(|album| &album["in_collection"]);
        owned.map(|owned| owned.as_bool().unwrap()).collect()
    };
    assert_eq!(owned(&result), [false, false]);
    // The second album has the same master as this release.
    let release = anna.import_nirvana().await;
    anna.add(release, json!({})).await;
    let result = anna.get("/api/search/text?genre=Jazz").await.ok();
    assert_eq!(owned(&result), [false, true]);
    // Not the collection of somebody else.
    let result = app
        .login(BERT)
        .await
        .get("/api/search/text?genre=Jazz")
        .await
        .ok();
    assert_eq!(owned(&result), [false, false]);
}

#[tokio::test]
async fn uses_genre_and_year_only_at_discogs() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let path = "/api/search/text?title=Eis&genre=Rock&year=1974";
    let result = anna.get(path).await.ok();
    assert_eq!(result, json!({ "albums": [], "next_page": null }));
    let request = &app.services.discogs.requests()[0];
    assert_eq!(
        (&*request.query["genre"], &*request.query["year"]),
        ("Rock", "1974")
    );
    // It would answer with albums of all genres.
    assert!(app.services.musicbrainz.requests().is_empty());

    for year in ["1066", "2999", "-1"] {
        let answer = anna.get(&format!("/api/search/text?year={year}")).await;
        answer.assert_error(422, "invalid");
        assert_eq!(answer.json()["field"], "year");
    }
}

#[tokio::test]
async fn requires_a_search_term() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    anna.get("/api/search/text?artist=%20")
        .await
        .assert_error(422, "invalid");
}

#[tokio::test]
async fn imports_a_release_with_tracks_and_cover() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let input = json!({ "source": "discogs", "id": "7445961" });
    let release = anna.post("/api/releases/import", input.clone()).await.ok();
    assert_eq!(release["artist"], "Nirvana");
    assert_eq!(
        release["format"],
        "Vinyl, LP, Compilation, Reissue, 180 Gram"
    );
    assert_eq!(release["tracks"].as_array().unwrap().len(), 14);
    assert_eq!(
        release["tracks"][4],
        json!({ "position": "A5", "title": "Smells Like Teen Spirit", "duration": "5:01" })
    );
    assert_eq!(
        release["source_url"],
        "https://www.discogs.com/release/7445961"
    );
    assert_eq!(
        (&release["copies"], &release["wishlist_item_id"]),
        (&json!(0), &json!(null))
    );

    let cover = anna.get(release["cover_url"].as_str().unwrap()).await;
    assert_eq!(cover.status, 200);
    assert_eq!(cover.headers["content-type"], "image/jpeg");
    assert_eq!(
        cover.headers["cache-control"],
        "private, max-age=31536000, immutable"
    );
    // Turned upright and without metadata.
    let image = image::load_from_memory(&cover.body).unwrap();
    assert_eq!((image.width(), image.height()), (300, 400));

    // The list uses a smaller version.
    let id = release["id"].as_i64().unwrap();
    anna.add(id, json!({})).await;
    let small = anna.get("/api/collection").await.ok()[0]["cover_url"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(small.ends_with("&small=true"));
    assert_eq!(anna.get(&small).await.headers["content-type"], "image/jpeg");
    let release = anna.get(&format!("/api/releases/{id}")).await.ok();

    // The second import needs no request at all.
    let before = app.services.discogs.requests().len();
    assert_eq!(anna.post("/api/releases/import", input).await.ok(), release);
    assert_eq!(app.services.discogs.requests().len(), before);
    assert_eq!(app.services.images.requests_for(COVER_PATH).len(), 1);
}

#[tokio::test]
async fn imports_without_cover_and_tries_again_later() {
    let app = TestApp::start().await;
    app.services
        .images
        .on(COVER_PATH, |_| Reply::ok("<html>not an image</html>"));
    let mut anna = app.login(ANNA).await;
    let input = json!({ "source": "discogs", "id": "7445961" });
    let release = anna.post("/api/releases/import", input.clone()).await.ok();
    assert_eq!(release["cover_url"], json!(null));
    anna.get(&format!("/api/releases/{}/cover", release["id"]))
        .await
        .assert_error(404, "not_found");

    app.services
        .images
        .on(COVER_PATH, |_| Reply::ok(crate::support::JPEG));
    let again = anna.post("/api/releases/import", input).await.ok();
    assert_eq!(again["id"], release["id"]);
    assert!(again["cover_url"].is_string());
    assert_eq!(again["tracks"].as_array().unwrap().len(), 14);
}

#[tokio::test]
async fn refreshes_old_releases_but_keeps_them_when_the_source_fails() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let id = anna.import_nirvana().await;
    app.services.wikipedia.reply("/de", album_article());
    anna.post(&format!("/api/releases/{id}/description"), json!({}))
        .await
        .ok();
    let age = async || {
        sqlx::raw_sql("UPDATE releases SET fetched_at = 0; DELETE FROM api_cache;")
            .execute(&app.state.db)
            .await
            .unwrap();
    };

    age().await;
    app.services
        .discogs
        .reply_in_turn("/releases/7445961", vec![Reply::status(500, "")]);
    assert_eq!(anna.import_nirvana().await, id);

    age().await;
    let changed =
        include_str!("../fixtures/discogs/release_7445961.json").replace("Grunge", "Seattle Sound");
    app.services.discogs.reply("/releases/7445961", changed);
    assert_eq!(anna.import_nirvana().await, id);
    let release = anna.get(&format!("/api/releases/{id}")).await.ok();
    assert_eq!(release["styles"][0], "Seattle Sound");
    assert_eq!(release["tracks"].as_array().unwrap().len(), 14);
    // Cover and description survive.
    assert!(release["cover_url"].is_string());
    assert_eq!(
        release["description"]["url"],
        "https://de.wikipedia.org/wiki/Nirvana_(Album)"
    );
}

fn album_article() -> String {
    json!({ "query": { "pages": [{
        "title": "Nirvana (Album)", "index": 1, "fullurl": "https://de.wikipedia.org/wiki/Nirvana_(Album)",
        "extract": "Nirvana ist ein Kompilationsalbum der US-amerikanischen Band Nirvana.",
    }]}})
    .to_string()
}

#[tokio::test]
async fn finds_a_description_and_remembers_where_it_comes_from() {
    let app = TestApp::start().await;
    app.services.wikipedia.reply("/de", album_article());
    let mut anna = app.login(ANNA).await;
    let id = anna.import_nirvana().await;
    let path = format!("/api/releases/{id}/description");
    let expected = json!({
        "text": "Nirvana ist ein Kompilationsalbum der US-amerikanischen Band Nirvana.",
        "source": "wikipedia",
        "url": "https://de.wikipedia.org/wiki/Nirvana_(Album)",
        "language": "de",
    });
    assert_eq!(
        anna.post(&path, json!({})).await.ok()["description"],
        expected
    );
    assert!(app.services.lastfm.requests().is_empty());
    // The second time nothing is asked.
    assert_eq!(
        anna.post(&path, json!({})).await.ok()["description"],
        expected
    );
    assert_eq!(app.services.wikipedia.requests().len(), 1);
}

#[tokio::test]
async fn falls_back_to_lastfm_and_survives_failures() {
    let app = TestApp::start().await;
    app.services
        .wikipedia
        .reply_in_turn("/de", vec![Reply::status(500, "")]);
    app.services
        .lastfm
        .reply("/", include_str!("../fixtures/lastfm/album.json"));
    let mut anna = app.login(ANNA).await;
    let id = anna.import_nirvana().await;
    let release = anna
        .post(&format!("/api/releases/{id}/description"), json!({}))
        .await
        .ok();
    assert_eq!(release["description"]["source"], "lastfm");
    assert_eq!(release["description"]["language"], "en");
}

#[tokio::test]
async fn reports_unknown_releases() {
    let app = TestApp::start().await;
    app.services
        .discogs
        .reply_in_turn("/releases/1", vec![Reply::status(404, "{}")]);
    let mut anna = app.login(ANNA).await;
    anna.post(
        "/api/releases/import",
        json!({ "source": "discogs", "id": "1" }),
    )
    .await
    .assert_error(404, "not_found");
    anna.post(
        "/api/releases/import",
        json!({ "source": "spotify", "id": "1" }),
    )
    .await
    .assert_error(422, "invalid");
    anna.get("/api/releases/99")
        .await
        .assert_error(404, "not_found");
    anna.get("/api/releases/abc")
        .await
        .assert_error(404, "not_found");
    anna.post("/api/releases/99/description", json!({}))
        .await
        .assert_error(404, "not_found");
}

#[tokio::test]
async fn sends_each_key_only_to_its_own_service() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let id = anna.import_nirvana().await;
    anna.post(&format!("/api/releases/{id}/description"), json!({}))
        .await
        .ok();
    anna.get("/api/search/barcode?barcode=5012394144777")
        .await
        .ok();

    let services = &app.services;
    for (service, key) in [
        (&services.discogs, "discogs-token"),
        (&services.lastfm, "lastfm-key"),
        (&services.musicbrainz, ""),
        (&services.images, ""),
        (&services.wikipedia, ""),
    ] {
        let requests = service.requests();
        assert!(!requests.is_empty());
        for request in requests {
            assert_eq!(request.method, "GET");
            assert!(request.body.is_empty());
            let sent = format!(
                "{:?} {:?} {:?}",
                request.path, request.query, request.headers
            );
            for secret in [
                "discogs-token",
                "lastfm-key",
                "openrouter-key",
                "entra-client-secret",
            ] {
                assert_eq!(sent.contains(secret), secret == key, "{sent}");
            }
            // The user stays anonymous.
            assert!(!sent.to_lowercase().contains("anna"), "{sent}");
        }
    }
}
