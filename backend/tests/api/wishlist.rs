//! The wishlist and the way from there into the collection.

use serde_json::json;

use crate::support::{Reply, TestApp, entra::ANNA};

#[tokio::test]
async fn adds_an_entry_once_and_changes_the_note() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let release = anna.import_nirvana().await;
    let first = anna
        .post(
            "/api/wishlist",
            json!({ "release_id": release, "notes": "Geburtstag" }),
        )
        .await
        .ok();
    let second = anna
        .post("/api/wishlist", json!({ "release_id": release }))
        .await
        .ok();
    assert_eq!(first, second);

    let list = anna.get("/api/wishlist").await.ok();
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(
        (&list[0]["title"], &list[0]["notes"]),
        (&json!("Nirvana"), &json!("Geburtstag"))
    );
    let seen = anna.get(&format!("/api/releases/{release}")).await.ok();
    assert_eq!(
        (&seen["wishlist_item_id"], &seen["wishlist_notes"]),
        (&first["id"], &json!("Geburtstag"))
    );

    let path = format!("/api/wishlist/{}", first["id"]);
    assert_eq!(
        anna.put(&path, json!({ "notes": "Max. 40 Franken" }))
            .await
            .status,
        204
    );
    assert_eq!(
        anna.get("/api/wishlist").await.ok()[0]["notes"],
        "Max. 40 Franken"
    );
    assert_eq!(anna.delete(&path).await.status, 204);
    assert_eq!(anna.get("/api/wishlist").await.ok(), json!([]));
    anna.delete(&path).await.assert_error(404, "not_found");
    anna.post("/api/wishlist", json!({ "release_id": 999 }))
        .await
        .assert_error(404, "not_found");
}

#[tokio::test]
async fn moves_an_entry_into_the_collection() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let release = anna.import_nirvana().await;
    let entry = anna
        .post("/api/wishlist", json!({ "release_id": release }))
        .await
        .ok();
    let path = format!("/api/wishlist/{}/purchase", entry["id"]);

    // An invalid purchase changes nothing.
    anna.post(&path, json!({ "price_cents": -5 }))
        .await
        .assert_error(422, "invalid");
    assert_eq!(
        anna.get("/api/wishlist")
            .await
            .ok()
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let item = anna
        .post(&path, json!({ "price_cents": 2990, "shop": "Rockers" }))
        .await
        .ok();
    assert_eq!(anna.get("/api/wishlist").await.ok(), json!([]));
    let item = anna
        .get(&format!("/api/collection/{}", item["id"]))
        .await
        .ok();
    assert_eq!(item["purchase"]["price_cents"], 2990);
    assert_eq!(item["release"]["id"], release);
    // Clicking twice does not add it twice.
    anna.post(&path, json!({}))
        .await
        .assert_error(404, "not_found");
    assert_eq!(
        anna.get("/api/collection")
            .await
            .ok()
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn shows_where_a_wanted_record_is_for_sale() {
    let app = TestApp::start_with(&[("AI_DAILY_LIMIT", "1")]).await;
    let mut anna = app.login(ANNA).await;
    let release = anna.import_nirvana().await;
    let wish = anna
        .post("/api/wishlist", json!({ "release_id": release }))
        .await
        .ok()["id"]
        .clone();
    app.services.discogs.reply(
        "/marketplace/stats/7445961",
        r#"{"lowest_price":{"currency":"CHF","value":18.5},"num_for_sale":26,"blocked_from_sale":false}"#,
    );
    let offers = format!("/api/wishlist/{wish}/offers");
    assert_eq!(
        anna.get(&offers).await.ok(),
        json!({
            "count": 26, "lowest_price_cents": 1850, "currency": "CHF",
            "url": "https://www.discogs.com/sell/release/7445961",
            "all_pressings_url": "https://www.discogs.com/sell/list?master_id=42476&format=Vinyl",
        })
    );
    // Looking at the offers costs nothing.
    assert!(app.services.openrouter.requests().is_empty());

    app.services.openrouter.reply(
        "/chat/completions",
        include_str!("../fixtures/openrouter/shops.json"),
    );
    let shops = format!("/api/wishlist/{wish}/shops");
    let found = anna.post(&shops, json!({})).await.ok();
    assert_eq!(
        found["shops"][0],
        json!({
            "name": "Rillenladen", "is_confirmed": true,
            "url": "https://www.rillenladen.example/lp/unter-dem-eis",
        })
    );
    // The search counts like a photo.
    anna.post(&shops, json!({}))
        .await
        .assert_error(429, "ai_limit_reached");
    assert_eq!(app.services.openrouter.requests().len(), 1);
}

#[tokio::test]
async fn has_no_offers_for_a_record_that_discogs_does_not_know() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let release = anna.import_nirvana().await;
    let wish = anna
        .post("/api/wishlist", json!({ "release_id": release }))
        .await
        .ok()["id"]
        .clone();
    app.services
        .discogs
        .on("/marketplace/stats/7445961", |_| Reply::status(404, "{}"));
    let offers = anna.get(&format!("/api/wishlist/{wish}/offers")).await.ok();
    assert_eq!(offers, json!(null));
}
