//! The sign-in settings of the install configuration. A message names a setting and never its value.

use openidconnect::{ClientId, ClientSecret, IssuerUrl};
use url::Url;

use super::Error;
use crate::secrets::{has_only_a_path, is_protected};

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
        // A file for a Kubernetes Secret often ends with a line break, which is no part of the value.
        let value = |name| {
            let value = setting(name)?.trim().to_owned();
            (!value.is_empty()).then_some(value)
        };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_value_counts_as_missing() {
        let settings = Settings::read(|_| Some(String::new())).ok().unwrap();
        assert!(settings.sign_in.is_none());
        assert_eq!(settings.url.as_str(), "http://127.0.0.1:8080/");
    }

    #[test]
    fn spaces_and_line_breaks_around_a_value_are_not_a_part_of_it() {
        let settings = Settings::read(|name| match name {
            "FIXES_URL" => Some(" https://fixes.example\n".to_owned()),
            "FIXES_OIDC_ISSUER" => Some("\thttps://accounts.example \n".to_owned()),
            _ => Some(" a-value\r\n".to_owned()),
        });
        let settings = settings.ok().unwrap();
        assert_eq!(settings.url.as_str(), "https://fixes.example/");
        let sign_in = settings.sign_in.unwrap();
        // The provider must name exactly this issuer, and the first Admin must have exactly this address.
        assert_eq!(sign_in.issuer.as_str(), "https://accounts.example");
        assert_eq!(sign_in.client_id.as_str(), "a-value");
        assert_eq!(sign_in.first_admin, "a-value");
        assert_eq!(sign_in.client_secret.secret(), "a-value");

        // A file with only a line break is a missing secret, not an empty one.
        let settings = Settings::read(|name| match name {
            "FIXES_URL" => None,
            "FIXES_OIDC_CLIENT_SECRET" => Some("\n".to_owned()),
            _ => Some("a-value".to_owned()),
        });
        let message = settings.err().unwrap().to_string();
        assert!(message.contains("FIXES_OIDC_CLIENT_SECRET is missing"));
    }
}
