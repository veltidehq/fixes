//! The HTTP client for each address to which Fixes sends a credential.

use std::error::Error as _;

use url::Url;

/// Follows no redirect and repeats no request, because each request can have a credential.
pub fn builder(address: &Url) -> reqwest::ClientBuilder {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never());
    // An `http` address is only on this machine, and a proxy would read the credential.
    match address.scheme() {
        "http" => client.no_proxy(),
        _ => client,
    }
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
