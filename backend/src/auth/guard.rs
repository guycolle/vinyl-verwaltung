//! Middleware that protects the API.
//!
//! It wraps the whole `/api` router, so a new route cannot be left unprotected by accident.

use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    num::NonZeroU32,
    sync::Arc,
};

use axum::{
    extract::{FromRequestParts, Request, State},
    http::{HeaderMap, Method, header, request::Parts},
    middleware::Next,
    response::Response,
};
use governor::{
    DefaultKeyedRateLimiter, Quota, RateLimiter,
    clock::{Clock, DefaultClock},
};
use subtle::ConstantTimeEq;
use tower_sessions::Session;

use super::session::{SessionUser, USER_KEY};
use crate::{error::ApiError, state::AppState};

pub const CSRF_HEADER: &str = "x-csrf-token";

/// Extends the session at most once an hour, instead of writing to the database on every request.
const REFRESH_INTERVAL_SECONDS: i64 = 3600;

/// The signed-in user. Handlers restrict every query to `id`.
#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub id: i64,
    pub csrf_token: Arc<str>,
}

impl<S: Send + Sync> FromRequestParts<S> for CurrentUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Self>()
            .cloned()
            .ok_or(ApiError::Unauthorized)
    }
}

pub async fn require_user(
    State(app): State<AppState>,
    session: Session,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let mut user: SessionUser = session.get(USER_KEY).await?.ok_or(ApiError::Unauthorized)?;

    // Checked on every request: removing someone from ALLOWED_USERS also ends their sessions.
    let emails = user.emails.iter().map(String::as_str);
    if !app.config.allowed_users.permits(user.entra_oid, emails) {
        session.flush().await?;
        return Err(ApiError::Unauthorized);
    }

    let now = chrono::Utc::now().timestamp();
    if now - user.refreshed_at >= REFRESH_INTERVAL_SECONDS {
        user.refreshed_at = now;
        session.insert(USER_KEY, &user).await?;
    }

    request.extensions_mut().insert(CurrentUser {
        id: user.user_id,
        csrf_token: user.csrf_token.into(),
    });
    Ok(next.run(request).await)
}

/// Writing requests need the token from `/api/me`. Other websites cannot read it.
pub async fn verify_csrf(
    State(app): State<AppState>,
    user: CurrentUser,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    if is_write(request.method()) {
        let headers = request.headers();
        let token = headers.get(CSRF_HEADER).map_or(&b""[..], |v| v.as_bytes());
        let valid = bool::from(token.ct_eq(user.csrf_token.as_bytes()));
        if !valid || !is_same_origin(headers, &app) {
            tracing::warn!("request rejected by the CSRF check");
            return Err(ApiError::CsrfRejected);
        }
    }
    Ok(next.run(request).await)
}

fn is_same_origin(headers: &HeaderMap, app: &AppState) -> bool {
    headers.get(header::ORIGIN).is_none_or(|origin| {
        origin.as_bytes() == app.config.app_url.origin().ascii_serialization().as_bytes()
    })
}

fn is_write(method: &Method) -> bool {
    !matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

/// Limits for incoming requests.
#[derive(Debug)]
pub struct RequestLimits {
    writes: DefaultKeyedRateLimiter<i64>,
    logins: DefaultKeyedRateLimiter<IpAddr>,
}

impl Default for RequestLimits {
    fn default() -> Self {
        Self {
            writes: RateLimiter::keyed(quota(60, 30)),
            logins: RateLimiter::keyed(quota(60, 20)),
        }
    }
}

impl RequestLimits {
    /// Frees the memory of clients that have not sent anything for a while.
    pub fn forget_idle_clients(&self) {
        self.writes.retain_recent();
        self.logins.retain_recent();
    }
}

/// The address that the reverse proxy has seen.
///
/// Proxies append to the header, so only the last entry is reliable. Without the header all clients
/// count as one.
fn client_address(headers: &HeaderMap) -> IpAddr {
    let address = headers
        .get_all("x-forwarded-for")
        .iter()
        .next_back()
        .and_then(|value| value.to_str().ok()?.rsplit(',').next()?.trim().parse().ok());
    match address {
        // Everybody has a whole /64 network for themselves.
        Some(IpAddr::V6(ip)) => {
            let [a, b, c, d, ..] = ip.segments();
            IpAddr::V6(Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0))
        }
        Some(ip) => ip,
        None => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
    }
}

const fn quota(per_minute: u32, burst: u32) -> Quota {
    let minimum = NonZeroU32::MIN;
    let per_minute = match NonZeroU32::new(per_minute) {
        Some(value) => value,
        None => minimum,
    };
    let burst = match NonZeroU32::new(burst) {
        Some(value) => value,
        None => minimum,
    };
    Quota::per_minute(per_minute).allow_burst(burst)
}

pub async fn limit_writes(
    State(app): State<AppState>,
    user: CurrentUser,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    if is_write(request.method()) {
        app.limits
            .writes
            .check_key(&user.id)
            .map_err(|not_until| too_many(&not_until))?;
    }
    Ok(next.run(request).await)
}

/// Every login attempt creates a session in the database, so it is limited as well. The limit is per
/// client, otherwise a stranger could keep everybody from signing in.
pub async fn limit_logins(
    State(app): State<AppState>,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    app.limits
        .logins
        .check_key(&client_address(request.headers()))
        .map_err(|not_until| too_many(&not_until))?;
    Ok(next.run(request).await)
}

fn too_many(not_until: &governor::NotUntil<<DefaultClock as Clock>::Instant>) -> ApiError {
    let wait = not_until.wait_time_from(DefaultClock::default().now());
    ApiError::TooManyRequests {
        retry_after_seconds: wait.as_secs() + 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusts_only_the_address_added_by_the_proxy() {
        let address = |values: &[&str]| {
            let mut headers = HeaderMap::new();
            for value in values {
                headers.append("x-forwarded-for", value.parse().unwrap());
            }
            client_address(&headers).to_string()
        };
        assert_eq!(address(&["203.0.113.7"]), "203.0.113.7");
        assert_eq!(address(&["10.0.0.1, 203.0.113.7"]), "203.0.113.7");
        assert_eq!(address(&["10.0.0.1", "203.0.113.7"]), "203.0.113.7");
        assert_eq!(address(&["2001:db8:1:2:3:4:5:6"]), "2001:db8:1:2::");
        assert_eq!(address(&["unknown"]), "0.0.0.0");
        assert_eq!(address(&[]), "0.0.0.0");
    }
}
