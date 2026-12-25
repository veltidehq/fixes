//! The identity provider: discovery, the authorization code flow with PKCE, and the check of the ID token.

use std::error::Error as _;
use std::time::Duration;

use openidconnect::core::{
    CoreAuthenticationFlow, CoreClient, CoreClientAuthMethod, CoreErrorResponseType,
    CoreIdTokenClaims, CoreJwsSigningAlgorithm as Algorithm, CoreProviderMetadata,
};
use openidconnect::{
    AuthType, AuthorizationCode, ClaimsVerificationError, CsrfToken, DiscoveryError, HttpRequest,
    HttpResponse, Nonce, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, RequestTokenError,
    Scope, StandardErrorResponse, TokenResponse,
};
use url::Url;

use super::cookies::Attempt;
use super::settings::SignIn;
use super::{Error, SignInSettings};
use crate::secrets::is_protected;

const ANSWER_LIMIT: Duration = Duration::from_secs(10);
const ANSWER_BYTES: usize = 1024 * 1024;

/// Only signatures with a public key. The provider's metadata can also name HS256 or `none`.
const ALGORITHMS: [Algorithm; 10] = [
    Algorithm::RsaSsaPkcs1V15Sha256,
    Algorithm::RsaSsaPkcs1V15Sha384,
    Algorithm::RsaSsaPkcs1V15Sha512,
    Algorithm::RsaSsaPssSha256,
    Algorithm::RsaSsaPssSha384,
    Algorithm::RsaSsaPssSha512,
    Algorithm::EcdsaP256Sha256,
    Algorithm::EcdsaP384Sha384,
    Algorithm::EcdsaP521Sha512,
    Algorithm::EdDsa,
];

/// The error codes of RFC 6749 and OpenID Connect Core. Any other text of a provider stays out of the log.
const ERROR_CODES: [&str; 19] = [
    "access_denied",
    "account_selection_required",
    "consent_required",
    "interaction_required",
    "invalid_client",
    "invalid_grant",
    "invalid_request",
    "invalid_request_object",
    "invalid_request_uri",
    "invalid_scope",
    "login_required",
    "registration_not_supported",
    "request_not_supported",
    "request_uri_not_supported",
    "server_error",
    "temporarily_unavailable",
    "unauthorized_client",
    "unsupported_grant_type",
    "unsupported_response_type",
];

pub fn known_code(code: &str) -> &'static str {
    let known = ERROR_CODES.iter().find(|known| **known == code);
    known.copied().unwrap_or("other")
}

/// The person that a checked ID token names.
#[derive(Debug)]
pub struct Identity {
    pub issuer: String,
    pub subject: String,
    pub name: String,
    pub email: Option<String>,
    pub is_email_verified: bool,
}

pub struct Provider {
    settings: SignIn,
    callback: RedirectUrl,
    http: reqwest::Client,
}

impl Provider {
    pub fn new(settings: SignIn, fixes: &Url) -> Result<Self, Error> {
        let callback = fixes.join("/sign-in/callback").map_err(|_| Error::Client)?;
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(ANSWER_LIMIT)
            .build()
            .map_err(|_| Error::Client)?;
        Ok(Self {
            settings,
            callback: RedirectUrl::from_url(callback),
            http,
        })
    }

    pub fn first_admin(&self) -> &str {
        &self.settings.first_admin
    }

    pub fn issuer(&self) -> &str {
        self.settings.issuer.as_str()
    }

    pub fn shown_settings(&self) -> SignInSettings {
        SignInSettings {
            issuer: self.settings.issuer.to_string(),
            client_id: self.settings.client_id.to_string(),
            redirect_url: self.callback.to_string(),
            first_admin: self.settings.first_admin.clone(),
        }
    }

    /// Reads the metadata and the keys. The browser gets one of the addresses, so each is checked here too.
    // ponytail: no cache, so one sign-in reads both two times. Keep them some minutes when sign-ins are frequent.
    async fn discover(&self) -> Result<CoreProviderMetadata, Error> {
        let http = |request| send(self.http.clone(), request);
        let issuer = self.settings.issuer.clone();
        let metadata = CoreProviderMetadata::discover_async(issuer, &http).await?;
        let token_endpoint = metadata
            .token_endpoint()
            .ok_or(Error::Provider("no_token_endpoint"))?;
        if is_protected(metadata.authorization_endpoint().url())
            && is_protected(token_endpoint.url())
        {
            return Ok(metadata);
        }
        Err(Error::Provider("unprotected_address"))
    }

    /// The address of the provider for the browser, and what the browser keeps until it returns.
    pub async fn start(&self, return_to: String) -> Result<(Url, Attempt), Error> {
        let metadata = self.discover().await?;
        let client_id = self.settings.client_id.clone();
        let client = CoreClient::from_provider_metadata(metadata, client_id, None)
            .set_redirect_uri(self.callback.clone());
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let (address, state, nonce) = client
            .authorize_url(
                CoreAuthenticationFlow::AuthorizationCode,
                CsrfToken::new_random,
                Nonce::new_random,
            )
            .add_scopes(["email", "profile"].map(|scope| Scope::new(scope.to_owned())))
            .set_pkce_challenge(challenge)
            .url();
        let attempt = Attempt {
            state: state.into_secret(),
            nonce: nonce.secret().clone(),
            verifier: verifier.into_secret(),
            return_to,
        };
        Ok((address, attempt))
    }

    /// Exchanges the code for a token, and checks the token.
    pub async fn finish(&self, code: String, attempt: &Attempt) -> Result<Identity, Error> {
        let metadata = self.discover().await?;
        let auth_type = auth_type(&metadata);
        let client = CoreClient::from_provider_metadata(
            metadata,
            self.settings.client_id.clone(),
            Some(self.settings.client_secret.clone()),
        )
        .set_redirect_uri(self.callback.clone())
        .set_auth_type(auth_type);
        let http = |request| send(self.http.clone(), request);
        let answer = client
            .exchange_code(AuthorizationCode::new(code))
            .map_err(|_| Error::Provider("no_token_endpoint"))?
            .set_pkce_verifier(PkceCodeVerifier::new(attempt.verifier.clone()))
            .request_async(&http)
            .await?;
        let token = answer.id_token().ok_or(Error::Refused("no_id_token"))?;
        let verifier = client.id_token_verifier().set_allowed_algs(ALGORITHMS);
        let claims = token.claims(&verifier, &Nonce::new(attempt.nonce.clone()))?;
        Ok(self.identity(claims))
    }

    fn identity(&self, claims: &CoreIdTokenClaims) -> Identity {
        let subject = claims.subject().to_string();
        let email = claims.email().map(|email| email.to_string());
        let email = email.filter(|email| !email.is_empty());
        let name = claims.name().and_then(|names| names.get(None));
        let name = [
            name.map(|name| name.to_string()),
            claims.preferred_username().map(|name| name.to_string()),
            email.clone(),
        ];
        let name = name.into_iter().flatten().find(|name| !name.is_empty());
        Identity {
            issuer: self.settings.issuer.to_string(),
            name: name.unwrap_or_else(|| subject.clone()),
            subject,
            email,
            is_email_verified: claims.email_verified() == Some(true),
        }
    }
}

/// The client secret goes in the header, except when the provider names only the request body.
fn auth_type(metadata: &CoreProviderMetadata) -> AuthType {
    let methods = metadata.token_endpoint_auth_methods_supported();
    let has = |method| methods.is_some_and(|methods| methods.contains(&method));
    if has(CoreClientAuthMethod::ClientSecretPost) && !has(CoreClientAuthMethod::ClientSecretBasic)
    {
        AuthType::RequestBody
    } else {
        AuthType::BasicAuth
    }
}

/// The HTTP client of `openidconnect`. It follows no redirect, and stops at an answer that is too large.
async fn send(http: reqwest::Client, request: HttpRequest) -> Result<HttpResponse, Error> {
    let request = reqwest::Request::try_from(request)
        .map_err(|_| Error::Provider("address_is_not_usable"))?;
    if !is_protected(request.url()) {
        return Err(Error::Provider("unprotected_address"));
    }
    let mut response = http.execute(request).await?;
    let mut body = Vec::new();
    while let Some(part) = response.chunk().await? {
        if body.len() + part.len() > ANSWER_BYTES {
            return Err(Error::Provider("answer_is_too_large"));
        }
        body.extend_from_slice(&part);
    }
    let mut answer = HttpResponse::new(body);
    *answer.status_mut() = response.status();
    *answer.headers_mut() = response.headers().clone();
    Ok(answer)
}

// NOTE: these conversions keep only a fixed word. The errors of the libraries can hold a token or a code.

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        Self::Provider(if error.is_timeout() {
            "no_answer_in_time"
        } else if is_tls(&error) {
            "certificate_or_tls"
        } else if error.is_connect() {
            "no_connection"
        } else {
            "broken_answer"
        })
    }
}

fn is_tls(error: &reqwest::Error) -> bool {
    let mut next = error.source();
    while let Some(cause) = next {
        if cause.is::<rustls::Error>() {
            return true;
        }
        // `source` of an I/O error skips the error inside it.
        let inside = cause.downcast_ref().and_then(std::io::Error::get_ref);
        next = match inside {
            Some(inside) => Some(inside),
            None => cause.source(),
        };
    }
    false
}

impl From<DiscoveryError<Error>> for Error {
    fn from(error: DiscoveryError<Error>) -> Self {
        match error {
            DiscoveryError::Request(error) => error,
            DiscoveryError::Validation(_) => Self::Provider("metadata_of_another_issuer"),
            DiscoveryError::Response(..) => Self::Provider("no_metadata_or_keys"),
            _ => Self::Provider("metadata_or_keys_are_not_usable"),
        }
    }
}

type TokenError = RequestTokenError<Error, StandardErrorResponse<CoreErrorResponseType>>;

impl From<TokenError> for Error {
    fn from(error: TokenError) -> Self {
        match error {
            RequestTokenError::Request(error) => error,
            RequestTokenError::ServerResponse(answer) => {
                Self::Provider(known_code(answer.error().as_ref()))
            }
            _ => Self::Provider("token_answer_is_not_usable"),
        }
    }
}

impl From<ClaimsVerificationError> for Error {
    fn from(error: ClaimsVerificationError) -> Self {
        Self::Refused(match error {
            ClaimsVerificationError::Expired(_) => "expired",
            ClaimsVerificationError::InvalidAudience(_) => "audience",
            ClaimsVerificationError::InvalidIssuer(_) => "issuer",
            ClaimsVerificationError::InvalidNonce(_) => "nonce",
            ClaimsVerificationError::SignatureVerification(_) => "signature",
            _ => "other",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::Settings;
    use super::*;
    use serde_json::{Value, json};

    fn identity(changes: Value) -> Identity {
        let settings = Settings::read(|name| {
            let is_address = ["FIXES_URL", "FIXES_OIDC_ISSUER"].contains(&name);
            let value = if is_address { "https://a.example" } else { "x" };
            Some(value.to_owned())
        });
        let Settings { url, sign_in } = settings.unwrap();
        let provider = Provider::new(sign_in.unwrap(), &url).unwrap();
        let mut claims =
            json!({"iss": "https://a.example", "aud": ["x"], "exp": 2, "iat": 1, "sub": "s-1"});
        let changes = changes.as_object().unwrap().clone();
        claims.as_object_mut().unwrap().extend(changes);
        provider.identity(&serde_json::from_value(claims).unwrap())
    }

    #[test]
    fn only_signatures_with_a_public_key_are_permitted() {
        let expected = json!([
            "RS256", "RS384", "RS512", "PS256", "PS384", "PS512", "ES256", "ES384", "ES512",
            "EdDSA"
        ]);
        assert_eq!(json!(ALGORITHMS), expected);
    }

    #[test]
    fn the_name_is_the_first_claim_that_has_text() {
        let all = json!({"name": "Ada", "preferred_username": "ada", "email": "a@a.example"});
        assert_eq!(identity(all).name, "Ada");
        let no_name = json!({"name": "", "preferred_username": "ada", "email": "a@a.example"});
        assert_eq!(identity(no_name).name, "ada");
        let empty = identity(json!({"preferred_username": "", "email": ""}));
        assert_eq!((empty.name.as_str(), empty.email), ("s-1", None));
    }

    #[test]
    fn a_verified_address_can_be_text() {
        for (value, expected) in [
            (json!(true), true),
            (json!("true"), true),
            (json!("false"), false),
            (json!(false), false),
        ] {
            let person = identity(json!({"email": "a@a.example", "email_verified": value}));
            assert_eq!(person.is_email_verified, expected, "{value}");
        }
        assert!(!identity(json!({"email": "a@a.example"})).is_email_verified);
    }
}
