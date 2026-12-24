//! The two cookies of Fixes. The prefix `__Host-` makes the browser refuse one that another host sets.

use axum::http::HeaderMap;
use axum::http::header::COOKIE;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

const SESSION: &str = "__Host-fixes-session";
const SESSION_SECONDS: u32 = 12 * 60 * 60;
const SIGN_IN: &str = "__Host-fixes-sign-in";
const SIGN_IN_SECONDS: u32 = 10 * 60;

/// What the browser keeps between the start of a sign-in and the return from the provider.
pub struct Attempt {
    pub state: String,
    pub nonce: String,
    pub verifier: String,
    pub return_to: String,
}

impl Attempt {
    /// Four parts with `.` between them, which base64url and the values of `openidconnect` never contain.
    pub fn cookie(&self) -> String {
        let return_to = URL_SAFE_NO_PAD.encode(&self.return_to);
        let value = [&self.state, &self.nonce, &self.verifier, &return_to].map(String::as_str);
        cookie(SIGN_IN, &value.join("."), "Lax", SIGN_IN_SECONDS)
    }

    pub fn read(headers: &HeaderMap) -> Option<Self> {
        let mut parts = value(headers, SIGN_IN)?.split('.').map(str::to_owned);
        let (state, nonce, verifier) = (parts.next()?, parts.next()?, parts.next()?);
        let return_to = URL_SAFE_NO_PAD.decode(parts.next()?).ok()?;
        let is_whole = ![&state, &nonce, &verifier]
            .iter()
            .any(|part| part.is_empty());
        (is_whole && parts.next().is_none()).then_some(Self {
            state,
            nonce,
            verifier,
            return_to: String::from_utf8(return_to).ok()?,
        })
    }
}

pub fn clear_sign_in() -> String {
    cookie(SIGN_IN, "", "Lax", 0)
}

pub fn session(secret: &str) -> String {
    cookie(SESSION, secret, "Strict", SESSION_SECONDS)
}

pub fn clear_session() -> String {
    cookie(SESSION, "", "Strict", 0)
}

pub fn session_value(headers: &HeaderMap) -> Option<&str> {
    value(headers, SESSION)
}

fn cookie(name: &str, value: &str, same_site: &str, seconds: u32) -> String {
    format!("{name}={value}; Secure; HttpOnly; SameSite={same_site}; Path=/; Max-Age={seconds}")
}

fn value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(COOKIE)
        .iter()
        // Pair by pair, because a cookie of another program can have bytes that are not text.
        .flat_map(|header| header.as_bytes().split(|byte| *byte == b';'))
        .filter_map(|pair| std::str::from_utf8(pair).ok())
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(cookie, value)| (cookie == name).then_some(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn read(value: &str) -> Option<Attempt> {
        let header = format!("theme=dark; {SIGN_IN}={value}; other=1");
        let header = HeaderValue::try_from(header).unwrap();
        Attempt::read(&HeaderMap::from_iter([(COOKIE, header)]))
    }

    #[test]
    fn the_browser_gives_back_the_whole_sign_in() {
        let attempt = Attempt {
            state: "a-state".to_owned(),
            nonce: "a-nonce".to_owned(),
            verifier: "a-verifier".to_owned(),
            return_to: "/projects?name=Zoë; a.b#top".to_owned(),
        };
        let cookie = attempt.cookie();
        let value = cookie.split([';', '=']).nth(1).unwrap();
        let back = read(value).unwrap();
        assert_eq!(
            [back.state, back.nonce, back.verifier, back.return_to],
            [
                attempt.state,
                attempt.nonce,
                attempt.verifier,
                attempt.return_to
            ]
        );
        for damaged in ["", "a.b.c", "a.b.c.Lw.e", "a..c.Lw", ".b.c.Lw", "a.b.c.*"] {
            assert!(read(damaged).is_none(), "{damaged}");
        }
    }

    #[test]
    fn each_cookie_has_the_attributes_that_protect_it() {
        let attempt = Attempt {
            state: "a-state".to_owned(),
            nonce: "a-nonce".to_owned(),
            verifier: "a-verifier".to_owned(),
            return_to: "/".to_owned(),
        };
        for (cookie, expected) in [
            (
                session("s"),
                "__Host-fixes-session=s; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age=43200",
            ),
            // A browser refuses a `__Host-` cookie without `Secure` and `Path=/`, also one that clears.
            (
                clear_session(),
                "__Host-fixes-session=; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age=0",
            ),
            (
                attempt.cookie(),
                "__Host-fixes-sign-in=a-state.a-nonce.a-verifier.Lw; Secure; HttpOnly; SameSite=Lax; Path=/; Max-Age=600",
            ),
            (
                clear_sign_in(),
                "__Host-fixes-sign-in=; Secure; HttpOnly; SameSite=Lax; Path=/; Max-Age=0",
            ),
        ] {
            assert_eq!(cookie, expected);
        }
    }

    #[test]
    fn a_cookie_of_another_program_with_other_letters_does_not_hide_the_session() {
        let header = b"name=Zo\xc3\xab; __Host-fixes-session=a-secret; old=caf\xe9";
        let header = HeaderValue::from_bytes(header).unwrap();
        let headers = HeaderMap::from_iter([(COOKIE, header)]);
        assert_eq!(session_value(&headers), Some("a-secret"));
    }
}
