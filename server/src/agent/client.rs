//! The HTTP client for a model endpoint. It sends the key only to the address of the request.

use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, HeaderValue};
use url::Url;

use super::Error;
use crate::secrets::client::builder;

/// Follows no redirect and repeats no request. The key is in each request, and no log shows it.
pub fn client(endpoint: &Url, key: &str) -> Result<reqwest::Client, Error> {
    let mut key =
        HeaderValue::from_str(&format!("Bearer {key}")).map_err(|_| Error::InvalidRequest)?;
    key.set_sensitive(true);
    let client = builder(endpoint).default_headers(HeaderMap::from_iter([(AUTHORIZATION, key)]));
    client.build().map_err(|_| Error::Client)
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
