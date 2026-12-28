//! Adding, changing and deleting records of the collection.

use serde_json::{Value, json};

use crate::support::{
    TestApp,
    entra::{ANNA, BERT},
};

fn full_purchase() -> Value {
    json!({
        "purchase_date": "2026-11-28",
        "shop": " Rockers ",
        "price_cents": 3850,
        "currency": "CHF",
        "media_condition": "VG+",
        "sleeve_condition": "NM",
        "notes": "Beilage fehlt",
    })
}

#[tokio::test]
async fn adds_changes_and_deletes_a_record() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let release = anna.import_nirvana().await;
    let id = anna.add(release, full_purchase()).await;

    let list = anna.get("/api/collection").await.ok();
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["id"], id);
    assert_eq!(list[0]["artist"], "Nirvana");
    assert_eq!(list[0]["genres"], json!(["Rock"]));
    assert_eq!(list[0]["purchase_date"], "2026-11-28");
    assert_eq!(list[0]["media_condition"], "VG+");

    let path = format!("/api/collection/{id}");
    let item = anna.get(&path).await.ok();
    let mut expected = full_purchase();
    expected["shop"] = json!("Rockers");
    assert_eq!(item["purchase"], expected);
    assert_eq!(item["release"]["copies"], 1);

    let change = json!({ "price_cents": 4000, "currency": "EUR", "notes": "  " });
    assert_eq!(anna.put(&path, change).await.status, 204);
    let purchase = &anna.get(&path).await.ok()["purchase"];
    assert_eq!(
        (&purchase["price_cents"], &purchase["currency"]),
        (&json!(4000), &json!("EUR"))
    );
    // Fields that are left out are emptied.
    assert_eq!(
        (&purchase["shop"], &purchase["notes"]),
        (&json!(null), &json!(null))
    );

    assert_eq!(anna.delete(&path).await.status, 204);
    anna.get(&path).await.assert_error(404, "not_found");
    assert_eq!(anna.get("/api/collection").await.ok(), json!([]));
    // The release stays in the catalog.
    anna.get(&format!("/api/releases/{release}")).await.ok();
}

#[tokio::test]
async fn accepts_several_copies_of_a_release() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let release = anna.import_nirvana().await;
    anna.add(release, json!({})).await;
    anna.add(release, json!({})).await;
    assert_eq!(
        anna.get(&format!("/api/releases/{release}")).await.ok()["copies"],
        2
    );
    assert_eq!(
        anna.get("/api/collection")
            .await
            .ok()
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test]
async fn counts_other_pressings_of_the_same_album() {
    let app = TestApp::start().await;
    let other = include_str!("../fixtures/discogs/release_7445961.json")
        .replace("\"id\": 7445961", "\"id\": 7802791");
    app.services.discogs.reply("/releases/7802791", other);
    let mut anna = app.login(ANNA).await;
    let owned = anna.import_nirvana().await;
    anna.add(owned, json!({})).await;
    let other = anna
        .post(
            "/api/releases/import",
            json!({ "source": "discogs", "id": "7802791" }),
        )
        .await
        .ok();
    assert_ne!(other["id"], owned);
    assert_eq!(
        (&other["copies"], &other["other_pressings"]),
        (&json!(0), &json!(1))
    );
}

#[tokio::test]
async fn validates_the_purchase() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let release = anna.import_nirvana().await;
    for (field, value) in [
        ("purchase_date", json!("2999-01-01")),
        ("purchase_date", json!("1850-01-01")),
        ("price_cents", json!(-1)),
        ("price_cents", json!(1_000_000_000)),
        ("currency", json!("Fr.")),
        ("shop", json!("x".repeat(101))),
        ("notes", json!("x".repeat(5001))),
    ] {
        let mut input = json!({ "release_id": release });
        input[field] = value;
        let answer = anna.post("/api/collection", input).await;
        answer.assert_error(422, "invalid");
        assert_eq!(answer.json()["field"], field);
    }
    for (field, value) in [
        ("purchase_date", json!("2026-02-30")),
        ("media_condition", json!("EX")),
        ("price_cents", json!(19.9)),
    ] {
        let mut input = json!({ "release_id": release });
        input[field] = value;
        anna.post("/api/collection", input)
            .await
            .assert_error(422, "invalid");
    }
    anna.post("/api/collection", json!({ "release_id": 999 }))
        .await
        .assert_error(404, "not_found");
    assert_eq!(anna.get("/api/collection").await.ok(), json!([]));
}

#[tokio::test]
async fn accepts_every_goldmine_grade() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let release = anna.import_nirvana().await;
    for grade in ["M", "NM", "VG+", "VG", "G+", "G", "F", "P"] {
        let id = anna
            .add(
                release,
                json!({ "media_condition": grade, "sleeve_condition": grade }),
            )
            .await;
        let item = anna.get(&format!("/api/collection/{id}")).await.ok();
        assert_eq!(item["purchase"]["media_condition"], grade);
        assert_eq!(item["purchase"]["sleeve_condition"], grade);
    }
}

#[tokio::test]
async fn suggests_only_the_shops_of_the_user() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let release = anna.import_nirvana().await;
    for shop in ["Rockers", "16 Tons", "Rockers", ""] {
        anna.add(release, json!({ "shop": shop })).await;
    }
    let mut bert = app.login(BERT).await;
    bert.add(release, json!({ "shop": "Berts Geheimtipp" }))
        .await;
    assert_eq!(
        anna.get("/api/collection/shops").await.ok(),
        json!(["Rockers", "16 Tons"])
    );
}

#[tokio::test]
async fn never_gives_the_id_of_a_deleted_record_to_another_one() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let release = anna.import_nirvana().await;
    let first = anna.add(release, json!({})).await;
    anna.delete(&format!("/api/collection/{first}")).await;
    assert_ne!(anna.add(release, json!({})).await, first);
}
