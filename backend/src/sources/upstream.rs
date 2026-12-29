//! What all services have in common: rate limit, retries, size limit and cache.

use std::{num::NonZeroU32, time::Duration};

use anyhow::Context;
use governor::{DefaultDirectRateLimiter, Quota, RateLimiter};
use reqwest::{
    Client, RequestBuilder, Response, StatusCode,
    header::{HeaderMap, HeaderValue, RETRY_AFTER},
};
use secrecy::{ExposeSecret, SecretString};
use serde::de::DeserializeOwned;
use sqlx::SqlitePool;
use url::form_urlencoded;

use super::{Result, SourceError, cache};
use crate::config::Config;

/// How long answers stay valid.
pub mod lifetime {
    use std::time::Duration;

    pub const SEARCH: Duration = Duration::from_secs(24 * 3600);
    pub const RELEASE: Duration = Duration::from_secs(30 * 24 * 3600);
    /// Copies for sale come and go.
    pub const OFFERS: Duration = Duration::from_secs(3600);
}

const TIMEOUT: Duration = Duration::from_secs(20);
const ATTEMPTS: u32 = 3;
/// A longer wait is not acceptable for somebody in front of the screen.
const MAX_WAIT: Duration = Duration::from_secs(20);
const MAX_JSON_BYTES: usize = 10 * 1024 * 1024;

/// Creates HTTP clients with the same basic settings.
#[derive(Debug, Clone)]
pub struct HttpFactory {
    db: SqlitePool,
    user_agent: String,
    contact: Option<String>,
    backoff: Duration,
}

fn user_agent(comment: &str) -> String {
    format!("VinylVerwaltung/{} ({comment})", env!("CARGO_PKG_VERSION"))
}

impl HttpFactory {
    pub fn new(config: &Config, db: SqlitePool) -> anyhow::Result<Self> {
        Ok(Self {
            db,
            user_agent: user_agent("self-hosted"),
            contact: config.api_contact.clone(),
            backoff: config.endpoints.backoff,
        })
    }

    /// For the services that ask for a contact. Nobody else gets to see it.
    pub fn with_contact(&self) -> Self {
        let mut factory = self.clone();
        if let Some(contact) = &self.contact {
            factory.user_agent = user_agent(contact);
        }
        factory
    }

    pub fn service(
        &self,
        name: &'static str,
        base_url: &str,
        limit: Limit,
    ) -> anyhow::Result<Upstream> {
        let http = self
            .builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .context("cannot create the HTTP client")?;
        Ok(self.service_with(name, base_url, limit, http))
    }

    pub fn builder(&self) -> reqwest::ClientBuilder {
        Client::builder()
            .user_agent(&self.user_agent)
            .timeout(TIMEOUT)
            .connect_timeout(Duration::from_secs(10))
    }

    pub fn service_with(
        &self,
        name: &'static str,
        base_url: &str,
        limit: Limit,
        http: Client,
    ) -> Upstream {
        Upstream {
            name,
            base_url: base_url.to_owned(),
            http,
            headers: HeaderMap::new(),
            secret_parameter: None,
            limiter: RateLimiter::direct(limit.quota()),
            db: self.db.clone(),
            backoff: self.backoff,
        }
    }
}

/// Token bucket: `burst` requests at once, then `per_minute`.
#[derive(Debug, Clone, Copy)]
pub struct Limit {
    pub per_minute: u32,
    pub burst: u32,
}

impl Limit {
    fn quota(self) -> Quota {
        let at_least_one = |value| NonZeroU32::new(value).unwrap_or(NonZeroU32::MIN);
        Quota::per_minute(at_least_one(self.per_minute)).allow_burst(at_least_one(self.burst))
    }
}

#[derive(Debug)]
pub struct Upstream {
    /// Also the `source` in the cache.
    pub name: &'static str,
    base_url: String,
    http: Client,
    headers: HeaderMap,
    /// Added to the URL, but not to the cache key.
    secret_parameter: Option<(&'static str, SecretString)>,
    limiter: DefaultDirectRateLimiter,
    db: SqlitePool,
    backoff: Duration,
}

impl Upstream {
    pub fn with_authorization(
        mut self,
        scheme: &str,
        token: &SecretString,
    ) -> anyhow::Result<Self> {
        let mut value = HeaderValue::from_str(&format!("{scheme}{}", token.expose_secret()))
            .with_context(|| format!("the token for {} has invalid characters", self.name))?;
        value.set_sensitive(true);
        self.headers.insert(reqwest::header::AUTHORIZATION, value);
        Ok(self)
    }

    pub fn with_secret_parameter(mut self, name: &'static str, value: SecretString) -> Self {
        self.secret_parameter = Some((name, value));
        self
    }

    pub fn unavailable(&self, reason: impl Into<String>) -> SourceError {
        SourceError::Unavailable {
            service: self.name,
            reason: reason.into(),
        }
    }

    pub fn not_found(&self) -> SourceError {
        SourceError::NotFound { service: self.name }
    }

    /// Requests JSON, or takes it from the cache.
    pub async fn get_json<T: DeserializeOwned>(
        &self,
        path: &str,
        parameters: &[(&str, &str)],
        lifetime: Duration,
    ) -> Result<T> {
        self.get_json_if(path, parameters, lifetime, |_| true).await
    }

    /// Like `get_json`, but stores only answers that are `cacheable`.
    pub async fn get_json_if<T: DeserializeOwned>(
        &self,
        path: &str,
        parameters: &[(&str, &str)],
        lifetime: Duration,
        cacheable: impl Fn(&T) -> bool,
    ) -> Result<T> {
        let query = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(parameters)
            .finish();
        let key = format!("{path}?{query}");
        if let Some(cached) = self.load(&key).await {
            return Ok(cached);
        }

        let mut url = format!("{}{path}?{query}", self.base_url);
        if let Some((name, value)) = &self.secret_parameter {
            let secret = form_urlencoded::Serializer::new(String::new())
                .append_pair(name, value.expose_secret())
                .finish();
            url.push('&');
            url.push_str(&secret);
        }
        let response = self.send(|| self.http.get(&url)).await?;
        let status = response.status();
        let body = self.read(response, MAX_JSON_BYTES).await?;
        let parsed = serde_json::from_slice(&body).map_err(|error| {
            if status.is_success() {
                self.unavailable(format!("unexpected answer: {error}"))
            } else {
                self.unavailable(format!("status {status}"))
            }
        })?;
        if cacheable(&parsed) {
            self.store(&key, &body, lifetime).await;
        }
        Ok(parsed)
    }

    /// Problems with the cache are logged, but do not stop the request.
    async fn load<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let payload = cache::load(&self.db, self.name, key)
            .await
            .inspect_err(|error| tracing::error!(%error, "cannot read the cache"))
            .ok()??;
        // The expected format may have changed with an update.
        serde_json::from_str(&payload).ok()
    }

    async fn store(&self, key: &str, body: &[u8], lifetime: Duration) {
        let Ok(payload) = std::str::from_utf8(body) else {
            return;
        };
        if let Err(error) = cache::store(&self.db, self.name, key, payload, lifetime).await {
            tracing::error!(%error, "cannot write the cache");
        }
    }

    /// Sends a request and repeats it if the service is overloaded.
    pub async fn send(&self, request: impl Fn() -> RequestBuilder) -> Result<Response> {
        let mut pause = self.backoff;
        for attempt in 1.. {
            let turn = tokio::time::timeout(MAX_WAIT, self.limiter.until_ready());
            if turn.await.is_err() {
                return Err(SourceError::Busy { service: self.name });
            }

            let result = request().headers(self.headers.clone()).send().await;
            let (problem, wait) = match result {
                Ok(response) => {
                    let status = response.status();
                    tracing::info!(
                        service = self.name,
                        status = status.as_u16(),
                        attempt,
                        "upstream"
                    );
                    match status {
                        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                            return Err(SourceError::Unauthorized { service: self.name });
                        }
                        StatusCode::NOT_FOUND => return Err(self.not_found()),
                        StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE => (
                            SourceError::Busy { service: self.name },
                            retry_after(&response).unwrap_or(pause),
                        ),
                        _ if status.is_server_error() => {
                            (self.unavailable(format!("status {status}")), pause)
                        }
                        _ => return Ok(response),
                    }
                }
                Err(error) => (self.unavailable(describe(error)), pause),
            };
            if attempt >= ATTEMPTS || wait > MAX_WAIT {
                return Err(problem);
            }
            tracing::warn!(%problem, wait_ms = wait.as_millis(), "retrying");
            tokio::time::sleep(wait + jitter(self.backoff)).await;
            pause *= 2;
        }
        Err(self.unavailable("no attempt left"))
    }

    pub async fn read(&self, response: Response, limit: usize) -> Result<Vec<u8>> {
        read(response, limit)
            .await
            .map_err(|reason| self.unavailable(reason))
    }

    pub fn http(&self) -> &Client {
        &self.http
    }
}

/// Stops when the answer is larger than `limit`.
pub async fn read(mut response: Response, limit: usize) -> std::result::Result<Vec<u8>, String> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(describe)? {
        if body.len() + chunk.len() > limit {
            return Err("the answer is too large".to_owned());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Only the form in seconds. The date form is not used by our services.
pub fn retry_after(response: &Response) -> Option<Duration> {
    let value = response.headers().get(RETRY_AFTER)?.to_str().ok()?;
    value.trim().parse().ok().map(Duration::from_secs)
}

/// Spreads repeated requests, up to a quarter of the basic pause.
fn jitter(base: Duration) -> Duration {
    base.mul_f64(rand::random_range(0.0..0.25))
}

/// The message with all causes, but without the URL, because that can contain a key.
pub fn describe(error: reqwest::Error) -> String {
    format!("{:#}", anyhow::Error::new(error.without_url()))
}

#[cfg(test)]
#[path = "upstream_tests.rs"]
mod tests;
