use std::{collections::HashMap, sync::Arc};

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use rust_embed::Embed;
use tempfile::TempDir;
use tower::ServiceExt;

use super::router_with_frontend;
use crate::{config::Config, data_dir::DataDir, db, state::App, state::AppState};

/// Stands in for the frontend build, so the tests do not depend on it.
#[derive(Embed)]
#[folder = "tests/fixtures/frontend"]
struct TestFrontend;

async fn app(app_url: &str) -> (TempDir, AppState, Router) {
    let vars = HashMap::from([
        ("APP_URL", app_url),
        ("ENTRA_TENANT_ID", "aaaaaaaa-0000-0000-0000-000000000001"),
        ("ENTRA_CLIENT_ID", "bbbbbbbb-0000-0000-0000-000000000002"),
        ("ENTRA_CLIENT_SECRET", "secret"),
        ("ALLOWED_USERS", "anna@example.com"),
        ("SESSION_SECRET", "0123456789abcdef0123456789abcdef"),
        ("OPENROUTER_API_KEY", "key"),
        ("OPENROUTER_MODEL", "vendor/model"),
        ("DISCOGS_TOKEN", "token"),
    ]);
    let config = Config::from_lookup(|name| vars.get(name).map(|v| (*v).to_owned())).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let data_dir = DataDir::prepare(temp.path()).await.unwrap();
    let db = db::open(data_dir.root()).await.unwrap();
    let state = Arc::new(App {
        config,
        data_dir,
        db,
    });
    let router = router_with_frontend::<TestFrontend>(state.clone());
    (temp, state, router)
}

async fn send(router: &Router, request: Request<Body>) -> (StatusCode, HeaderMap, String) {
    let response = router.clone().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let body = body.collect().await.unwrap().to_bytes();
    (
        parts.status,
        parts.headers,
        String::from_utf8(body.to_vec()).unwrap(),
    )
}

async fn get(router: &Router, path: &str) -> (StatusCode, HeaderMap, String) {
    send(router, Request::get(path).body(Body::empty()).unwrap()).await
}

#[tokio::test]
async fn healthz_reports_the_database_state() {
    let (_temp, state, router) = app("https://vinyl.example.com").await;
    let (status, _, body) = get(&router, "/healthz").await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::OK, r#"{"status":"ok"}"#)
    );

    state.db.close().await;
    let (status, _, _) = get(&router, "/healthz").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn sends_security_headers_with_every_response() {
    let (_temp, _, router) = app("https://vinyl.example.com").await;
    for path in ["/", "/healthz", "/api/unknown", "/missing.js"] {
        let (_, headers, _) = get(&router, path).await;
        let csp = headers[header::CONTENT_SECURITY_POLICY].to_str().unwrap();
        assert!(csp.starts_with("default-src 'none'"), "{path}");
        assert!(!csp.contains("unsafe-inline"), "{path}");
        assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff", "{path}");
        assert!(
            headers.contains_key(header::STRICT_TRANSPORT_SECURITY),
            "{path}"
        );
    }
}

#[tokio::test]
async fn omits_hsts_on_localhost() {
    let (_temp, _, router) = app("http://localhost:8080").await;
    let (_, headers, _) = get(&router, "/").await;
    assert!(!headers.contains_key(header::STRICT_TRANSPORT_SECURITY));
}

#[tokio::test]
async fn serves_the_app_shell_for_client_side_routes() {
    let (_temp, _, router) = app("https://vinyl.example.com").await;
    for path in ["/", "/index.html", "/wunschliste", "/sammlung/12"] {
        let (status, headers, body) = get(&router, path).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(headers[header::CONTENT_TYPE], "text/html; charset=utf-8");
        assert_eq!(headers[header::CACHE_CONTROL], "no-cache");
        assert!(body.contains("<title>Test</title>"));
    }
}

#[tokio::test]
async fn caches_only_hashed_assets_forever() {
    let (_temp, _, router) = app("https://vinyl.example.com").await;
    let (_, headers, _) = get(&router, "/assets/index-abc123.js").await;
    assert_eq!(
        headers[header::CONTENT_TYPE],
        "text/javascript; charset=utf-8"
    );
    assert_eq!(
        headers[header::CACHE_CONTROL],
        "public, max-age=31536000, immutable"
    );
    let (_, headers, _) = get(&router, "/sw.js").await;
    assert_eq!(headers[header::CACHE_CONTROL], "no-cache");
    let (_, headers, _) = get(&router, "/manifest.webmanifest").await;
    assert_eq!(headers[header::CONTENT_TYPE], "application/manifest+json");
}

#[tokio::test]
async fn answers_not_modified_for_a_known_etag() {
    let (_temp, _, router) = app("https://vinyl.example.com").await;
    let (_, headers, _) = get(&router, "/").await;
    let request = Request::get("/")
        .header(header::IF_NONE_MATCH, &headers[header::ETAG])
        .body(Body::empty())
        .unwrap();
    let (status, _, body) = send(&router, request).await;
    assert_eq!((status, body.as_str()), (StatusCode::NOT_MODIFIED, ""));
}

#[tokio::test]
async fn does_not_hide_missing_files_and_unknown_endpoints_behind_the_app_shell() {
    let (_temp, _, router) = app("https://vinyl.example.com").await;
    let (status, _, _) = get(&router, "/assets/missing.js").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for path in ["/api", "/api/unknown", "/auth/unknown"] {
        let (status, _, body) = get(&router, path).await;
        assert_eq!(
            (status, body.as_str()),
            (StatusCode::NOT_FOUND, r#"{"code":"not_found"}"#),
            "{path}"
        );
    }
}

#[tokio::test]
async fn rejects_writes_to_static_files() {
    let (_temp, _, router) = app("https://vinyl.example.com").await;
    let request = Request::builder()
        .method(Method::POST)
        .uri("/")
        .body(Body::empty())
        .unwrap();
    let (status, _, _) = send(&router, request).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
}
