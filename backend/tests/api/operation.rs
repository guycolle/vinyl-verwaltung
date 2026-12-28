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
async fn check_tries_all_services_once() {
    let app = TestApp::start().await;
    let services = &app.services;
    let release = include_str!("../fixtures/discogs/release_7445961.json")
        .replace("https://img.discogs.com", &services.images.url);
    services.discogs.reply("/releases/249504", release);
    services.openrouter.reply(
        "/chat/completions",
        include_str!("../fixtures/openrouter/recognition.json"),
    );
    assert!(check::run(&app.state.config).await.unwrap());
    assert_eq!(services.openrouter.requests().len(), 1);
    assert_eq!(services.images.requests_for(COVER_PATH).len(), 1);

    services.openrouter.reply_in_turn(
        "/chat/completions",
        vec![Reply::status(
            404,
            r#"{"error":{"message":"No endpoints found"}}"#,
        )],
    );
    assert!(!check::run(&app.state.config).await.unwrap());
    services
        .discogs
        .reply_in_turn("/releases/249504", vec![Reply::status(401, "{}")]);
    assert!(!check::run(&app.state.config).await.unwrap());
}
