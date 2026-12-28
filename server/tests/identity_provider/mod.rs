//! An identity provider with OpenID Connect for tests. It listens on a loopback port and can make each wrong token.

use std::collections::HashMap;
use std::error::Error;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::rsa::{KeyPair, KeySize};
use aws_lc_rs::signature::{KeyPair as _, RSA_PKCS1_SHA256};
use aws_lc_rs::{digest, hmac, rand};
use axum::extract::{Path, State};
use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{Html, Redirect};
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use url::Url;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

pub const CLIENT_ID: &str = "fixes-test";
pub const CLIENT_SECRET: &str = "do-not-log-this-client-secret";
const KEY_ID: &str = "test-key";

/// The ID token that the provider gives for a code.
#[derive(Clone, Copy, Debug)]
pub enum Token {
    Good,
    WrongIssuer,
    WrongAudience,
    /// The audience of Fixes and one more.
    SecondAudience,
    /// Signed with a key that the provider does not publish.
    WrongSignature,
    WrongNonce,
    Expired,
    /// Algorithm `none`, without a signature.
    Unsigned,
    /// Algorithm HS256, with the client secret as the key.
    SignedWithClientSecret,
}

#[derive(Clone, Copy, Debug)]
pub struct Person {
    pub subject: &'static str,
    pub email: Option<&'static str>,
    pub email_verified: Option<bool>,
    pub name: Option<&'static str>,
}

/// The people that a real browser can choose at the provider.
const PEOPLE: [Person; 2] = [
    Person {
        subject: "subject-of-ada",
        email: Some("ada@example.com"),
        email_verified: Some(true),
        name: Some("Ada Lovelace"),
    },
    Person {
        subject: "subject-of-grace",
        email: Some("grace@example.com"),
        email_verified: Some(true),
        name: Some("Grace Hopper"),
    },
];

struct Grant {
    challenge: String,
    redirect_uri: String,
    nonce: String,
    person: Person,
    token: Token,
}

struct Shared {
    issuer: String,
    key: KeyPair,
    unpublished_key: KeyPair,
    grants: Mutex<HashMap<String, Grant>>,
    metadata_requests: Mutex<u32>,
    token_requests: Mutex<u32>,
    tokens_given: Mutex<u32>,
    secrets: Mutex<Vec<String>>,
}

pub struct Provider {
    shared: Arc<Shared>,
}

impl Provider {
    pub async fn start() -> TestResult<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let shared = Arc::new(Shared {
            issuer: format!("http://{}", listener.local_addr()?),
            key: KeyPair::generate(KeySize::Rsa2048)?,
            unpublished_key: KeyPair::generate(KeySize::Rsa2048)?,
            grants: Mutex::default(),
            metadata_requests: Mutex::default(),
            token_requests: Mutex::default(),
            tokens_given: Mutex::default(),
            secrets: Mutex::new(vec![CLIENT_SECRET.to_owned(), basic()]),
        });
        let router = Router::new()
            .route("/.well-known/openid-configuration", get(discovery))
            .route("/keys", get(keys))
            .route("/token", post(token))
            .route("/authorize", get(people_page))
            .route("/agree/{person}", get(agree))
            .with_state(shared.clone());
        tokio::spawn(async move { axum::serve(listener, router).await });
        Ok(Self { shared })
    }

    pub fn issuer(&self) -> &str {
        &self.shared.issuer
    }

    /// The person agrees at the address to which Fixes sent the browser. Gives the address of the return to Fixes.
    pub fn approve(&self, authorization: &str, person: Person, token: Token) -> TestResult<String> {
        self.shared.approve(authorization, person, token)
    }

    /// How many times Fixes read the metadata, which it does first in each call of the provider.
    pub fn metadata_requests(&self) -> u32 {
        *locked(&self.shared.metadata_requests)
    }

    /// How many times Fixes asked for a token.
    pub fn token_requests(&self) -> u32 {
        *locked(&self.shared.token_requests)
    }

    /// How many tokens Fixes got, right and wrong ones.
    pub fn tokens_given(&self) -> u32 {
        *locked(&self.shared.tokens_given)
    }

    /// The client secret, also as the header has it, and each code, state, nonce, verifier and token of this run.
    pub fn secrets(&self) -> Vec<String> {
        locked(&self.shared.secrets).clone()
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn random_text() -> TestResult<String> {
    let mut bytes = [0; 32];
    rand::fill(&mut bytes)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn encoded(value: &Value) -> String {
    URL_SAFE_NO_PAD.encode(value.to_string())
}

/// The client and its secret as the header `Authorization` has them.
fn basic() -> String {
    STANDARD.encode(format!("{CLIENT_ID}:{CLIENT_SECRET}"))
}

async fn discovery(State(shared): State<Arc<Shared>>) -> Json<Value> {
    *locked(&shared.metadata_requests) += 1;
    let issuer = &shared.issuer;
    Json(json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/authorize"),
        "token_endpoint": format!("{issuer}/token"),
        "jwks_uri": format!("{issuer}/keys"),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "scopes_supported": ["openid", "email", "profile"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["client_secret_basic", "client_secret_post"],
        // A provider can name these two. Fixes must refuse them all the same.
        "id_token_signing_alg_values_supported": ["RS256", "HS256", "none"],
    }))
}

async fn keys(State(shared): State<Arc<Shared>>) -> Json<Value> {
    let public = shared.key.public_key();
    Json(json!({"keys": [{
        "kty": "RSA",
        "use": "sig",
        "alg": "RS256",
        "kid": KEY_ID,
        "n": URL_SAFE_NO_PAD.encode(public.modulus().big_endian_without_leading_zero()),
        "e": URL_SAFE_NO_PAD.encode(public.exponent().big_endian_without_leading_zero()),
    }]}))
}

/// The page of the provider in a real browser. Each link has the whole question of Fixes.
async fn people_page(uri: Uri) -> Html<String> {
    let query = uri.query().unwrap_or("").replace('&', "&amp;");
    let links = PEOPLE.iter().enumerate().map(|(number, person)| {
        let name = person.name.unwrap_or(person.subject);
        format!("<p><a href=\"/agree/{number}?{query}\">{name}</a></p>")
    });
    let links: String = links.collect();
    Html(format!(
        "<!doctype html><html lang=\"en\"><title>Provider</title><h1>Who are you?</h1>{links}</html>"
    ))
}

async fn agree(
    State(shared): State<Arc<Shared>>,
    Path(person): Path<usize>,
    uri: Uri,
) -> Result<Redirect, StatusCode> {
    let person = PEOPLE.get(person).ok_or(StatusCode::NOT_FOUND)?;
    let question = format!("{}/authorize?{}", shared.issuer, uri.query().unwrap_or(""));
    let callback = shared.approve(&question, *person, Token::Good);
    let callback = callback.map_err(|_| StatusCode::BAD_REQUEST)?;
    Ok(Redirect::to(&callback))
}

async fn token(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Form(form): Form<HashMap<String, String>>,
) -> (StatusCode, Json<Value>) {
    *locked(&shared.token_requests) += 1;
    match shared.redeem(&headers, &form) {
        Ok(answer) => {
            *locked(&shared.tokens_given) += 1;
            (StatusCode::OK, Json(answer))
        }
        Err(error) => {
            println!("the provider refuses the code: {error}");
            let refusal = json!({"error": "invalid_grant"});
            (StatusCode::BAD_REQUEST, Json(refusal))
        }
    }
}

impl Shared {
    fn approve(&self, authorization: &str, person: Person, token: Token) -> TestResult<String> {
        let authorization = Url::parse(authorization)?;
        let asked: HashMap<_, _> = authorization.query_pairs().into_owned().collect();
        let value = |name: &str| asked.get(name).cloned().ok_or(format!("no {name}"));
        let endpoint = format!("{}/authorize", self.issuer);
        if !authorization.as_str().starts_with(&format!("{endpoint}?")) {
            return Err(format!("{authorization} is not the provider").into());
        }
        if value("response_type")? != "code" || value("client_id")? != CLIENT_ID {
            return Err("not a code request of this client".into());
        }
        if value("code_challenge_method")? != "S256" {
            return Err("no PKCE with S256".into());
        }
        let (code, state) = (random_text()?, value("state")?);
        let grant = Grant {
            challenge: value("code_challenge")?,
            redirect_uri: value("redirect_uri")?,
            nonce: value("nonce")?,
            person,
            token,
        };
        let mut callback = Url::parse(&grant.redirect_uri)?;
        callback
            .query_pairs_mut()
            .append_pair("code", &code)
            .append_pair("state", &state);
        let mut secrets = locked(&self.secrets);
        secrets.extend([code.clone(), state, grant.nonce.clone()]);
        locked(&self.grants).insert(code, grant);
        Ok(callback.into())
    }

    /// Gives a token only to the right client, for a code that was not used, with the verifier of its challenge.
    fn redeem(&self, headers: &HeaderMap, form: &HashMap<String, String>) -> TestResult<Value> {
        let field = |name: &str| {
            form.get(name)
                .map(String::as_str)
                .ok_or(format!("no {name}"))
        };
        let in_header = headers
            .get(AUTHORIZATION)
            .is_some_and(|value| value.as_bytes() == format!("Basic {}", basic()).as_bytes());
        let in_body = form.get("client_id").is_some_and(|id| id == CLIENT_ID)
            && form
                .get("client_secret")
                .is_some_and(|secret| secret == CLIENT_SECRET);
        if !in_header && !in_body {
            return Err("wrong client or client secret".into());
        }
        if field("grant_type")? != "authorization_code" {
            return Err("wrong grant_type".into());
        }
        let grant = locked(&self.grants)
            .remove(field("code")?)
            .ok_or("unknown or used code")?;
        if field("redirect_uri")? != grant.redirect_uri {
            return Err("wrong redirect_uri".into());
        }
        let verifier = field("code_verifier")?;
        let challenge = digest::digest(&digest::SHA256, verifier.as_bytes());
        if URL_SAFE_NO_PAD.encode(challenge) != grant.challenge {
            return Err("wrong PKCE verifier".into());
        }
        let (id_token, access_token) = (self.id_token(&grant)?, random_text()?);
        locked(&self.secrets).extend([verifier.to_owned(), id_token.clone(), access_token.clone()]);
        Ok(json!({
            "access_token": access_token,
            "token_type": "Bearer",
            "expires_in": 300,
            "id_token": id_token,
        }))
    }

    fn id_token(&self, grant: &Grant) -> TestResult<String> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let (issued, expires) = match grant.token {
            Token::Expired => (now - 7200, now - 3600),
            _ => (now, now + 300),
        };
        let person = grant.person;
        let mut claims = json!({
            "iss": match grant.token {
                Token::WrongIssuer => "https://another-provider.example",
                _ => self.issuer.as_str(),
            },
            "aud": match grant.token {
                Token::WrongAudience => json!("another-client"),
                Token::SecondAudience => json!([CLIENT_ID, "another-client"]),
                _ => json!(CLIENT_ID),
            },
            "nonce": match grant.token {
                Token::WrongNonce => "another-nonce",
                _ => grant.nonce.as_str(),
            },
            "sub": person.subject,
            "iat": issued,
            "exp": expires,
        });
        for (claim, value) in [
            ("email", person.email.map(Value::from)),
            ("email_verified", person.email_verified.map(Value::from)),
            ("name", person.name.map(Value::from)),
        ] {
            if let Some(value) = value {
                claims[claim] = value;
            }
        }
        let algorithm = match grant.token {
            Token::Unsigned => "none",
            Token::SignedWithClientSecret => "HS256",
            _ => "RS256",
        };
        let head = json!({"alg": algorithm, "kid": KEY_ID, "typ": "JWT"});
        let signed = format!("{}.{}", encoded(&head), encoded(&claims));
        let signature = match grant.token {
            Token::Unsigned => Vec::new(),
            Token::SignedWithClientSecret => {
                let key = hmac::Key::new(hmac::HMAC_SHA256, CLIENT_SECRET.as_bytes());
                hmac::sign(&key, signed.as_bytes()).as_ref().to_vec()
            }
            Token::WrongSignature => sign(&self.unpublished_key, &signed)?,
            _ => sign(&self.key, &signed)?,
        };
        Ok(format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature)))
    }
}

fn sign(key: &KeyPair, text: &str) -> TestResult<Vec<u8>> {
    let mut signature = vec![0; key.public_modulus_len()];
    let random = SystemRandom::new();
    key.sign(&RSA_PKCS1_SHA256, &random, text.as_bytes(), &mut signature)?;
    Ok(signature)
}
