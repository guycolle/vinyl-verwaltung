//! Login, sessions, allowlist and CSRF protection.

use axum::{
    body::Body,
    http::{Method, Request, header},
};
use serde_json::json;
use tower_sessions::SessionStore;
use vinyl_verwaltung::auth::{COOKIE_NAME, CSRF_HEADER};

use crate::support::{
    APP_URL, TestApp,
    entra::{ANNA, BERT, MALLORY},
};

async fn user_count(app: &TestApp) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&app.state.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn signs_in_and_creates_the_user_once() {
    let app = TestApp::start().await;
    let me = app.login(ANNA).await.get("/api/me").await.ok();
    assert_eq!(me["display_name"], "Anna Muster");
    assert_eq!(me["email"], "anna@example.com");

    app.login(ANNA).await;
    assert_eq!(user_count(&app).await, 1);
}

#[tokio::test]
async fn identifies_users_by_object_id_when_the_email_changes() {
    let app = TestApp::start().await;
    app.login(BERT).await;
    let mut renamed = BERT;
    renamed.email = "bert.neu@example.com";
    let me = app.login(renamed).await.get("/api/me").await.ok();
    assert_eq!(me["email"], "bert.neu@example.com");
    assert_eq!(user_count(&app).await, 1);
}

#[tokio::test]
async fn rejects_users_who_are_not_on_the_allowlist() {
    let app = TestApp::start().await;
    app.entra.use_account(MALLORY);
    let mut browser = app.browser();
    assert_eq!(
        browser.login("/auth/login").await,
        "/anmelden?fehler=not_allowed"
    );
    browser
        .get("/api/me")
        .await
        .assert_error(401, "unauthorized");
    assert_eq!(user_count(&app).await, 0);
}

#[tokio::test]
async fn ends_running_sessions_when_a_user_leaves_the_allowlist() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let mut restarted = app
        .restart_with(&[("ALLOWED_USERS", "bert@example.com")])
        .await;
    restarted.cookies = anna.cookies.clone();
    restarted
        .get("/api/me")
        .await
        .assert_error(401, "unauthorized");
    anna.get("/api/me").await.assert_error(401, "unauthorized");
}

#[tokio::test]
async fn rejects_manipulated_id_tokens() {
    type Change = fn(&mut serde_json::Value);
    let cases: [(&str, Change); 7] = [
        ("issuer", |c| {
            c["iss"] = json!("https://login.microsoftonline.com/other/v2.0")
        }),
        ("audience", |c| {
            c["aud"] = json!("cccccccc-0000-0000-0000-000000000003")
        }),
        ("tenant", |c| {
            c["tid"] = json!("cccccccc-0000-0000-0000-000000000003")
        }),
        ("nonce", |c| c["nonce"] = json!("another-login")),
        ("missing nonce", |c| c["nonce"] = json!(null)),
        ("expiry", |c| c["exp"] = json!(1_700_000_000)),
        ("missing object ID", |c| c["oid"] = json!(null)),
    ];
    for (name, change) in cases {
        let app = TestApp::start().await;
        app.entra.tamper(change);
        let mut browser = app.browser();
        assert_eq!(
            browser.login("/auth/login").await,
            "/anmelden?fehler=failed",
            "{name}"
        );
        assert_eq!(user_count(&app).await, 0, "{name}");
    }
}

#[tokio::test]
async fn rejects_id_tokens_with_a_foreign_signature() {
    let app = TestApp::start().await;
    app.entra.use_foreign_key();
    assert_eq!(
        app.browser().login("/auth/login").await,
        "/anmelden?fehler=failed"
    );
}

#[tokio::test]
async fn binds_the_callback_to_the_browser_that_started_the_login() {
    let app = TestApp::start().await;
    let callback = app.browser().login_until_callback("/auth/login").await;
    let answer = app.browser().get(&callback).await;
    assert_eq!(answer.location(), "/anmelden?fehler=expired");

    let mut browser = app.browser();
    let callback = browser.login_until_callback("/auth/login").await;
    let forged = callback.replace("state=", "state=x");
    assert_eq!(
        browser.get(&forged).await.location(),
        "/anmelden?fehler=expired"
    );
    // The failed attempt used up the login.
    assert_eq!(
        browser.get(&callback).await.location(),
        "/anmelden?fehler=expired"
    );
}

#[tokio::test]
async fn accepts_a_callback_only_once() {
    let app = TestApp::start().await;
    let mut browser = app.browser();
    let callback = browser.login_until_callback("/auth/login").await;
    assert_eq!(browser.get(&callback).await.location(), "/");
    assert_eq!(
        browser.get(&callback).await.location(),
        "/anmelden?fehler=expired"
    );
}

#[tokio::test]
async fn reports_a_cancelled_login() {
    let app = TestApp::start().await;
    let mut browser = app.browser();
    let callback = browser.login_until_callback("/auth/login").await;
    let state = callback
        .split("state=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap();
    let answer = browser
        .get(&format!("/auth/callback?error=access_denied&state={state}"))
        .await;
    assert_eq!(answer.location(), "/anmelden?fehler=cancelled");
}

#[tokio::test]
async fn returns_to_the_requested_page_but_never_to_another_site() {
    let app = TestApp::start().await;
    for (requested, landing) in [
        ("/sammlung/5", "/sammlung/5"),
        ("//evil.example", "/"),
        ("https://evil.example", "/"),
    ] {
        let landed = app
            .browser()
            .login(&format!("/auth/login?return_to={requested}"))
            .await;
        assert_eq!(landed, landing);
    }
}

#[tokio::test]
async fn sets_a_protected_cookie_and_changes_the_session_id_at_login() {
    let app = TestApp::start().await;
    let mut browser = app.browser();
    let callback = browser.login_until_callback("/auth/login").await;
    let before = browser.cookies[COOKIE_NAME].clone();
    let answer = browser.get(&callback).await;
    assert_ne!(browser.cookies[COOKIE_NAME], before);

    let cookie = answer.headers[header::SET_COOKIE].to_str().unwrap();
    for attribute in [
        "HttpOnly",
        "Secure",
        "SameSite=Lax",
        "Path=/",
        "Max-Age=2592000",
    ] {
        assert!(cookie.contains(attribute), "{attribute} missing: {cookie}");
    }
    assert!(!cookie.contains("Domain"), "{cookie}");
}

#[tokio::test]
async fn rejects_forged_cookies() {
    let app = TestApp::start().await;
    let anna = app.login(ANNA).await;
    let mut forged = anna.clone();
    let value = &anna.cookies[COOKIE_NAME];
    // The value is a signature followed by the session ID. Only the signature is damaged here.
    let first = if value.starts_with('A') { "B" } else { "A" };
    forged
        .cookies
        .insert(COOKIE_NAME.to_owned(), format!("{first}{}", &value[1..]));
    forged
        .get("/api/me")
        .await
        .assert_error(401, "unauthorized");
}

#[tokio::test]
async fn ends_the_session_at_logout() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let mut stolen = anna.clone();
    let answer = anna.post("/auth/logout", json!({})).await;
    assert_eq!(answer.status, 204);
    anna.get("/api/me").await.assert_error(401, "unauthorized");
    // Deleted on the server, so a copy of the cookie is useless too.
    stolen
        .get("/api/me")
        .await
        .assert_error(401, "unauthorized");
}

#[tokio::test]
async fn expires_sessions_and_deletes_them() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    sqlx::query("UPDATE tower_sessions SET expiry_date = '2020-01-01T00:00:00Z'")
        .execute(&app.state.db)
        .await
        .unwrap();
    anna.get("/api/me").await.assert_error(401, "unauthorized");
    vinyl_verwaltung::auth::delete_expired_sessions(&app.state.db)
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM tower_sessions")
        .fetch_one(&app.state.db)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn extends_the_session_while_it_is_used() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    assert!(
        !anna
            .get("/api/me")
            .await
            .headers
            .contains_key(header::SET_COOKIE)
    );

    // Pretend that the last refresh was long ago. The timestamp is part of the MessagePack data.
    let store = tower_sessions_sqlx_store::SqliteStore::new(app.state.db.clone());
    let id = anna.cookies[COOKIE_NAME]
        .rsplit('=')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let mut record = store.load(&id).await.unwrap().unwrap();
    record.data.get_mut("user").unwrap()["refreshed_at"] = json!(0);
    record.expiry_date -= tower_sessions::cookie::time::Duration::days(29);
    let soon = record.expiry_date;
    store.save(&record).await.unwrap();

    let answer = anna.get("/api/me").await;
    assert!(
        answer.headers[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .contains("Max-Age=2592000")
    );
    assert!(store.load(&id).await.unwrap().unwrap().expiry_date > soon);
}

#[tokio::test]
async fn requires_a_session_for_everything_below_api() {
    let app = TestApp::start().await;
    for path in ["/api", "/api/me", "/api/unknown", "/api/collection/1"] {
        for method in [Method::GET, Method::POST, Method::PUT, Method::DELETE] {
            let answer = app.browser().request(method.clone(), path, None).await;
            assert_eq!(answer.status, 401, "{method} {path}");
        }
    }
    let mut anna = app.login(ANNA).await;
    for path in ["/api/", "/api/unknown"] {
        anna.get(path).await.assert_error(404, "not_found");
    }
}

#[tokio::test]
async fn requires_the_csrf_token_for_writing_requests() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let token = anna.csrf_token.take().unwrap();
    anna.post("/auth/logout", json!({}))
        .await
        .assert_error(403, "csrf_rejected");

    anna.csrf_token = app.login(BERT).await.csrf_token;
    anna.post("/auth/logout", json!({}))
        .await
        .assert_error(403, "csrf_rejected");

    let request = |origin: &str| {
        Request::post("/auth/logout")
            .header(CSRF_HEADER, &token)
            .header(header::ORIGIN, origin)
            .body(Body::empty())
            .unwrap()
    };
    anna.send(request("https://evil.example"))
        .await
        .assert_error(403, "csrf_rejected");
    assert_eq!(anna.send(request(APP_URL)).await.status, 204);
}

#[tokio::test]
async fn limits_writing_requests_per_user() {
    let app = TestApp::start().await;
    let mut anna = app.login(ANNA).await;
    let mut limited = None;
    for _ in 0..40 {
        let answer = anna.post("/api/unknown", json!({})).await;
        if answer.status == 429 {
            limited = Some(answer);
            break;
        }
    }
    let limited = limited.expect("no limit reached");
    limited.assert_error(429, "too_many_requests");
    assert!(limited.headers.contains_key(header::RETRY_AFTER));
    // Reading still works, and other users are not affected.
    anna.get("/api/me").await.ok();
    app.login(BERT)
        .await
        .post("/api/unknown", json!({}))
        .await
        .assert_error(404, "not_found");
}

#[tokio::test]
async fn does_not_cache_personal_data() {
    let app = TestApp::start().await;
    let answer = app.login(ANNA).await.get("/api/me").await;
    assert_eq!(answer.headers[header::CACHE_CONTROL], "no-store");
}

#[tokio::test]
async fn limits_logins_per_client() {
    let app = TestApp::start().await;
    let mut stranger = app.browser();
    let login = |address: &str| {
        Request::builder()
            .uri("/auth/login")
            .header("x-forwarded-for", address)
            .body(Body::empty())
            .unwrap()
    };
    let mut answers = Vec::new();
    for _ in 0..30 {
        answers.push(stranger.send(login("203.0.113.7")).await.status.as_u16());
    }
    assert_eq!((answers[0], answers[29]), (303, 429));
    // Nobody else is affected.
    assert_eq!(app.browser().send(login("203.0.113.8")).await.status, 303);
}

#[tokio::test]
async fn an_abandoned_login_does_not_shorten_the_session() {
    let app = TestApp::start().await;
    let lifetime = |cookie: &str| -> i64 {
        let (_, rest) = cookie.split_once("Max-Age=").unwrap();
        rest.split(';').next().unwrap().parse().unwrap()
    };
    let new = app.browser().get("/auth/login").await;
    let new = lifetime(new.headers[header::SET_COOKIE].to_str().unwrap());
    assert!(new <= 15 * 60, "{new}");

    let mut anna = app.login(ANNA).await;
    let known = anna.get("/auth/login").await;
    let known = lifetime(known.headers[header::SET_COOKIE].to_str().unwrap());
    assert!(known > 29 * 86400, "{known}");
    anna.get("/api/me").await.ok();
}
