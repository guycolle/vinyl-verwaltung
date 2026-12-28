use std::time::Instant;

use serde_json::Value;

use super::*;
use crate::sources::testing::{MockService, Reply};

const UNLIMITED: Limit = Limit {
    per_minute: 60_000,
    burst: 1000,
};

async fn service(limit: Limit) -> (MockService, Upstream) {
    let mock = MockService::start().await;
    let (http, _) = mock.setup().await;
    let upstream = http.service("test", &mock.url, limit).unwrap();
    (mock, upstream)
}

async fn get(upstream: &Upstream, path: &str) -> Result<Value> {
    upstream
        .get_json(path, &[("q", "a&b ü")], lifetime::SEARCH)
        .await
}

#[tokio::test]
async fn asks_only_once_while_the_answer_is_valid() {
    let (mock, upstream) = service(UNLIMITED).await;
    mock.reply("/x", r#"{"n":1}"#);
    for _ in 0..3 {
        assert_eq!(get(&upstream, "/x").await.unwrap()["n"], 1);
    }
    assert_eq!(mock.requests().len(), 1);
    assert_eq!(mock.requests()[0].query["q"], "a&b ü");

    sqlx::query("UPDATE api_cache SET expires_at = unixepoch() - 1")
        .execute(&upstream.db)
        .await
        .unwrap();
    get(&upstream, "/x").await.unwrap();
    assert_eq!(mock.requests().len(), 2);

    let remaining: i64 = sqlx::query_scalar("SELECT expires_at - unixepoch() FROM api_cache")
        .fetch_one(&upstream.db)
        .await
        .unwrap();
    assert!((86_390..=86_400).contains(&remaining), "{remaining}");
    assert_eq!(cache::delete_expired(&upstream.db).await.unwrap(), 0);
}

#[tokio::test]
async fn does_not_store_unusable_answers() {
    let (mock, upstream) = service(UNLIMITED).await;
    mock.reply("/x", "<html>");
    assert!(matches!(
        get(&upstream, "/x").await,
        Err(SourceError::Unavailable { .. })
    ));
    mock.reply("/x", "{}");
    get(&upstream, "/x").await.unwrap();
}

#[tokio::test]
async fn waits_and_retries_when_the_service_is_busy() {
    let (mock, upstream) = service(UNLIMITED).await;
    mock.reply_in_turn(
        "/x",
        vec![
            Reply::status(429, "slow down").header("retry-after", "1"),
            Reply::status(503, ""),
            Reply::ok("{}"),
        ],
    );
    let start = Instant::now();
    get(&upstream, "/x").await.unwrap();
    assert_eq!(mock.requests().len(), 3);
    assert!(
        start.elapsed() >= Duration::from_secs(1),
        "ignored Retry-After"
    );
}

#[tokio::test]
async fn gives_up_after_three_attempts() {
    let (mock, upstream) = service(UNLIMITED).await;
    mock.reply_in_turn("/busy", vec![Reply::status(429, "")]);
    mock.reply_in_turn("/broken", vec![Reply::status(500, "")]);
    assert!(matches!(
        get(&upstream, "/busy").await,
        Err(SourceError::Busy { .. })
    ));
    assert!(matches!(
        get(&upstream, "/broken").await,
        Err(SourceError::Unavailable { .. })
    ));
    assert_eq!(
        (
            mock.requests_for("/busy").len(),
            mock.requests_for("/broken").len()
        ),
        (3, 3)
    );
}

#[tokio::test]
async fn does_not_wait_for_a_long_time() {
    let (mock, upstream) = service(UNLIMITED).await;
    mock.reply_in_turn(
        "/x",
        vec![Reply::status(429, "").header("retry-after", "3600")],
    );
    assert!(matches!(
        get(&upstream, "/x").await,
        Err(SourceError::Busy { .. })
    ));
    assert_eq!(mock.requests().len(), 1);
}

#[tokio::test]
async fn does_not_repeat_requests_that_cannot_succeed() {
    let (mock, upstream) = service(UNLIMITED).await;
    mock.reply_in_turn("/secret", vec![Reply::status(401, "{}")]);
    mock.reply_in_turn("/missing", vec![Reply::status(404, "{}")]);
    assert!(matches!(
        get(&upstream, "/secret").await,
        Err(SourceError::Unauthorized { .. })
    ));
    assert!(matches!(
        get(&upstream, "/missing").await,
        Err(SourceError::NotFound { .. })
    ));
    assert_eq!(mock.requests().len(), 2);
}

#[tokio::test]
async fn keeps_the_rate_limit() {
    // Two at once, then ten per second.
    let (mock, upstream) = service(Limit {
        per_minute: 600,
        burst: 2,
    })
    .await;
    for path in ["/1", "/2", "/3", "/4", "/5"] {
        mock.reply(path, "{}");
    }
    let start = Instant::now();
    for path in ["/1", "/2", "/3", "/4", "/5"] {
        get(&upstream, path).await.unwrap();
    }
    assert!(
        start.elapsed() >= Duration::from_millis(280),
        "{:?}",
        start.elapsed()
    );
}

#[tokio::test]
async fn never_reveals_the_key() {
    let mock = MockService::start().await;
    let (http, _) = mock.setup().await;
    let upstream = http
        // Nothing listens on this port.
        .service("test", "http://127.0.0.1:1", UNLIMITED)
        .unwrap()
        .with_secret_parameter("api_key", SecretString::from("top-secret"));
    let error = get(&upstream, "/x").await.unwrap_err();
    assert!(
        !format!("{error} {error:?} {upstream:?}").contains("top-secret"),
        "{error:?}"
    );

    let upstream = http
        .service("test", &mock.url, UNLIMITED)
        .unwrap()
        .with_secret_parameter("api_key", SecretString::from("top-secret"));
    mock.reply("/x", "{}");
    get(&upstream, "/x").await.unwrap();
    assert_eq!(mock.requests()[0].query["api_key"], "top-secret");
    let key: String = sqlx::query_scalar("SELECT key FROM api_cache")
        .fetch_one(&upstream.db)
        .await
        .unwrap();
    assert_eq!(key, "/x?q=a%26b+%C3%BC");
}

#[tokio::test]
async fn rejects_answers_that_are_too_large() {
    let (mock, upstream) = service(UNLIMITED).await;
    mock.reply("/x", vec![b' '; MAX_JSON_BYTES + 1]);
    assert!(matches!(
        get(&upstream, "/x").await,
        Err(SourceError::Unavailable { .. })
    ));
}
