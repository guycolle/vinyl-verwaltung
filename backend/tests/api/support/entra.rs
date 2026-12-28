//! Stand-in for Microsoft Entra ID. It really checks client secret and PKCE and signs ID tokens.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};

use axum::{
    Form, Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rsa::{
    RsaPrivateKey,
    pkcs1v15::SigningKey,
    sha2::{Digest, Sha256},
    signature::{SignatureEncoding, Signer},
    traits::PublicKeyParts,
};
use serde_json::{Value, json};

pub const TENANT_ID: &str = "aaaaaaaa-0000-0000-0000-000000000001";
pub const CLIENT_ID: &str = "bbbbbbbb-0000-0000-0000-000000000002";
pub const CLIENT_SECRET: &str = "entra-client-secret";

static KEY: LazyLock<RsaPrivateKey> = LazyLock::new(new_key);
static FOREIGN_KEY: LazyLock<RsaPrivateKey> = LazyLock::new(new_key);

fn new_key() -> RsaPrivateKey {
    RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 2048).unwrap()
}

#[derive(Debug, Clone)]
pub struct Account {
    pub oid: &'static str,
    pub email: &'static str,
    pub name: &'static str,
}

pub const ANNA: Account = Account {
    oid: "11111111-0000-0000-0000-00000000000a",
    email: "anna@example.com",
    name: "Anna Muster",
};
pub const BERT: Account = Account {
    oid: "11111111-0000-0000-0000-00000000000b",
    email: "bert@example.com",
    name: "Bert Beispiel",
};
/// Has an account in the tenant but is not on the allowlist.
pub const MALLORY: Account = Account {
    oid: "11111111-0000-0000-0000-00000000000f",
    email: "mallory@example.com",
    name: "Mallory",
};

struct Issued {
    nonce: String,
    challenge: String,
    redirect_uri: String,
}

type Tamper = Box<dyn Fn(&mut Value) + Send>;

#[derive(Clone)]
pub struct MockEntra {
    pub url: String,
    inner: Arc<Mutex<Inner>>,
}

struct Inner {
    account: Account,
    codes: HashMap<String, Issued>,
    tamper: Option<Tamper>,
    foreign_key: bool,
}

impl MockEntra {
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let entra = Self {
            url: format!("http://{}", listener.local_addr().unwrap()),
            inner: Arc::new(Mutex::new(Inner {
                account: ANNA,
                codes: HashMap::new(),
                tamper: None,
                foreign_key: false,
            })),
        };
        let router = Router::new()
            .route(
                "/{tenant}/v2.0/.well-known/openid-configuration",
                get(configuration),
            )
            .route("/{tenant}/discovery/v2.0/keys", get(keys))
            .route("/{tenant}/oauth2/v2.0/authorize", get(authorize))
            .route("/{tenant}/oauth2/v2.0/token", post(token))
            .with_state(entra.clone());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        entra
    }

    /// The account that signs in next.
    pub fn use_account(&self, account: Account) {
        self.inner.lock().unwrap().account = account;
    }

    /// Changes the claims of ID tokens before they are signed.
    pub fn tamper(&self, change: impl Fn(&mut Value) + Send + 'static) {
        self.inner.lock().unwrap().tamper = Some(Box::new(change));
    }

    /// Signs with a key that is not published.
    pub fn use_foreign_key(&self) {
        self.inner.lock().unwrap().foreign_key = true;
    }
}

async fn configuration(State(entra): State<MockEntra>, Path(tenant): Path<String>) -> Json<Value> {
    let base = format!("{}/{tenant}", entra.url);
    Json(json!({
        "issuer": format!("{base}/v2.0"),
        "authorization_endpoint": format!("{base}/oauth2/v2.0/authorize"),
        "token_endpoint": format!("{base}/oauth2/v2.0/token"),
        "jwks_uri": format!("{base}/discovery/v2.0/keys"),
        "userinfo_endpoint": "https://graph.microsoft.com/oidc/userinfo",
        "token_endpoint_auth_methods_supported": ["client_secret_post", "private_key_jwt", "client_secret_basic"],
        "response_modes_supported": ["query", "fragment", "form_post"],
        "response_types_supported": ["code", "id_token", "code id_token", "id_token token"],
        "scopes_supported": ["openid", "profile", "email", "offline_access"],
        "subject_types_supported": ["pairwise"],
        "id_token_signing_alg_values_supported": ["RS256"],
        "claims_supported": ["sub", "iss", "aud", "exp", "iat", "nonce", "preferred_username", "name", "tid", "email"],
    }))
}

async fn keys() -> Json<Value> {
    Json(json!({ "keys": [{
        "kty": "RSA",
        "use": "sig",
        "kid": "test-key",
        "x5t": "test-key",
        "n": URL_SAFE_NO_PAD.encode(KEY.n().to_bytes_be()),
        "e": URL_SAFE_NO_PAD.encode(KEY.e().to_bytes_be()),
        "issuer": "https://login.microsoftonline.com/{tenantid}/v2.0",
    }] }))
}

/// Signs in without a dialog.
async fn authorize(
    State(entra): State<MockEntra>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let valid = query.get("client_id").is_some_and(|id| id == CLIENT_ID)
        && query.get("response_type").is_some_and(|v| v == "code")
        && query
            .get("code_challenge_method")
            .is_some_and(|v| v == "S256")
        && query.get("scope").is_some_and(|v| v.contains("openid"));
    if !valid {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let code = format!("code-{}", uuid::Uuid::new_v4());
    let redirect_uri = query["redirect_uri"].clone();
    entra.inner.lock().unwrap().codes.insert(
        code.clone(),
        Issued {
            nonce: query["nonce"].clone(),
            challenge: query["code_challenge"].clone(),
            redirect_uri: redirect_uri.clone(),
        },
    );
    let mut url = url::Url::parse(&redirect_uri).unwrap();
    url.query_pairs_mut()
        .append_pair("code", &code)
        .append_pair("state", &query["state"])
        .append_pair("session_state", "ignored");
    Redirect::to(url.as_str()).into_response()
}

async fn token(
    State(entra): State<MockEntra>,
    Path(tenant): Path<String>,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let mut inner = entra.inner.lock().unwrap();
    // A code works only once.
    let issued = form.get("code").and_then(|code| inner.codes.remove(code));
    let challenge = form
        .get("code_verifier")
        .map(|verifier| URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())));
    let Some(issued) = issued.filter(|issued| {
        form.get("client_id").is_some_and(|v| v == CLIENT_ID)
            && form
                .get("client_secret")
                .is_some_and(|v| v == CLIENT_SECRET)
            && form.get("redirect_uri") == Some(&issued.redirect_uri)
            && challenge.as_ref() == Some(&issued.challenge)
    }) else {
        let error = json!({ "error": "invalid_grant", "error_description": "AADSTS70008" });
        return (StatusCode::BAD_REQUEST, Json(error)).into_response();
    };

    let now = chrono::Utc::now().timestamp();
    let mut claims = json!({
        "aud": CLIENT_ID,
        "iss": format!("{}/{tenant}/v2.0", entra.url),
        "iat": now,
        "nbf": now,
        "exp": now + 3600,
        "email": inner.account.email,
        "name": inner.account.name,
        "nonce": issued.nonce,
        "oid": inner.account.oid,
        "preferred_username": inner.account.email,
        "sub": format!("pairwise-{}", inner.account.oid),
        "tid": tenant,
        "ver": "2.0",
    });
    if let Some(change) = &inner.tamper {
        change(&mut claims);
    }
    let key = if inner.foreign_key {
        &*FOREIGN_KEY
    } else {
        &*KEY
    };
    Json(json!({
        "token_type": "Bearer",
        "scope": "openid profile email",
        "expires_in": 3600,
        "access_token": "opaque",
        "id_token": sign(&claims, key),
    }))
    .into_response()
}

fn sign(claims: &Value, key: &RsaPrivateKey) -> String {
    let encode = |value: &Value| URL_SAFE_NO_PAD.encode(value.to_string());
    let header = json!({ "typ": "JWT", "alg": "RS256", "kid": "test-key" });
    let message = format!("{}.{}", encode(&header), encode(claims));
    let signature = SigningKey::<Sha256>::new(key.clone()).sign(message.as_bytes());
    format!("{message}.{}", URL_SAFE_NO_PAD.encode(signature.to_bytes()))
}
