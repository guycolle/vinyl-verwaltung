//! Error type of the HTTP API.
//!
//! Clients get a stable machine readable code. The frontend translates it into German text.

use axum::{
    Json,
    extract::{
        multipart::{MultipartError, MultipartRejection},
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;

use crate::{images::ImageError, sources::SourceError};

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("not signed in")]
    Unauthorized,
    #[error("rejected by the CSRF check")]
    CsrfRejected,
    /// Also used for records of other users, so their existence is not revealed.
    #[error("not found")]
    NotFound,
    #[error("method not allowed")]
    MethodNotAllowed,
    #[error("invalid value for {field}")]
    Invalid { field: &'static str },
    #[error("the upload is too large")]
    TooLarge,
    #[error("not a supported image")]
    UnsupportedImage,
    #[error("an external service is busy")]
    SourceBusy,
    #[error("an external service is not available")]
    SourceUnavailable,
    #[error("the user has no AI calls left today")]
    AiLimitReached,
    #[error("the language model is not available")]
    AiUnavailable,
    #[error("the language model gave no usable answer")]
    AiUnusable,
    #[error("too many requests")]
    TooManyRequests { retry_after_seconds: u64 },
    #[error("internal error: {0:#}")]
    Internal(#[from] anyhow::Error),
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        Self::Internal(anyhow::Error::new(error).context("database error"))
    }
}

impl From<tower_sessions::session::Error> for ApiError {
    fn from(error: tower_sessions::session::Error) -> Self {
        Self::Internal(anyhow::Error::new(error).context("session error"))
    }
}

impl From<SourceError> for ApiError {
    fn from(error: SourceError) -> Self {
        match error {
            SourceError::NotFound { .. } => Self::NotFound,
            SourceError::Busy { .. } => {
                tracing::warn!(%error, "upstream");
                Self::SourceBusy
            }
            SourceError::Unauthorized { .. } => {
                tracing::error!(%error, "check the credentials in the configuration");
                Self::SourceUnavailable
            }
            SourceError::Rejected { .. } => {
                tracing::error!(%error, "upstream");
                Self::SourceUnavailable
            }
            SourceError::Unavailable { .. } => {
                tracing::warn!(%error, "upstream");
                Self::SourceUnavailable
            }
        }
    }
}

impl From<ImageError> for ApiError {
    fn from(_: ImageError) -> Self {
        Self::UnsupportedImage
    }
}

impl From<JsonRejection> for ApiError {
    fn from(rejection: JsonRejection) -> Self {
        if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            Self::TooLarge
        } else {
            Self::Invalid { field: "body" }
        }
    }
}

impl From<QueryRejection> for ApiError {
    fn from(_: QueryRejection) -> Self {
        Self::Invalid { field: "query" }
    }
}

impl From<PathRejection> for ApiError {
    fn from(_: PathRejection) -> Self {
        Self::NotFound
    }
}

impl From<MultipartRejection> for ApiError {
    fn from(_: MultipartRejection) -> Self {
        Self::Invalid { field: "body" }
    }
}

impl From<MultipartError> for ApiError {
    fn from(error: MultipartError) -> Self {
        if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
            Self::TooLarge
        } else {
            Self::Invalid { field: "body" }
        }
    }
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    code: &'static str,
    /// The rejected input field.
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<&'static str>,
}

impl ApiError {
    fn parts(&self) -> (StatusCode, &'static str) {
        match self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized"),
            Self::CsrfRejected => (StatusCode::FORBIDDEN, "csrf_rejected"),
            Self::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            Self::MethodNotAllowed => (StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed"),
            Self::Invalid { .. } => (StatusCode::UNPROCESSABLE_ENTITY, "invalid"),
            Self::TooLarge => (StatusCode::PAYLOAD_TOO_LARGE, "too_large"),
            Self::UnsupportedImage => (StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_image"),
            Self::SourceBusy => (StatusCode::SERVICE_UNAVAILABLE, "source_busy"),
            Self::SourceUnavailable => (StatusCode::BAD_GATEWAY, "source_unavailable"),
            Self::AiLimitReached => (StatusCode::TOO_MANY_REQUESTS, "ai_limit_reached"),
            Self::AiUnavailable => (StatusCode::BAD_GATEWAY, "ai_unavailable"),
            Self::AiUnusable => (StatusCode::BAD_GATEWAY, "ai_unusable"),
            Self::TooManyRequests { .. } => (StatusCode::TOO_MANY_REQUESTS, "too_many_requests"),
            Self::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        if let Self::Internal(error) = &self {
            tracing::error!(error = format!("{error:#}"), "request failed");
        }
        let (status, code) = self.parts();
        let field = match self {
            Self::Invalid { field } => Some(field),
            _ => None,
        };
        let mut response = (status, Json(ErrorBody { code, field })).into_response();
        if let Self::TooManyRequests {
            retry_after_seconds,
        } = self
        {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(retry_after_seconds));
        }
        response
    }
}
