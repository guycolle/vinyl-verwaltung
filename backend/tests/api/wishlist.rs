//! The wishlist and the way from there into the collection.

use serde_json::json;

use crate::support::{TestApp, entra::ANNA};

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
