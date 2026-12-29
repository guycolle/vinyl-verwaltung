//! Nobody can see or change what belongs to somebody else.

use axum::http::Method;
use serde_json::{Value, json};

use crate::support::{
    Browser, TestApp,
    entra::{ANNA, BERT},
};

/// Everything that a user has.
async fn belongings(browser: &mut Browser, item: i64) -> [Value; 4] {
    [
        browser.get("/api/collection").await.ok(),
        browser.get(&format!("/api/collection/{item}")).await.ok(),
        browser.get("/api/wishlist").await.ok(),
        browser.get("/api/collection/shops").await.ok(),
    ]
}

#[tokio::test]
async fn protects_records_of_other_users() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let release = anna.import_nirvana().await;
    let item = anna
        .add(
            release,
            json!({ "shop": "Rockers", "price_cents": 100, "notes": "privat" }),
        )
        .await;
    let wish = anna
        .post(
            "/api/wishlist",
            json!({ "release_id": release, "notes": "privat" }),
        )
        .await
        .ok()["id"]
        .as_i64()
        .unwrap();
    let before = belongings(&mut anna, item).await;

    let mut bert = app.login(BERT).await;
    let body = json!({ "notes": "von Bert", "price_cents": 1 });
    for (method, path) in [
        (Method::GET, format!("/api/collection/{item}")),
        (Method::PUT, format!("/api/collection/{item}")),
        (Method::DELETE, format!("/api/collection/{item}")),
        (Method::PUT, format!("/api/wishlist/{wish}")),
        (Method::DELETE, format!("/api/wishlist/{wish}")),
        (Method::POST, format!("/api/wishlist/{wish}/purchase")),
        (Method::GET, format!("/api/wishlist/{wish}/offers")),
        (Method::POST, format!("/api/wishlist/{wish}/shops")),
    ] {
        let answer = bert
            .request(method.clone(), &path, Some(body.clone()))
            .await;
        assert_eq!(answer.status, 404, "{method} {path}");
        // The same answer as for a record that does not exist.
        let missing = path
            .replace(&format!("/{item}"), "/9999")
            .replace(&format!("/{wish}"), "/9999");
        let other = bert
            .request(method.clone(), &missing, Some(body.clone()))
            .await;
        assert_eq!(
            (answer.status, answer.body),
            (other.status, other.body),
            "{method} {path}"
        );
    }
    assert_eq!(bert.get("/api/collection").await.ok(), json!([]));
    assert_eq!(bert.get("/api/wishlist").await.ok(), json!([]));
    assert_eq!(bert.get("/api/collection/shops").await.ok(), json!([]));
    assert_eq!(belongings(&mut anna, item).await, before);
}

#[tokio::test]
async fn does_not_reveal_what_others_own() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let release = anna.import_nirvana().await;
    anna.add(release, json!({})).await;
    anna.post("/api/wishlist", json!({ "release_id": release }))
        .await
        .ok();

    let mut bert = app.login(BERT).await;
    let seen = bert.get(&format!("/api/releases/{release}")).await.ok();
    assert_eq!(
        (
            &seen["copies"],
            &seen["other_pressings"],
            &seen["wishlist_item_id"]
        ),
        (&json!(0), &json!(0), &json!(null))
    );
    let hits = bert
        .get("/api/search/barcode?barcode=602547378781")
        .await
        .ok();
    assert_eq!(hits["pressings"][0]["in_collection"], false);
}

#[tokio::test]
async fn ignores_a_user_id_in_the_input() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let release = anna.import_nirvana().await;
    let mut bert = app.login(BERT).await;
    bert.add(release, json!({ "user_id": 1 })).await;
    assert_eq!(anna.get("/api/collection").await.ok(), json!([]));
    assert_eq!(
        bert.get("/api/collection")
            .await
            .ok()
            .as_array()
            .unwrap()
            .len(),
        1
    );
}
