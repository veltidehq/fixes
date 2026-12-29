//! An install of Fixes with sign-in at a provider of its own, and what its answers say.

use std::cell::RefCell;
use std::collections::HashMap;

use serde_json::Value;
use url::Url;

use crate::identity_provider::{CLIENT_ID, CLIENT_SECRET, Person, Provider, Token};
use crate::running_fixes::{Answer, Browser, Database, Fixes, SignIn, USUAL_LOG};
use crate::{ME, TestResult};

/// Fixes with sign-in at a provider of its own.
pub(crate) struct Install {
    pub(crate) provider: Provider,
    pub(crate) fixes: Fixes,
    /// The cookie values of the browsers that `person_after_sign_in` made.
    pub(crate) cookie_values: RefCell<Vec<String>>,
}

pub(crate) async fn install(test: &str, first_admin: &str) -> TestResult<Install> {
    install_with_log(test, first_admin, USUAL_LOG).await
}

/// `levels` is the value of `RUST_LOG`, for a test that reads the log of each level.
pub(crate) async fn install_with_log(
    test: &str,
    first_admin: &str,
    levels: &str,
) -> TestResult<Install> {
    install_as(first_admin, async |sign_in| {
        Fixes::start_with_log(test, Some(sign_in), levels).await
    })
    .await
}

/// The same on a database that the test made.
pub(crate) async fn install_on(made: Database, first_admin: &str) -> TestResult<Install> {
    install_as(first_admin, async |sign_in| {
        Fixes::start_on(made, Some(sign_in)).await
    })
    .await
}

async fn install_as(
    first_admin: &str,
    start: impl AsyncFnOnce(&SignIn<'_>) -> TestResult<Fixes>,
) -> TestResult<Install> {
    let provider = Provider::start().await?;
    let sign_in = SignIn {
        issuer: provider.issuer(),
        client_id: CLIENT_ID,
        client_secret: CLIENT_SECRET,
        first_admin,
    };
    let fixes = start(&sign_in).await?;
    Ok(Install {
        provider,
        fixes,
        cookie_values: RefCell::default(),
    })
}

impl Install {
    /// The address of the return to Fixes, without `FIXES_URL`, after the person agreed at the provider.
    pub(crate) fn approve(
        &self,
        start: &Answer,
        person: Person,
        token: Token,
    ) -> TestResult<String> {
        assert_eq!(start.status, 303, "{start:?}");
        let callback = self.provider.approve(location(start)?, person, token)?;
        let path = callback.strip_prefix(&self.fixes.url);
        Ok(path
            .ok_or("redirect_uri is not below FIXES_URL")?
            .to_owned())
    }

    /// One whole sign-in in `browser`. Gives the answer to the return from the provider.
    pub(crate) async fn sign_in(
        &self,
        browser: &mut Browser,
        person: Person,
        token: Token,
        return_to: &str,
    ) -> TestResult<Answer> {
        let return_to: String =
            url::form_urlencoded::byte_serialize(return_to.as_bytes()).collect();
        let start = browser
            .get(&format!("/sign-in?return_to={return_to}"))
            .await?;
        let callback = self.approve(&start, person, token)?;
        browser.get(&callback).await
    }

    /// What Fixes says about a person who signs in with a good token in a new browser.
    pub(crate) async fn person_after_sign_in(&self, person: Person) -> TestResult<Value> {
        let mut browser = self.fixes.browser();
        let back = self.sign_in(&mut browser, person, Token::Good, "/").await?;
        assert_eq!((back.status, back.header("location")), (303, Some("/")));
        let me = browser.get(ME).await?;
        assert_eq!(me.status, 200, "{me:?}");
        self.cookie_values
            .borrow_mut()
            .append(&mut browser.cookie_values);
        me.json()
    }

    /// Stops Fixes. Fails when its log has the client secret, a code, a token or a cookie value of this test.
    pub(crate) async fn end(self, browsers: &[&Browser]) -> TestResult {
        let mut secrets = self.provider.secrets();
        secrets.extend(self.cookie_values.take());
        for browser in browsers {
            secrets.extend(browser.cookie_values.iter().cloned());
        }
        self.fixes.stop_without_a_secret_in_the_log(&secrets).await
    }
}

pub(crate) fn location(answer: &Answer) -> TestResult<&str> {
    Ok(answer.header("location").ok_or("no Location")?)
}

pub(crate) fn error_code(answer: &Answer) -> String {
    let body = answer.json().unwrap_or_default();
    body["error"]["code"]
        .as_str()
        .unwrap_or(&answer.body)
        .to_owned()
}

/// The reason and the return path of an answer that sends the browser to the failure page.
pub(crate) fn failure(answer: &Answer) -> TestResult<(String, String)> {
    assert_eq!(answer.status, 303, "{answer:?}");
    let page = location(answer)?;
    assert!(page.starts_with("/sign-in-failed?"), "{page}");
    let page = Url::parse("http://fixes.invalid")?.join(page)?;
    let said: HashMap<_, _> = page.query_pairs().into_owned().collect();
    assert_eq!(said.len(), 2, "{page}");
    Ok((said["reason"].clone(), said["return_to"].clone()))
}
