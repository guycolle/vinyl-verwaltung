use serde_json::{Value, json};

use crate::support::{
    Browser, TestApp,
    entra::{ANNA, BERT},
};

async fn own(browser: &mut Browser, genres: Value, purchase: Value) {
    let release = json!({ "artist": "x", "title": "y", "genres": genres }).to_string();
    let answer = browser
        .post_form(
            "/api/releases/manual",
            &[("release", None, release.as_bytes())],
        )
        .await;
    let id = answer.ok()["id"].as_i64().unwrap();
    browser.add(id, purchase).await;
}

#[tokio::test]
async fn counts_records_prices_and_genres() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    assert_eq!(
        anna.get("/api/statistics").await.ok(),
        json!({ "records": 0, "records_without_price": 0, "spent": [], "genres": [] })
    );

    own(&mut anna, json!(["Rock"]), json!({ "price_cents": 2990 })).await;
    own(
        &mut anna,
        json!(["Rock", "Pop"]),
        json!({ "price_cents": 1005 }),
    )
    .await;
    own(
        &mut anna,
        json!(["Jazz"]),
        json!({ "price_cents": 0, "currency": "EUR" }),
    )
    .await;
    own(&mut anna, json!(["Rock"]), json!({})).await;
    own(&mut anna, json!([]), json!({})).await;
    let mut bert = app.login(BERT).await;
    own(
        &mut bert,
        json!(["Klassik"]),
        json!({ "price_cents": 99900 }),
    )
    .await;

    assert_eq!(
        anna.get("/api/statistics").await.ok(),
        json!({
            "records": 5,
            "records_without_price": 2,
            "spent": [
                { "currency": "CHF", "cents": 3995, "records": 2 },
                { "currency": "EUR", "cents": 0, "records": 1 },
            ],
            "genres": [
                { "genre": "Rock", "records": 3 },
                { "genre": null, "records": 1 },
                { "genre": "Jazz", "records": 1 },
                { "genre": "Pop", "records": 1 },
            ],
        })
    );
}
