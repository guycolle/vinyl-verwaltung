//! Sign-in with Microsoft Entra ID and protection of the API.

mod guard;
mod oidc;
mod routes;
mod session;

pub use guard::{
    CSRF_HEADER, CurrentUser, RequestLimits, limit_logins, limit_writes, require_user, verify_csrf,
};
pub use oidc::OidcClient;
pub use routes::{callback, login, logout};
pub use session::{COOKIE_NAME, delete_expired_sessions, session_layer};
