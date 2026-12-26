//! Sign-ins that Fixes must refuse: a wrong token, a return that is not its own, an unsafe return path, no settings.

// NOTE: only the Linux client of Fixes reads `SSL_CERT_FILE`; on macOS it asks the system.
#[cfg(target_os = "linux")]
mod company_certificate;

use crate::identity_provider::Token;
use crate::running_fixes::Fixes;
use crate::{ADA, CURRENT_SESSION, ME, PEOPLE, SESSION, SESSIONS, SIGN_IN, TestResult};
use crate::{assert_protected, error_code, failure, install};

#[tokio::test]
async fn container_a_refused_token_creates_no_session() -> TestResult {
    let install = install("refused_token", "ada@example.com").await?;
    let wrong = [
        Token::WrongIssuer,
        Token::WrongAudience,
        Token::SecondAudience,
        Token::WrongSignature,
        Token::WrongNonce,
        Token::Expired,
        Token::Unsigned,
        Token::SignedWithClientSecret,
    ];
    let mut browsers = Vec::new();
    for token in wrong {
        let mut browser = install.fixes.browser();
        let back = install
            .sign_in(&mut browser, ADA, token, "/problems")
            .await?;
        let expected = ("refused".to_owned(), "/problems".to_owned());
        assert_eq!(failure(&back)?, expected, "{token:?}");
        assert!(back.cookie(SESSION).is_none(), "{token:?} {back:?}");
        assert!(!browser.cookies.contains_key(SIGN_IN), "{token:?}");
        assert_eq!(back.headers("set-cookie").len(), 1, "{token:?} {back:?}");
        assert_eq!(install.fixes.number(SESSIONS).await?, 0, "{token:?}");
        assert_eq!(install.fixes.number(PEOPLE).await?, 0, "{token:?}");
        browsers.push(browser);
    }
    // Each wrong token did arrive: Fixes refused it, not the provider.
    assert_eq!(install.provider.tokens_given(), 8);

    let mut browser = install.fixes.browser();
    let back = install
        .sign_in(&mut browser, ADA, Token::Good, "/problems")
        .await?;
    assert_eq!(
        (back.status, back.header("location")),
        (303, Some("/problems"))
    );
    assert_eq!(install.fixes.number(SESSIONS).await?, 1);
    browsers.push(browser);
    install.end(&browsers.iter().collect::<Vec<_>>()).await
}

#[tokio::test]
async fn container_a_return_without_its_sign_in_is_refused() -> TestResult {
    let install = install("lost_sign_in", "ada@example.com").await?;
    let mut browser = install.fixes.browser();
    let start = browser.get("/sign-in?return_to=%2Fproblems").await?;
    let callback = install.approve(&start, ADA, Token::Good)?;
    let calls_of_the_start = install.provider.metadata_requests();

    let mut other_browser = install.fixes.browser();
    let stolen = other_browser.get(&callback).await?;
    assert_eq!(failure(&stolen)?, ("expired".to_owned(), "/".to_owned()));
    assert!(stolen.cookie(SESSION).is_none(), "{stolen:?}");
    assert_protected(stolen.cookie(SIGN_IN), "Lax", 0);

    let (with_code, _state) = callback.split_once("&state=").ok_or("no state")?;
    let other_state = format!("{with_code}&state=another-state");
    let denied = "/sign-in/callback?error=access_denied&state=another-state";
    for forged in [other_state.as_str(), denied] {
        let answer = browser.get(forged).await?;
        assert_eq!(failure(&answer)?.0, "expired", "{forged}");
        assert!(answer.cookie(SESSION).is_none(), "{answer:?}");
        assert!(answer.cookie(SIGN_IN).is_none(), "the sign-in cookie stays");
    }
    assert_eq!(install.provider.token_requests(), 0, "Fixes sent no code");
    assert_eq!(
        install.provider.metadata_requests(),
        calls_of_the_start,
        "Fixes did not call the provider"
    );
    assert_eq!(install.fixes.number(SESSIONS).await?, 0);

    let back = browser.get(&callback).await?;
    assert_eq!(
        (back.status, back.header("location")),
        (303, Some("/problems"))
    );
    assert_eq!(install.provider.token_requests(), 1);
    install.end(&[&browser, &other_browser]).await
}

#[tokio::test]
async fn container_an_unsafe_return_path_becomes_home() -> TestResult {
    let install = install("return_path", "ada@example.com").await?;
    let too_long = format!("/{}", "a".repeat(2000));
    let unsafe_paths = [
        "//evil.example",
        "/\\evil.example",
        "https://evil.example/",
        "evil.example",
        "/settings\u{7}",
        "/\t/evil.example",
        too_long.as_str(),
    ];
    let mut browser = install.fixes.browser();
    for path in unsafe_paths {
        let back = install
            .sign_in(&mut browser, ADA, Token::Good, path)
            .await?;
        assert_eq!(
            (back.status, back.header("location")),
            (303, Some("/")),
            "{path}"
        );
    }
    let back = install
        .sign_in(&mut browser, ADA, Token::Good, &too_long[..2000])
        .await?;
    assert_eq!(
        back.header("location"),
        Some(&too_long[..2000]),
        "2,000 bytes are permitted"
    );
    install.end(&[&browser]).await
}

#[tokio::test]
async fn container_nobody_gets_in_without_the_sign_in_settings() -> TestResult {
    let fixes = Fixes::start("not_set_up", None).await?;
    let mut browser = fixes.browser();
    let own = fixes.url.clone();
    for (method, path) in [("GET", ME), ("DELETE", CURRENT_SESSION)] {
        let closed = browser.send(method, path, Some(&own)).await?;
        let said = (closed.status, error_code(&closed));
        assert_eq!(
            said,
            (503, "sign_in_not_set_up".to_owned()),
            "{method} {path}"
        );
    }
    for path in ["/sign-in", "/sign-in/callback?code=a-code&state=a-state"] {
        let answer = browser.get(path).await?;
        assert_eq!(
            (answer.status, answer.header("location")),
            (303, Some("/")),
            "{path}"
        );
    }
    assert!(browser.cookies.is_empty(), "{:?}", browser.cookies);
    fixes.stop().await?;
    Ok(())
}
