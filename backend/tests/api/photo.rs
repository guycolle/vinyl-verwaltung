//! Recognition of photos, generated descriptions and the daily limit for both.

use std::time::Duration;

use serde_json::{Value, json};

use crate::support::{
    Answer, Browser, JPEG, Reply, TestApp,
    entra::{ANNA, BERT},
};

const COMPLETIONS: &str = "/chat/completions";
const RECOGNITION: &str = include_str!("../fixtures/openrouter/recognition.json");
const DESCRIPTION: &str = include_str!("../fixtures/openrouter/description.json");

async fn recognize(browser: &mut Browser, photo: &[u8]) -> Answer {
    browser
        .post_form("/api/recognize", &[("photo", Some("foto.jpg"), photo)])
        .await
}

/// The fixture, but the text of the model is no JSON.
fn chatter() -> Reply {
    let mut answer: Value = serde_json::from_str(RECOGNITION).unwrap();
    answer["choices"][0]["message"]["content"] = json!("Das ist wohl Nirvana!");
    Reply::ok(answer.to_string())
}

async fn usage(app: &TestApp) -> Vec<(String, i64, i64)> {
    sqlx::query_as("SELECT model, prompt_tokens, completion_tokens FROM ai_usage ORDER BY id")
        .fetch_all(&app.state.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn finds_an_album_from_a_photo() {
    let app = TestApp::start().await;
    app.services.openrouter.reply(COMPLETIONS, RECOGNITION);
    let mut anna = app.login(ANNA).await;
    let seen = recognize(&mut anna, JPEG).await.ok();
    assert_eq!(seen["artist"], "Nirvana");
    assert_eq!(seen["catalog_number"], "B0023396-01");
    assert_eq!(seen["confidence"], 0.94);
    assert_eq!(seen["remaining"], 49);
    assert_eq!(
        usage(&app).await,
        [("vendor/vision-model".to_owned(), 1402, 61)]
    );

    // The model gets a small, upright picture without metadata.
    let request: Value =
        serde_json::from_slice(&app.services.openrouter.requests()[0].body).unwrap();
    let url = request["messages"][1]["content"][1]["image_url"]["url"]
        .as_str()
        .unwrap();
    let sent = base64::Engine::decode(
        &base64::engine::general_purpose::STANDARD,
        url.strip_prefix("data:image/jpeg;base64,").unwrap(),
    )
    .unwrap();
    let image = image::load_from_memory(&sent).unwrap();
    assert_eq!((image.width(), image.height()), (300, 400));
    assert!(!sent.windows(4).any(|w| w == b"Exif"));

    // The pressing with the catalog number from the photo comes first.
    let albums = anna
        .get("/api/search/text?artist=Nirvana&title=Nirvana&catalog_number=B0023396-01")
        .await
        .ok();
    let master = albums["albums"][0]["master_id"].as_i64().unwrap();
    let list = anna
        .get(&format!(
            "/api/masters/{master}/pressings?catalog_number=B0023396-01"
        ))
        .await
        .ok();
    assert_eq!(list["pressings"][0]["catalog_number"], "B0023396-01");
    assert_eq!(list["pressings"][0]["matches_catalog_number"], true);
}

#[tokio::test]
async fn asks_again_once_after_an_unusable_answer() {
    let app = TestApp::start().await;
    app.services
        .openrouter
        .reply_in_turn(COMPLETIONS, vec![chatter(), Reply::ok(RECOGNITION)]);
    let mut anna = app.login(ANNA).await;
    let seen = recognize(&mut anna, JPEG).await.ok();
    assert_eq!(seen["title"], "Nirvana");
    // Both calls cost money.
    assert_eq!(seen["remaining"], 48);

    app.services
        .openrouter
        .reply_in_turn(COMPLETIONS, vec![chatter()]);
    let before = app.services.openrouter.requests().len();
    recognize(&mut anna, JPEG)
        .await
        .assert_error(502, "ai_unusable");
    assert_eq!(app.services.openrouter.requests().len(), before + 2);
}

#[tokio::test]
async fn does_not_count_rejected_calls() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    for status in [401, 402, 404, 429] {
        app.services
            .openrouter
            .reply_in_turn(COMPLETIONS, vec![Reply::status(status, "{}")]);
        recognize(&mut anna, JPEG)
            .await
            .assert_error(502, "ai_unavailable");
    }
    assert_eq!(usage(&app).await, []);
    // Here the model may have been running.
    app.services
        .openrouter
        .reply_in_turn(COMPLETIONS, vec![Reply::status(502, "{}")]);
    recognize(&mut anna, JPEG)
        .await
        .assert_error(502, "ai_unavailable");
    assert_eq!(usage(&app).await.len(), 1);
}

#[tokio::test]
async fn limits_calls_per_user_and_day() {
    let app = TestApp::start_with(&[("AI_DAILY_LIMIT", "2")]).await;
    app.services.openrouter.reply(COMPLETIONS, RECOGNITION);
    let mut anna = app.login(ANNA).await;
    assert_eq!(recognize(&mut anna, JPEG).await.ok()["remaining"], 1);
    assert_eq!(recognize(&mut anna, JPEG).await.ok()["remaining"], 0);
    recognize(&mut anna, JPEG)
        .await
        .assert_error(429, "ai_limit_reached");
    assert_eq!(app.services.openrouter.requests().len(), 2);

    // Everybody has a limit of their own.
    let mut bert = app.login(BERT).await;
    assert_eq!(recognize(&mut bert, JPEG).await.ok()["remaining"], 1);

    // Everything else still works.
    anna.get("/api/search/barcode?barcode=602547378781")
        .await
        .ok();

    // The next day.
    sqlx::query("UPDATE ai_usage SET created_at = created_at - 86400")
        .execute(&app.state.db)
        .await
        .unwrap();
    assert_eq!(recognize(&mut anna, JPEG).await.ok()["remaining"], 1);
}

#[tokio::test]
async fn parallel_calls_cannot_exceed_the_limit() {
    let app = TestApp::start_with(&[("AI_DAILY_LIMIT", "3")]).await;
    app.services.openrouter.reply(COMPLETIONS, RECOGNITION);
    let anna = app.login(ANNA).await;
    let calls = (0..10).map(|_| {
        let mut anna = anna.clone();
        tokio::spawn(async move { recognize(&mut anna, JPEG).await.status })
    });
    let mut accepted = 0;
    for call in calls.collect::<Vec<_>>() {
        if call.await.unwrap() == 200 {
            accepted += 1;
        }
    }
    assert_eq!(accepted, 3);
    assert_eq!(app.services.openrouter.requests().len(), 3);
}

#[tokio::test]
async fn checks_the_photo_before_it_costs_anything() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    recognize(&mut anna, b"%PDF-1.7")
        .await
        .assert_error(415, "unsupported_image");
    recognize(&mut anna, b"")
        .await
        .assert_error(415, "unsupported_image");
    let mut large = JPEG.to_vec();
    large.resize(10 * 1024 * 1024 + 1, 0);
    recognize(&mut anna, &large)
        .await
        .assert_error(413, "too_large");
    anna.post_form("/api/recognize", &[])
        .await
        .assert_error(422, "invalid");
    assert!(app.services.openrouter.requests().is_empty());
    assert_eq!(usage(&app).await, []);
}

#[tokio::test]
async fn writes_a_description_only_if_nobody_else_has_one() {
    let app = TestApp::start().await;
    app.services.openrouter.reply(COMPLETIONS, DESCRIPTION);
    let mut anna = app.login(ANNA).await;
    let id = anna.import_nirvana().await;
    let path = format!("/api/releases/{id}/description");
    let description = anna.post(&path, json!({})).await.ok()["description"].clone();
    assert_eq!(description["source"], "ai");
    assert_eq!(description["url"], Value::Null);
    assert!(
        description["text"]
            .as_str()
            .unwrap()
            .starts_with("Die europäische Pressung von 2015")
    );

    // The model only saw data from Discogs.
    let request: Value =
        serde_json::from_slice(&app.services.openrouter.requests()[0].body).unwrap();
    let facts: Value =
        serde_json::from_str(request["messages"][1]["content"].as_str().unwrap()).unwrap();
    assert_eq!(
        (&facts["label"], &facts["year"]),
        (&json!("DGC"), &json!(2015))
    );
    assert_eq!(facts["tracks"].as_array().unwrap().len(), 14);

    // It is kept, so it costs only once.
    anna.post(&path, json!({})).await.ok();
    assert_eq!(app.services.openrouter.requests().len(), 1);
}

#[tokio::test]
async fn waits_for_a_written_description_when_a_source_is_down() {
    let app = TestApp::start().await;
    app.services.openrouter.reply(COMPLETIONS, DESCRIPTION);
    app.services
        .lastfm
        .reply_in_turn("/", vec![Reply::status(500, "")]);
    let mut anna = app.login(ANNA).await;
    let id = anna.import_nirvana().await;
    let release = anna
        .post(&format!("/api/releases/{id}/description"), json!({}))
        .await
        .ok();
    assert_eq!(release["description"], Value::Null);
    assert!(app.services.openrouter.requests().is_empty());
}

#[tokio::test]
async fn a_release_stays_usable_without_ai() {
    let app = TestApp::start_with(&[("AI_DAILY_LIMIT", "0")]).await;
    let mut anna = app.login(ANNA).await;
    let id = anna.import_nirvana().await;
    let release = anna
        .post(&format!("/api/releases/{id}/description"), json!({}))
        .await
        .ok();
    assert_eq!(release["description"], Value::Null);
    anna.add(id, json!({})).await;
    recognize(&mut anna, JPEG)
        .await
        .assert_error(429, "ai_limit_reached");
    assert!(app.services.openrouter.requests().is_empty());
}

#[tokio::test]
async fn keeps_a_generated_description_when_the_user_leaves_the_page() {
    let app = TestApp::start().await;
    app.services.openrouter.reply(COMPLETIONS, DESCRIPTION);
    let mut anna = app.login(ANNA).await;
    let id = anna.import_nirvana().await;
    let path = format!("/api/releases/{id}/description");

    let first = anna.post(&path, json!({}));
    let gave_up = tokio::time::timeout(Duration::from_millis(1), first).await;
    assert!(gave_up.is_err());
    let release = anna.post(&path, json!({})).await.ok();
    assert_eq!(release["description"]["source"], "ai");
    assert_eq!(app.services.openrouter.requests().len(), 1);
}
