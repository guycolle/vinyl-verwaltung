//! `/auth/login`, `/auth/callback` and `/auth/logout`.

use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;
use subtle::ConstantTimeEq;
use tower_sessions::{Expiry, Session};

use super::{
    oidc::Identity,
    session::{INACTIVITY_LIMIT, LOGIN_KEY, LOGIN_LIMIT, PendingLogin, SessionUser, USER_KEY},
};
use crate::{error::ApiError, state::AppState, users};

#[derive(Debug, Deserialize)]
pub struct LoginQuery {
    return_to: Option<String>,
}

/// Answer from Microsoft: either `code` or `error`.
#[derive(Debug, Deserialize)]
pub struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

/// Reasons shown on the login page. The frontend translates them.
#[derive(Debug, Clone, Copy)]
enum LoginProblem {
    Cancelled,
    Expired,
    Failed,
    NotAllowed,
}

impl LoginProblem {
    fn redirect(self) -> Response {
        let code = match self {
            Self::Cancelled => "cancelled",
            Self::Expired => "expired",
            Self::Failed => "failed",
            Self::NotAllowed => "not_allowed",
        };
        Redirect::to(&format!("/anmelden?fehler={code}")).into_response()
    }
}

pub async fn login(
    State(app): State<AppState>,
    session: Session,
    Query(query): Query<LoginQuery>,
) -> Result<Response, ApiError> {
    let return_to = query
        .return_to
        .filter(|path| is_local_path(path))
        .unwrap_or_else(|| "/".to_owned());
    match app.oidc.start(return_to).await {
        Ok((url, pending)) => {
            session.insert(LOGIN_KEY, pending).await?;
            // Somebody who is still signed in keeps the session if they give up.
            if session.get::<SessionUser>(USER_KEY).await?.is_none() {
                session.set_expiry(Some(Expiry::OnInactivity(LOGIN_LIMIT)));
            }
            Ok(Redirect::to(url.as_str()).into_response())
        }
        Err(error) => {
            tracing::error!(error = format!("{error:#}"), "cannot start the login");
            Ok(LoginProblem::Failed.redirect())
        }
    }
}

pub async fn callback(
    State(app): State<AppState>,
    session: Session,
    Query(query): Query<CallbackQuery>,
) -> Result<Response, ApiError> {
    // Removed right away, so a code can never be replayed.
    let pending: Option<PendingLogin> = session.remove(LOGIN_KEY).await?;
    let (Some(pending), Some(state)) = (pending, query.state) else {
        return Ok(LoginProblem::Expired.redirect());
    };
    if !bool::from(pending.state.as_bytes().ct_eq(state.as_bytes())) {
        tracing::warn!("login rejected: the state does not match");
        return Ok(LoginProblem::Expired.redirect());
    }
    if let Some(error) = query.error {
        tracing::warn!(error, "Microsoft reported a login error");
        return Ok(match error.as_str() {
            "access_denied" => LoginProblem::Cancelled,
            _ => LoginProblem::Failed,
        }
        .redirect());
    }
    let Some(code) = query.code else {
        return Ok(LoginProblem::Failed.redirect());
    };

    let return_to = pending.return_to.clone();
    let identity = match app.oidc.finish(code, pending).await {
        Ok(identity) => identity,
        Err(error) => {
            tracing::error!(error = format!("{error:#}"), "login failed");
            return Ok(LoginProblem::Failed.redirect());
        }
    };
    let emails = identity.emails.iter().map(String::as_str);
    if !app.config.allowed_users.permits(identity.object_id, emails) {
        // The object ID is what the operator needs to extend ALLOWED_USERS.
        tracing::warn!(object_id = %identity.object_id, "login rejected: not in ALLOWED_USERS");
        session.flush().await?;
        return Ok(LoginProblem::NotAllowed.redirect());
    }

    sign_in(&app, &session, identity).await?;
    Ok(Redirect::to(&return_to).into_response())
}

async fn sign_in(app: &AppState, session: &Session, identity: Identity) -> Result<(), ApiError> {
    let email = identity.emails.first().map_or("", String::as_str);
    let user_id = users::upsert(&app.db, identity.object_id, email, &identity.display_name).await?;
    // A new session ID, so an ID planted before the login is worthless.
    session.clear().await;
    session.cycle_id().await?;
    // Replaces the short limit of the login.
    session.set_expiry(Some(Expiry::OnInactivity(INACTIVITY_LIMIT)));
    session
        .insert(
            USER_KEY,
            SessionUser {
                user_id,
                entra_oid: identity.object_id,
                emails: identity.emails,
                csrf_token: URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>()),
                refreshed_at: chrono::Utc::now().timestamp(),
            },
        )
        .await?;
    tracing::info!(user_id, "signed in");
    Ok(())
}

pub async fn logout(session: Session) -> Result<StatusCode, ApiError> {
    session.flush().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Prevents open redirects: only paths on our own origin.
fn is_local_path(path: &str) -> bool {
    path.starts_with('/')
        && !path.starts_with("//")
        && !path.contains('\\')
        && !path.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::is_local_path;

    #[test]
    fn accepts_only_paths_on_our_own_origin() {
        for path in ["/", "/sammlung/5", "/?suche=a%20b"] {
            assert!(is_local_path(path), "{path}");
        }
        for path in [
            "",
            "sammlung",
            "//evil.example",
            "/\\evil.example",
            "https://evil.example",
            "/\n/evil.example",
        ] {
            assert!(!is_local_path(path), "{path}");
        }
    }
}
