//! The two addresses that a browser opens to sign in: the start, and the return from the provider.

use aws_lc_rs::constant_time;
use axum::Router;
use axum::extract::{RawQuery, State};
use axum::http::HeaderMap;
use axum::http::header::{CACHE_CONTROL, SET_COOKIE};
use axum::response::{AppendHeaders, IntoResponse, Redirect, Response};
use axum::routing::get;
use url::form_urlencoded;

use super::cookies::{self, Attempt};
use super::provider::{Provider, known_code};
use super::{Access, Error, people};

const HOME: &str = "/";
const RETURN_PATH_BYTES: usize = 2000;

pub fn routes() -> Router<Access> {
    Router::new()
        .route("/sign-in", get(start))
        .route("/sign-in/callback", get(finish))
}

async fn start(State(access): State<Access>, RawQuery(query): RawQuery) -> Response {
    let Some(provider) = &access.provider else {
        return see_other(HOME, []);
    };
    let return_to = parameter(query.as_deref(), "return_to").unwrap_or_default();
    let return_to = safe_return_path(return_to);
    match provider.start(return_to.clone()).await {
        Ok((address, attempt)) => see_other(address.as_str(), [attempt.cookie()]),
        Err(error) => failed(&error, &return_to, [cookies::clear_sign_in()]),
    }
}

async fn finish(
    State(access): State<Access>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    let Some(provider) = &access.provider else {
        return see_other(HOME, []);
    };
    let query = query.as_deref();
    let Some(attempt) = Attempt::read(&headers) else {
        let error = Error::Expired("no_sign_in_cookie");
        return failed(&error, HOME, [cookies::clear_sign_in()]);
    };
    let return_to = safe_return_path(attempt.return_to.clone());
    let state = parameter(query, "state").unwrap_or_default();
    if constant_time::verify_slices_are_equal(state.as_bytes(), attempt.state.as_bytes()).is_err() {
        // The cookie stays, because it belongs to a sign-in that can still return.
        return failed(&Error::Expired("another_state"), &return_to, []);
    }
    match finish_attempt(&access, provider, query, &attempt).await {
        Ok(secret) => see_other(
            &return_to,
            [cookies::session(&secret), cookies::clear_sign_in()],
        ),
        Err(error) => failed(&error, &return_to, [cookies::clear_sign_in()]),
    }
}

/// Gives the secret of the new session.
async fn finish_attempt(
    access: &Access,
    provider: &Provider,
    query: Option<&str>,
    attempt: &Attempt,
) -> Result<String, Error> {
    if let Some(code) = parameter(query, "error") {
        return Err(match known_code(&code) {
            "access_denied" => Error::Cancelled,
            code => Error::Provider(code),
        });
    }
    let code = parameter(query, "code").ok_or(Error::Provider("no_code"))?;
    let identity = provider.finish(code, attempt).await?;
    people::sign_in(&access.pool, &identity, provider.first_admin()).await
}

fn parameter(query: Option<&str>, name: &str) -> Option<String> {
    form_urlencoded::parse(query?.as_bytes())
        .find_map(|(key, value)| (key == name).then(|| value.into_owned()))
}

/// Only a path of Fixes itself. A browser reads `//` and `/\` as the start of another site.
fn safe_return_path(path: String) -> String {
    let is_safe = path.starts_with('/')
        && !path.starts_with("//")
        && !path.starts_with("/\\")
        && !path.contains(char::is_control)
        && path.len() <= RETURN_PATH_BYTES;
    if is_safe { path } else { HOME.to_owned() }
}

fn failed<const N: usize>(error: &Error, return_to: &str, cookies: [String; N]) -> Response {
    let (reason, cause) = error.sign_in_failure();
    // Anybody can cause these two, so they are no warning that an operator must look at.
    if matches!(error, Error::Cancelled | Error::Expired(_)) {
        tracing::info!(reason, cause, "a sign-in failed");
    } else {
        tracing::warn!(reason, cause, "a sign-in failed");
    }
    let query = form_urlencoded::Serializer::new(String::new())
        .append_pair("reason", reason)
        .append_pair("return_to", return_to)
        .finish();
    see_other(&format!("/sign-in-failed?{query}"), cookies)
}

fn see_other<const N: usize>(address: &str, cookies: [String; N]) -> Response {
    // A header has only ASCII, and a return path can have other letters.
    let address: String = address
        .chars()
        .map(|letter| match letter.is_ascii() {
            true => letter.to_string(),
            false => form_urlencoded::byte_serialize(letter.to_string().as_bytes()).collect(),
        })
        .collect();
    let cookies = cookies.map(|cookie| (SET_COOKIE, cookie));
    (
        [(CACHE_CONTROL, "no-store")],
        AppendHeaders(cookies),
        Redirect::to(&address),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_path_of_fixes_is_a_safe_return_path() {
        let longest = format!("/{}", "a".repeat(1999));
        for path in ["/", "/settings?x=1", "/projects?tab=people#top", &longest] {
            assert_eq!(safe_return_path(path.to_owned()), path);
        }
        let too_long = format!("{longest}a");
        for path in [
            "",
            "//evil.example",
            "/\\evil.example",
            "https://evil.example/",
            "evil.example",
            "/settings\u{7}",
            // A browser removes the tab, and then the address starts with `//`.
            "/\t/evil.example",
            &too_long,
        ] {
            assert_eq!(safe_return_path(path.to_owned()), "/", "{path:?}");
        }
    }

    #[test]
    fn a_return_path_with_other_letters_is_a_valid_header() {
        let answer = see_other("/projects?name=Zoë 1", []);
        assert_eq!(answer.headers()["location"], "/projects?name=Zo%C3%AB 1");
    }
}
