//! Runs the real application against stand-ins for all external services.

pub mod entra;
pub mod service;

use std::{collections::HashMap, time::Duration};

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use entra::{Account, MockEntra};
use http_body_util::BodyExt;
use serde_json::{Value, json};
pub use service::{MockService, Recorded, Reply};
use tempfile::TempDir;
use tower::ServiceExt;
use vinyl_verwaltung::{
    auth::CSRF_HEADER,
    config::{Config, Endpoints},
    http,
    state::{App, AppState},
};

pub const APP_URL: &str = "https://vinyl.example.com";

/// Stand-ins for all sources.
pub struct Services {
    pub discogs: MockService,
    pub musicbrainz: MockService,
    /// Discogs images and the Cover Art Archive.
    pub images: MockService,
    pub lastfm: MockService,
    pub wikipedia: MockService,
    pub openrouter: MockService,
}

pub const JPEG: &[u8] = include_bytes!("../../fixtures/images/rotated.jpg");

impl Services {
    async fn start() -> Self {
        let services = Self {
            discogs: MockService::start().await,
            musicbrainz: MockService::start().await,
            images: MockService::start().await,
            lastfm: MockService::start().await,
            wikipedia: MockService::start().await,
            openrouter: MockService::start().await,
        };
        services.know_nirvana();
        services
    }

    /// Discogs knows two pressings of one album. The other sources know nothing.
    fn know_nirvana(&self) {
        let discogs = |file: &str| file.replace("https://img.discogs.com", &self.images.url);
        let empty = include_str!("../../fixtures/discogs/search_empty.json");
        let by_barcode = discogs(include_str!("../../fixtures/discogs/search_barcode.json"));
        let by_title = discogs(include_str!("../../fixtures/discogs/search_title.json"));
        let jazz_albums = include_str!("../../fixtures/discogs/search_masters.json");
        self.discogs.on("/database/search", move |request| {
            let has = |name: &str, value: &str| request.query.get(name).is_some_and(|v| v == value);
            Reply::ok(if has("barcode", "602547378781") {
                &by_barcode
            } else if has("artist", "Nirvana") {
                &by_title
            } else if has("type", "master") && has("genre", "Jazz") {
                jazz_albums
            } else {
                empty
            })
        });
        self.discogs.reply(
            "/releases/7445961",
            discogs(include_str!("../../fixtures/discogs/release_7445961.json")),
        );
        self.discogs.reply(
            "/releases/249504",
            discogs(include_str!("../../fixtures/discogs/release_249504.json")),
        );
        self.discogs.reply(
            "/masters/42476/versions",
            discogs(include_str!("../../fixtures/discogs/versions_42476.json")),
        );
        self.musicbrainz.reply("/release", r#"{"releases":[]}"#);
        self.images.on(COVER_PATH, |_| Reply::ok(JPEG));
        self.lastfm
            .reply("/", r#"{"error":6,"message":"Album not found"}"#);
        self.wikipedia.reply("/de", r#"{"batchcomplete":true}"#);
        self.wikipedia.reply("/en", r#"{"batchcomplete":true}"#);
    }

    fn replace(&self, endpoints: &mut Endpoints) {
        endpoints.discogs.clone_from(&self.discogs.url);
        endpoints.musicbrainz.clone_from(&self.musicbrainz.url);
        endpoints.cover_art.clone_from(&self.images.url);
        endpoints.lastfm.clone_from(&self.lastfm.url);
        endpoints.wikipedia = format!("{}/{{lang}}", self.wikipedia.url);
        endpoints.openrouter.clone_from(&self.openrouter.url);
        endpoints.image_hosts = vec!["127.0.0.1".to_owned()];
        endpoints.backoff = Duration::from_millis(5);
    }
}

/// Path of the cover in `release_7445961.json`.
pub const COVER_PATH: &str = "/-uapQ89XnDAx5DYVWer-KlVCnGY=/fit-in/600x595/filters:strip_icc():format(jpeg):mode_rgb():quality(90)/discogs-images/R-7445961-1572274823-6989.jpeg.jpg";

pub struct TestApp {
    pub entra: MockEntra,
    pub services: Services,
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
        let services = Services::start().await;
        let temp = tempfile::tempdir().unwrap();
        let mut config = config(vars);
        config.data_dir = temp.path().to_owned();
        config.endpoints.entra = entra.url.clone();
        services.replace(&mut config.endpoints);
        let state = App::start(config).await.unwrap();
        let router = http::router(state.clone()).await.unwrap();
        Self {
            entra,
            services,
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
    pub router: Router,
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

    pub async fn put(&mut self, path: &str, body: Value) -> Answer {
        self.request(Method::PUT, path, Some(body)).await
    }

    pub async fn delete(&mut self, path: &str) -> Answer {
        self.request(Method::DELETE, path, None).await
    }

    /// Sends a form like the one for manual entries.
    pub async fn post_form(&mut self, path: &str, parts: &[(&str, Option<&str>, &[u8])]) -> Answer {
        let mut body = Vec::new();
        for (name, file, content) in parts {
            let file = file.map_or_else(String::new, |f| format!("; filename=\"{f}\""));
            let head =
                format!("--limit\r\ncontent-disposition: form-data; name=\"{name}\"{file}\r\n\r\n");
            body.extend_from_slice(head.as_bytes());
            body.extend_from_slice(content);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(b"--limit--\r\n");
        let request = Request::post(path)
            .header(CSRF_HEADER, self.csrf_token.clone().unwrap_or_default())
            .header(header::CONTENT_TYPE, "multipart/form-data; boundary=limit")
            .body(Body::from(body))
            .unwrap();
        self.send(request).await
    }

    /// Imports the release that `Services` knows and returns its ID.
    pub async fn import_nirvana(&mut self) -> i64 {
        let input = json!({ "source": "discogs", "id": "7445961" });
        self.post("/api/releases/import", input).await.ok()["id"]
            .as_i64()
            .unwrap()
    }

    /// Adds a release to the collection and returns the ID of the item.
    pub async fn add(&mut self, release_id: i64, mut purchase: Value) -> i64 {
        purchase["release_id"] = json!(release_id);
        self.post("/api/collection", purchase).await.ok()["id"]
            .as_i64()
            .unwrap()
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
        let callback = url::Url::parse(callback).unwrap();
        callback[url::Position::BeforePath..].to_owned()
    }
}
