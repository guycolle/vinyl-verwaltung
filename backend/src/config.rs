//! Configuration from environment variables.
//!
//! Every problem is collected before reporting, so the operator can fix all of them in one go.

use std::{fmt, net::IpAddr, path::PathBuf, time::Duration};

use chrono_tz::Tz;
use secrecy::SecretString;
use url::{Host, Url};
use uuid::Uuid;

const DEFAULT_AI_DAILY_LIMIT: u32 = 50;
const DEFAULT_DATA_DIR: &str = "/data";
const DEFAULT_TIME_ZONE: Tz = chrono_tz::Europe::Zurich;
const MIN_SESSION_SECRET_LENGTH: usize = 32;

#[derive(Debug, Clone)]
pub struct Config {
    /// Public origin of the app, without a path.
    pub app_url: Url,
    pub entra: EntraConfig,
    pub allowed_users: AllowedUsers,
    pub session_secret: SecretString,
    pub openrouter_api_key: SecretString,
    pub openrouter_model: String,
    pub discogs_token: SecretString,
    /// Optional, because Wikipedia covers descriptions without a key.
    pub lastfm_api_key: Option<SecretString>,
    pub ai_daily_limit: u32,
    pub data_dir: PathBuf,
    pub time_zone: Tz,
    /// E-mail address or URL for the operators of MusicBrainz and Wikipedia.
    pub api_contact: Option<String>,
    pub endpoints: Endpoints,
}

/// Addresses of the external services. Not configurable, only tests replace them.
#[derive(Debug, Clone)]
pub struct Endpoints {
    pub entra: String,
    pub discogs: String,
    pub musicbrainz: String,
    pub cover_art: String,
    pub lastfm: String,
    /// `{lang}` stands for the language of the edition.
    pub wikipedia: String,
    pub openrouter: String,
    /// Covers are downloaded from these hosts only. A leading dot includes all subdomains.
    pub image_hosts: Vec<String>,
    /// Pause before the first retry. Doubles with every further one.
    pub backoff: Duration,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            entra: "https://login.microsoftonline.com".to_owned(),
            discogs: "https://api.discogs.com".to_owned(),
            musicbrainz: "https://musicbrainz.org/ws/2".to_owned(),
            cover_art: "https://coverartarchive.org".to_owned(),
            lastfm: "https://ws.audioscrobbler.com/2.0".to_owned(),
            wikipedia: "https://{lang}.wikipedia.org/w/api.php".to_owned(),
            openrouter: "https://openrouter.ai/api/v1".to_owned(),
            image_hosts: [
                ".discogs.com",
                "coverartarchive.org",
                "archive.org",
                ".archive.org",
            ]
            .map(str::to_owned)
            .to_vec(),
            backoff: Duration::from_secs(1),
        }
    }
}

#[derive(Debug, Clone)]
pub struct EntraConfig {
    pub tenant_id: Uuid,
    pub client_id: Uuid,
    pub client_secret: SecretString,
}

/// Users who may sign in, matched by Entra object ID or by e-mail address.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AllowedUsers {
    object_ids: Vec<Uuid>,
    /// Lower case.
    emails: Vec<String>,
}

impl AllowedUsers {
    fn parse(raw: &str) -> Result<Self, String> {
        let mut allowed = Self::default();
        for entry in raw.split(',').map(str::trim).filter(|e| !e.is_empty()) {
            if let Ok(object_id) = Uuid::parse_str(entry) {
                allowed.object_ids.push(object_id);
            } else if is_plausible_email(entry) {
                allowed.emails.push(entry.to_lowercase());
            } else {
                return Err(format!(
                    "contains '{entry}', which is neither an e-mail address nor an object ID"
                ));
            }
        }
        if allowed.object_ids.is_empty() && allowed.emails.is_empty() {
            return Err("must contain at least one e-mail address or object ID".to_owned());
        }
        Ok(allowed)
    }

    /// Whether the object ID or one of the e-mail addresses is on the list.
    pub fn permits<'a>(&self, object_id: Uuid, emails: impl IntoIterator<Item = &'a str>) -> bool {
        self.object_ids.contains(&object_id)
            || emails
                .into_iter()
                .any(|email| self.emails.contains(&email.trim().to_lowercase()))
    }
}

fn is_plausible_email(value: &str) -> bool {
    !value.contains(char::is_whitespace)
        && value
            .split_once('@')
            .is_some_and(|(local, domain)| !local.is_empty() && domain.contains('.'))
}

/// All configuration problems found at start-up.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub struct ConfigError {
    pub problems: Vec<String>,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid configuration: {}", self.problems.join(" | "))
    }
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Reads the configuration through `lookup`, so tests do not touch the process environment.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let mut reader = Reader {
            lookup,
            problems: Vec::new(),
        };

        let app_url = reader.required("APP_URL", parse_app_url);
        let tenant_id = reader.required("ENTRA_TENANT_ID", parse_guid);
        let client_id = reader.required("ENTRA_CLIENT_ID", parse_guid);
        let client_secret = reader.required("ENTRA_CLIENT_SECRET", parse_secret);
        let allowed_users = reader.required("ALLOWED_USERS", AllowedUsers::parse);
        let session_secret = reader.required("SESSION_SECRET", parse_session_secret);
        let openrouter_api_key = reader.required("OPENROUTER_API_KEY", parse_secret);
        let openrouter_model = reader.required("OPENROUTER_MODEL", |v| Ok(v.to_owned()));
        let discogs_token = reader.required("DISCOGS_TOKEN", parse_secret);
        let lastfm_api_key = reader.optional("LASTFM_API_KEY", parse_secret);
        let ai_daily_limit = reader.optional("AI_DAILY_LIMIT", |value| {
            value
                .parse()
                .map_err(|_| format!("must be a whole number of 0 or more, but is '{value}'"))
        });
        let data_dir = reader.optional("DATA_DIR", |value| Ok(PathBuf::from(value)));
        let api_contact = reader.optional("API_CONTACT", parse_contact);
        let time_zone = reader.optional("TZ", |value| {
            value
                .parse()
                .map_err(|_| format!("must be an IANA time zone, but is '{value}'"))
        });

        // Every `None` of a required value has already recorded a problem.
        match (
            app_url,
            tenant_id,
            client_id,
            client_secret,
            allowed_users,
            session_secret,
            openrouter_api_key,
            openrouter_model,
            discogs_token,
        ) {
            (
                Some(app_url),
                Some(tenant_id),
                Some(client_id),
                Some(client_secret),
                Some(allowed_users),
                Some(session_secret),
                Some(openrouter_api_key),
                Some(openrouter_model),
                Some(discogs_token),
            ) if reader.problems.is_empty() => Ok(Self {
                app_url,
                entra: EntraConfig {
                    tenant_id,
                    client_id,
                    client_secret,
                },
                allowed_users,
                session_secret,
                openrouter_api_key,
                openrouter_model,
                discogs_token,
                lastfm_api_key,
                ai_daily_limit: ai_daily_limit.unwrap_or(DEFAULT_AI_DAILY_LIMIT),
                data_dir: data_dir.unwrap_or_else(|| PathBuf::from(DEFAULT_DATA_DIR)),
                time_zone: time_zone.unwrap_or(DEFAULT_TIME_ZONE),
                api_contact,
                endpoints: Endpoints::default(),
            }),
            _ => Err(ConfigError {
                problems: reader.problems,
            }),
        }
    }
}

struct Reader<L> {
    lookup: L,
    problems: Vec<String>,
}

impl<L: Fn(&str) -> Option<String>> Reader<L> {
    /// Container templates pass unset fields as empty strings, so empty counts as not set.
    fn raw(&self, name: &str) -> Option<String> {
        (self.lookup)(name)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    }

    fn required<T>(&mut self, name: &str, parse: impl Fn(&str) -> Result<T, String>) -> Option<T> {
        if self.raw(name).is_none() {
            self.problems
                .push(format!("{name} is required but not set"));
            return None;
        }
        self.optional(name, parse)
    }

    fn optional<T>(&mut self, name: &str, parse: impl Fn(&str) -> Result<T, String>) -> Option<T> {
        match parse(&self.raw(name)?) {
            Ok(value) => Some(value),
            Err(problem) => {
                self.problems.push(format!("{name} {problem}"));
                None
            }
        }
    }
}

fn parse_secret(value: &str) -> Result<SecretString, String> {
    Ok(SecretString::from(value))
}

fn parse_session_secret(value: &str) -> Result<SecretString, String> {
    if value.len() < MIN_SESSION_SECRET_LENGTH {
        return Err(format!(
            "must be at least {MIN_SESSION_SECRET_LENGTH} characters long, generate one with `openssl rand -base64 48`"
        ));
    }
    parse_secret(value)
}

/// Becomes part of an HTTP header.
fn parse_contact(value: &str) -> Result<String, String> {
    if value
        .chars()
        .all(|c| c.is_ascii_graphic() && !"()".contains(c))
    {
        Ok(value.to_owned())
    } else {
        Err("must be an e-mail address or URL without spaces and special characters".to_owned())
    }
}

fn parse_guid(value: &str) -> Result<Uuid, String> {
    Uuid::parse_str(value).map_err(|_| "must be a GUID as shown in the Entra admin center".into())
}

fn parse_app_url(value: &str) -> Result<Url, String> {
    let url = Url::parse(value).map_err(|_| {
        format!("must be a URL such as https://vinyl.example.com, but is '{value}'")
    })?;
    if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
        return Err("must not contain a path, query or fragment".to_owned());
    }
    match url.scheme() {
        "https" => Ok(url),
        "http" if is_loopback(&url) => Ok(url),
        _ => Err("must start with https:// (http:// is only allowed for localhost)".to_owned()),
    }
}

fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(domain)) => domain == "localhost",
        Some(Host::Ipv4(ip)) => IpAddr::from(ip).is_loopback(),
        Some(Host::Ipv6(ip)) => IpAddr::from(ip).is_loopback(),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use secrecy::ExposeSecret;

    use super::*;

    const OBJECT_ID: &str = "11111111-2222-3333-4444-555555555555";

    fn valid() -> HashMap<&'static str, &'static str> {
        HashMap::from([
            ("APP_URL", "https://vinyl.example.com"),
            ("ENTRA_TENANT_ID", "aaaaaaaa-0000-0000-0000-000000000001"),
            ("ENTRA_CLIENT_ID", "bbbbbbbb-0000-0000-0000-000000000002"),
            ("ENTRA_CLIENT_SECRET", "entra-client-secret"),
            (
                "ALLOWED_USERS",
                "Anna@Example.com, 11111111-2222-3333-4444-555555555555",
            ),
            ("SESSION_SECRET", "0123456789abcdef0123456789abcdef"),
            ("OPENROUTER_API_KEY", "openrouter-key"),
            ("OPENROUTER_MODEL", "vendor/model"),
            ("DISCOGS_TOKEN", "discogs-token"),
        ])
    }

    fn load(vars: &HashMap<&'static str, &'static str>) -> Result<Config, ConfigError> {
        Config::from_lookup(|name| vars.get(name).map(|v| (*v).to_owned()))
    }

    fn problems_with(name: &'static str, value: &'static str) -> Vec<String> {
        let mut vars = valid();
        vars.insert(name, value);
        load(&vars).unwrap_err().problems
    }

    #[test]
    fn rejects_a_contact_that_would_break_the_header() {
        assert_eq!(
            problems_with("API_CONTACT", "a@example.com\r\nX: y").len(),
            1
        );
        assert_eq!(problems_with("API_CONTACT", "Anna Muster").len(), 1);
    }

    #[test]
    fn applies_defaults() {
        let config = load(&valid()).unwrap();
        assert_eq!(config.ai_daily_limit, 50);
        assert_eq!(config.data_dir, PathBuf::from("/data"));
        assert_eq!(config.time_zone, chrono_tz::Europe::Zurich);
        assert!(config.lastfm_api_key.is_none());
    }

    #[test]
    fn reports_every_missing_variable_at_once() {
        let problems = load(&HashMap::new()).unwrap_err().problems;
        for name in valid().keys() {
            assert!(
                problems.contains(&format!("{name} is required but not set")),
                "{name} missing in {problems:?}"
            );
        }
        assert_eq!(problems.len(), valid().len());
    }

    #[test]
    fn treats_blank_values_as_not_set() {
        assert_eq!(
            problems_with("DISCOGS_TOKEN", "  "),
            ["DISCOGS_TOKEN is required but not set"]
        );
        let mut vars = valid();
        vars.insert("AI_DAILY_LIMIT", "");
        vars.insert("LASTFM_API_KEY", "");
        let config = load(&vars).unwrap();
        assert_eq!(config.ai_daily_limit, 50);
        assert!(config.lastfm_api_key.is_none());
    }

    #[test]
    fn rejects_invalid_values() {
        for (name, value) in [
            ("APP_URL", "vinyl.example.com"),
            ("APP_URL", "http://vinyl.example.com"),
            ("APP_URL", "https://example.com/vinyl"),
            ("ENTRA_TENANT_ID", "common"),
            ("ENTRA_CLIENT_ID", "not-a-guid"),
            ("ALLOWED_USERS", "anna"),
            ("ALLOWED_USERS", ","),
            ("SESSION_SECRET", "too-short"),
            ("AI_DAILY_LIMIT", "-1"),
            ("TZ", "Zurich"),
        ] {
            let problems = problems_with(name, value);
            assert_eq!(problems.len(), 1, "{name}={value}: {problems:?}");
            assert!(problems[0].starts_with(name), "{problems:?}");
        }
    }

    #[test]
    fn allows_http_only_for_loopback() {
        for url in [
            "http://localhost:8080",
            "http://127.0.0.1:8080",
            "http://[::1]:8080",
        ] {
            let mut vars = valid();
            vars.insert("APP_URL", url);
            assert!(load(&vars).is_ok(), "{url}");
        }
    }

    #[test]
    fn matches_allowed_users_by_object_id_or_email() {
        let allowed = load(&valid()).unwrap().allowed_users;
        let other = Uuid::from_u128(1);
        assert!(allowed.permits(OBJECT_ID.parse().unwrap(), []));
        assert!(allowed.permits(other, ["ANNA@example.com"]));
        assert!(allowed.permits(other, ["x@example.com", "anna@example.com"]));
        assert!(!allowed.permits(other, ["bert@example.com"]));
        assert!(!allowed.permits(other, []));
    }

    #[test]
    fn does_not_print_secrets() {
        let config = load(&valid()).unwrap();
        assert_eq!(config.discogs_token.expose_secret(), "discogs-token");
        let printed = format!("{config:?}");
        for secret in [
            "entra-client-secret",
            "0123456789abcdef",
            "openrouter-key",
            "discogs-token",
        ] {
            assert!(!printed.contains(secret), "{secret} leaked");
        }
    }
}
