//! Server-side sessions, stored in SQLite.

use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};
use sqlx::SqlitePool;
use tower_sessions::{
    ExpiredDeletion, Expiry, SessionManagerLayer,
    cookie::{Key, SameSite, time::Duration},
    service::SignedCookie,
};
use tower_sessions_sqlx_store::SqliteStore;
use uuid::Uuid;

/// The prefix makes browsers reject the cookie unless it is `Secure` and bound to this host.
pub const COOKIE_NAME: &str = "__Host-vinyl_session";

pub const USER_KEY: &str = "user";
pub const LOGIN_KEY: &str = "login";

pub const INACTIVITY_LIMIT: Duration = Duration::days(30);
/// Time the user has to complete the login at Microsoft.
pub const LOGIN_LIMIT: Duration = Duration::minutes(15);

/// Identity of a signed-in user.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionUser {
    pub user_id: i64,
    pub entra_oid: Uuid,
    /// All addresses from the ID token. Checked against the allowlist on every request.
    pub emails: Vec<String>,
    pub csrf_token: String,
    /// Unix seconds of the last write, see `guard::require_user`.
    pub refreshed_at: i64,
}

/// Login in progress, kept until Microsoft redirects back.
#[derive(Debug, Serialize, Deserialize)]
pub struct PendingLogin {
    pub state: String,
    pub nonce: String,
    pub pkce_verifier: String,
    pub return_to: String,
}

pub async fn session_layer(
    db: &SqlitePool,
    secret: &SecretString,
) -> Result<SessionManagerLayer<SqliteStore, SignedCookie>, sqlx::Error> {
    let store = SqliteStore::new(db.clone());
    store.migrate().await?;
    let key = Key::from(&Sha512::digest(secret.expose_secret().as_bytes()));
    Ok(SessionManagerLayer::new(store)
        .with_name(COOKIE_NAME)
        .with_secure(true)
        .with_http_only(true)
        // Lax and not Strict: the redirect back from Microsoft has to carry the cookie.
        .with_same_site(SameSite::Lax)
        .with_expiry(Expiry::OnInactivity(INACTIVITY_LIMIT))
        .with_signed(key))
}

pub async fn delete_expired_sessions(db: &SqlitePool) -> anyhow::Result<()> {
    Ok(SqliteStore::new(db.clone()).delete_expired().await?)
}
