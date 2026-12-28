//! Records that no source knows.

use serde_json::{Value, json};

use crate::support::{
    Answer, Browser, JPEG, TestApp,
    entra::{ANNA, BERT},
};

const PATH: &str = "/api/releases/manual";

async fn create(browser: &mut Browser, release: Value, cover: Option<&[u8]>) -> Answer {
    let release = release.to_string();
    let mut parts = vec![("release", None, release.as_bytes())];
    if let Some(cover) = cover {
        parts.push(("cover", Some("foto.heic"), cover));
    }
    browser.post_form(PATH, &parts).await
}

#[tokio::test]
async fn creates_a_release_with_cover_and_tracks() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let input = json!({
        "artist": " Schülerband 3b ", "title": "Live in der Aula", "year": 1983, "label": "Eigenpressung",
        "barcode": "5 012394 144777", "genres": ["Rock", " "], "description": "Auflage 100 Stück.",
        "tracks": [{ "position": "A1", "title": "Intro", "duration": "1:02" }, { "title": " " }, { "title": "Zugabe" }],
    });
    let heic = include_bytes!("../fixtures/images/photo.heic");
    let id = create(&mut anna, input, Some(heic)).await.ok()["id"].clone();
    let release = anna.get(&format!("/api/releases/{id}")).await.ok();
    assert_eq!(release["artist"], "Schülerband 3b");
    assert_eq!(release["barcode"], "5012394144777");
    assert_eq!(release["genres"], json!(["Rock"]));
    assert_eq!(release["source"], json!(null));
    assert_eq!(release["description"]["source"], "manual");
    let titles: Vec<_> = release["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["Intro", "Zugabe"]);
    let cover = anna.get(release["cover_url"].as_str().unwrap()).await;
    assert_eq!(cover.headers["content-type"], "image/jpeg");
    assert!(!cover.body.windows(13).any(|w| w == b"Secret Camera"));
}

#[tokio::test]
async fn requires_artist_and_title() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    for (input, field) in [
        (json!({ "title": "x" }), "artist"),
        (json!({ "artist": "x", "title": "  " }), "title"),
        (json!({ "artist": "x", "title": "x", "year": 1492 }), "year"),
        (
            json!({ "artist": "x", "title": "x", "barcode": "12" }),
            "barcode",
        ),
        (json!({ "artist": 1 }), "release"),
    ] {
        let answer = create(&mut anna, input, None).await;
        answer.assert_error(422, "invalid");
        assert_eq!(answer.json()["field"], field);
    }
    anna.post_form(PATH, &[]).await.assert_error(422, "invalid");
    anna.post(PATH, json!({}))
        .await
        .assert_error(422, "invalid");
}

#[tokio::test]
async fn accepts_only_images_up_to_10_megabytes() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let input = json!({ "artist": "x", "title": "x" });
    let svg = b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>";
    create(&mut anna, input.clone(), Some(svg))
        .await
        .assert_error(415, "unsupported_image");

    let mut large = JPEG.to_vec();
    large.resize(10 * 1024 * 1024 + 1, 0);
    create(&mut anna, input.clone(), Some(&large))
        .await
        .assert_error(413, "too_large");
    large.resize(12 * 1024 * 1024, 0);
    create(&mut anna, input.clone(), Some(&large))
        .await
        .assert_error(413, "too_large");
    // Trailing zeros are fine for a JPEG, so this one is exactly at the limit.
    large.truncate(10 * 1024 * 1024);
    create(&mut anna, input, Some(&large)).await.ok();
}

#[tokio::test]
async fn deletes_a_manual_release_with_its_last_copy() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let mut bert = app.login(BERT).await;
    let release = create(&mut anna, json!({ "artist": "x", "title": "y" }), None)
        .await
        .ok()["id"]
        .as_i64()
        .unwrap();
    let path = format!("/api/releases/{release}");
    let hers = anna.add(release, json!({})).await;
    let his = bert.add(release, json!({})).await;
    anna.delete(&format!("/api/collection/{hers}")).await.ok();
    anna.get(&path).await.ok();
    bert.delete(&format!("/api/collection/{his}")).await.ok();
    anna.get(&path).await.assert_error(404, "not_found");
}
