//! The rule for an address to which Fixes sends a credential.

use url::{Host, Url};

/// Nobody on the network can read or change what goes to this address.
pub fn is_protected(url: &Url) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => match url.host() {
            Some(Host::Ipv4(address)) => address.is_loopback(),
            Some(Host::Ipv6(address)) => address.is_loopback(),
            Some(Host::Domain(name)) => name == "localhost",
            None => false,
        },
        _ => false,
    }
}

/// The address has no user, no query and no fragment.
pub fn has_only_a_path(url: &Url) -> bool {
    url.query().is_none()
        && url.fragment().is_none()
        && url.username().is_empty()
        && url.password().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_and_this_machine_are_protected() {
        for (address, expected) in [
            ("https://accounts.example", true),
            ("http://127.0.0.1:8080", true),
            ("http://[::1]:8080", true),
            ("http://localhost", true),
            ("http://accounts.example", false),
            ("http://127.0.0.1.example", false),
            ("http://localhost.example", false),
            ("http://10.0.0.1", false),
            ("http://[2001:db8::1]", false),
            ("http://notlocalhost", false),
            ("ftp://127.0.0.1", false),
        ] {
            assert_eq!(
                is_protected(&Url::parse(address).unwrap()),
                expected,
                "{address}"
            );
        }
    }

    #[test]
    fn a_user_a_query_and_a_fragment_are_more_than_a_path() {
        for (address, expected) in [
            ("https://models.example", true),
            ("https://models.example/v1", true),
            ("https://name@models.example/v1", false),
            ("https://:hidden@models.example/v1", false),
            ("https://models.example/v1?", false),
            ("https://models.example/v1?x=1", false),
            ("https://models.example/v1#", false),
            ("https://models.example/v1#x", false),
        ] {
            assert_eq!(
                has_only_a_path(&Url::parse(address).unwrap()),
                expected,
                "{address}"
            );
        }
    }
}
