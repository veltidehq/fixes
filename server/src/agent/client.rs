//! The HTTP client for a model endpoint. It sends the key only to the address of the request.

use std::error::Error as _;

use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, HeaderValue};
use url::Url;

use super::Error;

/// Follows no redirect and repeats no request. The key is in each request, and no log shows it.
pub fn client(endpoint: &Url, key: &str) -> Result<reqwest::Client, Error> {
    let mut key =
        HeaderValue::from_str(&format!("Bearer {key}")).map_err(|_| Error::InvalidRequest)?;
    key.set_sensitive(true);
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .default_headers(HeaderMap::from_iter([(AUTHORIZATION, key)]));
    // An `http` address is only on this machine, and a proxy would read the key.
    let client = match endpoint.scheme() {
        "http" => client.no_proxy(),
        _ => client,
    };
    client.build().map_err(|_| Error::Client)
}

/// Says whether TLS or the certificate is the cause.
pub fn is_tls(error: &reqwest::Error) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A library that logs the headers of the client shows this text.
    #[test]
    fn the_text_of_the_client_hides_the_key() {
        let endpoint = Url::parse("https://models.example/v1/chat/completions").unwrap();
        let client = client(&endpoint, "do-not-show-this-model-key").unwrap();
        let text = format!("{client:?}");
        assert!(text.contains("authorization"), "{text}");
        assert!(!text.contains("do-not-show"), "the text has the key");
    }
}
