//! The sign-in settings of the install configuration. A message names a setting and never its value.

use openidconnect::{ClientId, ClientSecret, IssuerUrl};
use url::{Host, Url};

use super::Error;

const DEFAULT_URL: &str = "http://127.0.0.1:8080";
const SIGN_IN: [&str; 4] = [
    "FIXES_OIDC_ISSUER",
    "FIXES_OIDC_CLIENT_ID",
    "FIXES_OIDC_CLIENT_SECRET",
    "FIXES_FIRST_ADMIN",
];

pub struct Settings {
    /// The address at which a browser opens Fixes.
    pub(super) url: Url,
    pub(super) sign_in: Option<SignIn>,
}

pub(super) struct SignIn {
    pub issuer: IssuerUrl,
    pub client_id: ClientId,
    pub client_secret: ClientSecret,
    pub first_admin: String,
}

impl Settings {
    /// Without the four sign-in settings, Fixes starts and nobody can use it. Only some of them are a mistake.
    pub fn read(setting: impl Fn(&str) -> Option<String>) -> Result<Self, Error> {
        let value = |name| setting(name).filter(|value| !value.is_empty());
        let url = value("FIXES_URL").unwrap_or_else(|| DEFAULT_URL.to_owned());
        let url = Url::parse(&url)
            .ok()
            .filter(|url| is_protected(url) && has_only_a_path(url) && url.path() == "/")
            .ok_or(Error::Setting {
                name: "FIXES_URL",
                problem: "must be an https address without a path (http only for this machine)",
            })?;

        let sign_in = match SIGN_IN.map(value) {
            [None, None, None, None] => None,
            [
                Some(issuer),
                Some(client_id),
                Some(client_secret),
                Some(first_admin),
            ] => Some(SignIn {
                issuer: read_issuer(issuer)?,
                client_id: ClientId::new(client_id),
                client_secret: ClientSecret::new(client_secret),
                first_admin,
            }),
            some => {
                let missing = SIGN_IN.iter().zip(&some).find(|(_, value)| value.is_none());
                return Err(Error::Setting {
                    name: missing.map_or("", |(name, _)| name),
                    problem: "is missing; sign-in needs all four of its settings",
                });
            }
        };
        Ok(Self { url, sign_in })
    }
}

fn read_issuer(issuer: String) -> Result<IssuerUrl, Error> {
    IssuerUrl::new(issuer)
        .ok()
        .filter(|issuer| is_protected(issuer.url()) && has_only_a_path(issuer.url()))
        .ok_or(Error::Setting {
            name: "FIXES_OIDC_ISSUER",
            problem: "must be an https address (http only for this machine)",
        })
}

fn has_only_a_path(url: &Url) -> bool {
    url.query().is_none()
        && url.fragment().is_none()
        && url.username().is_empty()
        && url.password().is_none()
}

/// Nobody on the network can read or change what goes to this address.
pub(super) fn is_protected(url: &Url) -> bool {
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
    fn an_empty_value_counts_as_missing() {
        let settings = Settings::read(|_| Some(String::new())).ok().unwrap();
        assert!(settings.sign_in.is_none());
        assert_eq!(settings.url.as_str(), "http://127.0.0.1:8080/");
    }
}
