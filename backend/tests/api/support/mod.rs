//! Runs the real application against stand-ins for all external services.

pub mod entra;

use std::collections::HashMap;

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use entra::{Account, MockEntra};
use http_body_util::BodyExt;
use serde_json::Value;
use tempfile::TempDir;
use tower::ServiceExt;
use vinyl_verwaltung::{
    auth::CSRF_HEADER,
    config::Config,
    http,
    state::{App, AppState},
};

pub const APP_URL: &str = "https://vinyl.example.com";

pub struct TestApp {
    pub entra: MockEntra,
    pub state: AppState,
    pub router: Router,
    _temp: TempDir,
}

impl TestApp {
    pub async fn start() -> Self {
        Self::start_with(&[]).await
    }

    /// Starts with additional or changed environment variables.
    pub async fn start_with(vars: &[(&str, &str)]) -> Self {
        let entra = MockEntra::start().await;
        let temp = tempfile::tempdir().unwrap();
        let mut config = config(vars);
        config.data_dir = temp.path().to_owned();
        config.endpoints.entra = entra.url.clone();
        let state = App::start(config).await.unwrap();
        let router = http::router(state.clone()).await.unwrap();
        Self {
            entra,
            state,
            router,
            _temp: temp,
        }
    }

    /// A browser for a second instance with the same data and other environment variables.
    pub async fn restart_with(&self, vars: &[(&str, &str)]) -> Browser {
        let mut config = config(vars);
        config.data_dir = self.state.config.data_dir.clone();
        config.endpoints = self.state.config.endpoints.clone();
        let state = App::start(config).await.unwrap();
        Browser {
            router: http::router(state).await.unwrap(),
            ..self.browser()
        }
    }

    /// A browser without a session.
    pub fn browser(&self) -> Browser {
        Browser {
            router: self.router.clone(),
            cookies: HashMap::new(),
            csrf_token: None,
        }
    }

    pub async fn login(&self, account: Account) -> Browser {
        let mut browser = self.browser();
        self.entra.use_account(account);
        let landing = browser.login("/auth/login").await;
        assert_eq!(landing, "/", "login failed");
        let me = browser.get("/api/me").await.ok();
        browser.csrf_token = Some(me["csrf_token"].as_str().unwrap().to_owned());
        browser
    }
}

pub fn config(vars: &[(&str, &str)]) -> Config {
    let mut all = HashMap::from([
        ("APP_URL", APP_URL),
        ("ENTRA_TENANT_ID", entra::TENANT_ID),
        ("ENTRA_CLIENT_ID", entra::CLIENT_ID),
        ("ENTRA_CLIENT_SECRET", entra::CLIENT_SECRET),
        (
            "ALLOWED_USERS",
            "Anna@Example.com, 11111111-0000-0000-0000-00000000000b",
        ),
        ("SESSION_SECRET", "0123456789abcdef0123456789abcdef"),
        ("OPENROUTER_API_KEY", "openrouter-key"),
        ("OPENROUTER_MODEL", "vendor/vision-model"),
        ("DISCOGS_TOKEN", "discogs-token"),
        ("LASTFM_API_KEY", "lastfm-key"),
    ]);
    all.extend(vars.iter().copied());
    Config::from_lookup(|name| all.get(name).map(|value| (*value).to_owned())).unwrap()
}

/// Keeps cookies and the CSRF token like the frontend does.
#[derive(Clone)]
pub struct Browser {
    router: Router,
    pub cookies: HashMap<String, String>,
    pub csrf_token: Option<String>,
}

pub struct Answer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|_| panic!("no JSON: {}", String::from_utf8_lossy(&self.body)))
    }

    /// The JSON body of a successful response.
    #[track_caller]
    pub fn ok(&self) -> Value {
        assert!(
            self.status.is_success(),
            "{}: {}",
            self.status,
            String::from_utf8_lossy(&self.body)
        );
        if self.body.is_empty() {
            Value::Null
        } else {
            self.json()
        }
    }

    /// Checks status and error code.
    #[track_caller]
    pub fn assert_error(&self, status: u16, code: &str) {
        assert_eq!(
            (self.status.as_u16(), self.json()["code"].as_str()),
            (status, Some(code))
        );
    }

    pub fn location(&self) -> &str {
        self.headers[header::LOCATION].to_str().unwrap()
    }
}

impl Browser {
    pub async fn send(&mut self, mut request: Request<Body>) -> Answer {
        if !self.cookies.is_empty() {
            let cookies: Vec<_> = self
                .cookies
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect();
            request
                .headers_mut()
                .insert(header::COOKIE, cookies.join("; ").parse().unwrap());
        }
        let response = self.router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        for cookie in parts.headers.get_all(header::SET_COOKIE) {
            let cookie = cookie.to_str().unwrap();
            let (name, value) = cookie.split(';').next().unwrap().split_once('=').unwrap();
            if value.is_empty() || cookie.contains("Max-Age=0") {
                self.cookies.remove(name);
            } else {
                self.cookies.insert(name.to_owned(), value.to_owned());
            }
        }
        Answer {
            status: parts.status,
            headers: parts.headers,
            body: body.collect().await.unwrap().to_bytes().to_vec(),
        }
    }

    pub async fn request(&mut self, method: Method, path: &str, body: Option<Value>) -> Answer {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(token) = &self.csrf_token {
            request = request.header(CSRF_HEADER, token);
        }
        let body = match body {
            Some(json) => {
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(json.to_string())
            }
            None => Body::empty(),
        };
        self.send(request.body(body).unwrap()).await
    }

    pub async fn get(&mut self, path: &str) -> Answer {
        self.request(Method::GET, path, None).await
    }

    pub async fn post(&mut self, path: &str, body: Value) -> Answer {
        self.request(Method::POST, path, Some(body)).await
    }

    #[allow(dead_code)]
    pub async fn put(&mut self, path: &str, body: Value) -> Answer {
        self.request(Method::PUT, path, Some(body)).await
    }

    #[allow(dead_code)]
    pub async fn delete(&mut self, path: &str) -> Answer {
        self.request(Method::DELETE, path, None).await
    }

    /// Follows the redirects through Entra. Returns the page where the user ends up.
    pub async fn login(&mut self, path: &str) -> String {
        let callback = self.login_until_callback(path).await;
        self.get(&callback).await.location().to_owned()
    }

    /// Stops before the callback is requested. Returns its path and query.
    pub async fn login_until_callback(&mut self, path: &str) -> String {
        let authorize = self.get(path).await.location().to_owned();
        let response = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .build()
            .unwrap()
            .get(authorize)
            .send()
            .await
            .unwrap();
        let callback = response.headers()[header::LOCATION].to_str().unwrap();
        callback.strip_prefix(APP_URL).unwrap().to_owned()
    }
}
