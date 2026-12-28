//! OpenID Connect authorization code flow with PKCE. The `openidconnect` crate validates tokens.

use std::{pin::Pin, time::Duration};

use anyhow::{Context, anyhow, ensure};
use openidconnect::{
    AdditionalClaims, AsyncHttpClient, AuthType, AuthenticationFlow, AuthorizationCode, Client,
    ClientId, ClientSecret, CsrfToken, EmptyExtraTokenFields, HttpRequest, HttpResponse,
    IdTokenFields, IssuerUrl, Nonce, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope,
    StandardErrorResponse, StandardTokenResponse, TokenResponse,
    core::{
        CoreAuthDisplay, CoreAuthPrompt, CoreErrorResponseType, CoreGenderClaim, CoreJsonWebKey,
        CoreJweContentEncryptionAlgorithm, CoreJwsSigningAlgorithm, CoreProviderMetadata,
        CoreResponseType, CoreRevocableToken, CoreRevocationErrorResponse,
        CoreTokenIntrospectionResponse, CoreTokenType,
    },
};
use secrecy::ExposeSecret;
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

use super::session::PendingLogin;
use crate::config::Config;

const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

/// Claims that Entra adds to the standard ones.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct EntraClaims {
    /// Tenant ID.
    tid: Uuid,
    /// Object ID of the user, stable across all apps of the tenant.
    oid: Uuid,
}

impl AdditionalClaims for EntraClaims {}

type EntraTokenResponse = StandardTokenResponse<
    IdTokenFields<
        EntraClaims,
        EmptyExtraTokenFields,
        CoreGenderClaim,
        CoreJweContentEncryptionAlgorithm,
        CoreJwsSigningAlgorithm,
    >,
    CoreTokenType,
>;

type EntraClient<
    HasAuthUrl = openidconnect::EndpointSet,
    HasTokenUrl = openidconnect::EndpointMaybeSet,
> = Client<
    EntraClaims,
    CoreAuthDisplay,
    CoreGenderClaim,
    CoreJweContentEncryptionAlgorithm,
    CoreJsonWebKey,
    CoreAuthPrompt,
    StandardErrorResponse<CoreErrorResponseType>,
    EntraTokenResponse,
    CoreTokenIntrospectionResponse,
    CoreRevocableToken,
    CoreRevocationErrorResponse,
    HasAuthUrl,
    openidconnect::EndpointNotSet,
    openidconnect::EndpointNotSet,
    openidconnect::EndpointNotSet,
    HasTokenUrl,
    openidconnect::EndpointMaybeSet,
>;

/// Verified identity from the ID token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub object_id: Uuid,
    pub display_name: String,
    /// The `email` claim, then the sign-in name. At least one entry.
    pub emails: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct OidcClient {
    http: HttpClient,
    issuer: IssuerUrl,
    tenant_id: Uuid,
    client_id: ClientId,
    client_secret: ClientSecret,
    redirect_url: RedirectUrl,
}

impl OidcClient {
    pub fn new(config: &Config) -> anyhow::Result<Self> {
        let http = reqwest::Client::builder()
            // Following redirects would allow server-side request forgery.
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .build()?;
        let entra = &config.entra;
        Ok(Self {
            http: HttpClient(http),
            // The tenant-specific issuer. `common` would accept accounts from every tenant.
            issuer: IssuerUrl::new(format!(
                "{}/{}/v2.0",
                config.endpoints.entra, entra.tenant_id
            ))?,
            tenant_id: entra.tenant_id,
            client_id: ClientId::new(entra.client_id.to_string()),
            client_secret: ClientSecret::new(entra.client_secret.expose_secret().to_owned()),
            redirect_url: RedirectUrl::from_url(config.app_url.join("/auth/callback")?),
        })
    }

    /// Starts a login. Returns the address at Microsoft and the values to keep in the session.
    pub async fn start(&self, return_to: String) -> anyhow::Result<(Url, PendingLogin)> {
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let (url, state, nonce) = self
            .discover()
            .await?
            .authorize_url(
                AuthenticationFlow::<CoreResponseType>::AuthorizationCode,
                CsrfToken::new_random,
                Nonce::new_random,
            )
            .add_scope(Scope::new("profile".to_owned()))
            .add_scope(Scope::new("email".to_owned()))
            .add_prompt(CoreAuthPrompt::SelectAccount)
            .set_pkce_challenge(challenge)
            .url();
        let pending = PendingLogin {
            state: state.into_secret(),
            nonce: nonce.secret().clone(),
            pkce_verifier: verifier.into_secret(),
            return_to,
        };
        Ok((url, pending))
    }

    /// Exchanges the code and verifies signature, issuer, audience, expiry, nonce and tenant.
    pub async fn finish(&self, code: String, pending: PendingLogin) -> anyhow::Result<Identity> {
        let client = self.discover().await?;
        let response = client
            .exchange_code(AuthorizationCode::new(code))?
            .set_pkce_verifier(PkceCodeVerifier::new(pending.pkce_verifier))
            .request_async(&self.http)
            .await
            .context("code exchange failed")?;
        let id_token = response
            .id_token()
            .ok_or_else(|| anyhow!("the token response has no ID token"))?;
        let claims = id_token
            .claims(&client.id_token_verifier(), &Nonce::new(pending.nonce))
            .context("the ID token is not valid")?;

        let entra = claims.additional_claims();
        ensure!(
            entra.tid == self.tenant_id,
            "the ID token belongs to tenant {}",
            entra.tid
        );

        let mut emails: Vec<String> = Vec::new();
        let candidates = [
            claims.email().map(|email| email.as_str()),
            claims.preferred_username().map(|name| name.as_str()),
        ];
        for email in candidates.into_iter().flatten() {
            if !emails.iter().any(|known| known.eq_ignore_ascii_case(email)) {
                emails.push(email.to_owned());
            }
        }
        let first = emails
            .first()
            .ok_or_else(|| anyhow!("the ID token has neither an e-mail address nor a user name"))?;
        let display_name = claims
            .name()
            .and_then(|name| name.get(None))
            .map_or_else(|| first.clone(), |name| name.as_str().to_owned());
        Ok(Identity {
            object_id: entra.oid,
            display_name,
            emails,
        })
    }

    /// Whether the tenant exists and Microsoft can be reached.
    pub async fn check(&self) -> anyhow::Result<()> {
        self.discover().await.map(drop)
    }

    /// Loads the signing keys every time. Logins are rare, and Microsoft rotates its keys.
    async fn discover(&self) -> anyhow::Result<EntraClient> {
        let metadata = CoreProviderMetadata::discover_async(self.issuer.clone(), &self.http)
            .await
            .context("cannot load the OpenID configuration from Microsoft")?;
        Ok(Client::from_provider_metadata(
            metadata,
            self.client_id.clone(),
            Some(self.client_secret.clone()),
        )
        .set_redirect_uri(self.redirect_url.clone())
        .set_auth_type(AuthType::RequestBody))
    }
}

/// Connects the `openidconnect` crate with our version of `reqwest`.
#[derive(Debug, Clone)]
struct HttpClient(reqwest::Client);

#[derive(Debug, thiserror::Error)]
#[error(transparent)]
struct HttpError(#[from] anyhow::Error);

impl HttpClient {
    async fn send(&self, request: HttpRequest) -> anyhow::Result<HttpResponse> {
        let (parts, body) = request.into_parts();
        let response = self
            .0
            .request(parts.method, parts.uri.to_string())
            .headers(parts.headers)
            .body(body)
            .send()
            .await?;

        let mut result = HttpResponse::new(Vec::new());
        *result.status_mut() = response.status();
        *result.headers_mut() = response.headers().clone();
        let body = response.bytes().await?;
        ensure!(
            body.len() <= MAX_RESPONSE_BYTES,
            "the response is too large"
        );
        *result.body_mut() = body.to_vec();
        Ok(result)
    }
}

impl<'c> AsyncHttpClient<'c> for HttpClient {
    type Error = HttpError;
    type Future = Pin<Box<dyn Future<Output = Result<HttpResponse, HttpError>> + Send + 'c>>;

    fn call(&'c self, request: HttpRequest) -> Self::Future {
        Box::pin(async move { Ok(self.send(request).await?) })
    }
}
