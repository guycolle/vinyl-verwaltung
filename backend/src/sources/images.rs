//! Downloads covers from Discogs and the Cover Art Archive.

use async_trait::async_trait;
use reqwest::redirect::Policy;
use url::Url;

use super::{
    ImageSource, Result,
    upstream::{HttpFactory, Limit, Upstream},
};
use crate::config::Config;

const LIMIT: Limit = Limit {
    per_minute: 120,
    burst: 10,
};
const MAX_BYTES: usize = 20 * 1024 * 1024;
/// The Cover Art Archive redirects twice.
const MAX_REDIRECTS: usize = 5;

#[derive(Debug)]
pub struct Images {
    http: Upstream,
    hosts: Vec<String>,
}

impl Images {
    pub fn new(factory: &HttpFactory, config: &Config) -> anyhow::Result<Self> {
        let hosts = config.endpoints.image_hosts.clone();
        let allowed = hosts.clone();
        let client = factory
            .builder()
            .redirect(Policy::custom(move |attempt| {
                if attempt.previous().len() > MAX_REDIRECTS {
                    attempt.error("too many redirects")
                } else if is_allowed(&allowed, attempt.url()) {
                    attempt.follow()
                } else {
                    attempt.error("redirect to an unknown host")
                }
            }))
            .build()?;
        Ok(Self {
            http: factory.service_with("images", "", LIMIT, client),
            hosts,
        })
    }
}

/// The addresses come from the answers of other services. This keeps the server from being sent
/// to other places, such as devices in the local network.
fn is_allowed(hosts: &[String], url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let is_local_test = host == "127.0.0.1";
    (url.scheme() == "https" || is_local_test)
        && hosts.iter().any(|allowed| {
            allowed == host || (allowed.starts_with('.') && host.ends_with(allowed.as_str()))
        })
}

#[async_trait]
impl ImageSource for Images {
    async fn download(&self, url: &str) -> Result<Vec<u8>> {
        let url = Url::parse(url)
            .ok()
            .filter(|url| is_allowed(&self.hosts, url))
            .ok_or_else(|| self.http.unavailable("the image is on an unknown host"))?;
        let response = self.http.send(|| self.http.http().get(url.clone())).await?;
        if !response.status().is_success() {
            return Err(self
                .http
                .unavailable(format!("status {}", response.status())));
        }
        self.http.read(response, MAX_BYTES).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::Endpoints,
        sources::{
            SourceError,
            testing::{MockService, Reply},
        },
    };

    #[test]
    fn allows_only_the_known_hosts() {
        let hosts = Endpoints::default().image_hosts;
        let allowed = |url: &str| is_allowed(&hosts, &Url::parse(url).unwrap());
        for url in [
            "https://i.discogs.com/x/R-1.jpeg",
            "https://coverartarchive.org/release/1/front-1200",
            "https://archive.org/download/x.jpg",
            "https://ia800100.us.archive.org/x.jpg",
        ] {
            assert!(allowed(url), "{url}");
        }
        for url in [
            "http://i.discogs.com/x.jpeg",
            "https://evil.example/x.jpeg",
            "https://notdiscogs.com/x.jpeg",
            "https://archive.org.evil.example/x.jpg",
            "https://192.168.1.1/x.jpg",
            "https://127.0.0.1/x.jpg",
            "file:///etc/passwd",
        ] {
            assert!(!allowed(url), "{url}");
        }
    }

    #[tokio::test]
    async fn follows_redirects_to_known_hosts_only() {
        let mock = MockService::start().await;
        let (http, config) = mock.setup().await;
        let images = Images::new(&http, &config).unwrap();
        let redirect = |to: String| Reply::status(307, "").header("location", to);
        mock.reply_in_turn("/front", vec![redirect(format!("{}/image", mock.url))]);
        mock.reply("/image", b"jpeg");
        assert_eq!(
            images
                .download(&format!("{}/front", mock.url))
                .await
                .unwrap(),
            b"jpeg"
        );

        mock.reply_in_turn(
            "/front",
            vec![redirect(
                mock.url.replace("127.0.0.1", "localhost") + "/image",
            )],
        );
        let error = images
            .download(&format!("{}/front", mock.url))
            .await
            .unwrap_err();
        assert!(matches!(error, SourceError::Unavailable { .. }), "{error}");
        assert_eq!(mock.requests_for("/image").len(), 1);
    }
}
