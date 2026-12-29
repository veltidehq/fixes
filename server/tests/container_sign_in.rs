//! Sign-in with the real program, PostgreSQL and a test identity provider.
//! It runs in CI, and on a workstation with a PostgreSQL server in `FIXES_TEST_DATABASE_URL`.

mod audit_record;
mod database_users;
mod github_connection;
mod identity_provider;
mod install_with_sign_in;
mod metrics_port;
mod model_settings;
mod people_access;
mod project_people;
mod projects;
mod provider_change;
mod refused_sign_ins;
mod running_fixes;

use std::collections::HashMap;
use std::error::Error;
use std::time::Duration;

use aws_lc_rs::digest;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use identity_provider::{Person, Token};
use install_with_sign_in::{Install, error_code, failure, install, location};
use serde_json::json;
use url::Url;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const SESSION: &str = "__Host-fixes-session";
const SIGN_IN: &str = "__Host-fixes-sign-in";
const ME: &str = "/api/v1/people/me";
const CURRENT_SESSION: &str = "/api/v1/sessions/current";
const SESSIONS: &str = "SELECT count(*) FROM access.sessions";
const PEOPLE: &str = "SELECT count(*) FROM access.people";
const ADMINS: &str = "SELECT count(*) FROM access.people WHERE is_admin";

const ADA: Person = Person {
    subject: "subject-of-ada",
    email: Some("ada@example.com"),
    email_verified: Some(true),
    name: Some("Ada Lovelace"),
};

/// The cookie has exactly the attributes that keep it from page scripts, other sites and plain HTTP.
fn assert_protected(cookie: Option<&str>, same_site: &str, seconds: u32) {
    let (pair, attributes) = cookie
        .and_then(|cookie| cookie.split_once(';'))
        .unwrap_or_default();
    // A cookie that is cleared has no value, and each other one has a value.
    assert_eq!(pair.ends_with('='), seconds == 0, "{same_site}");
    let mut attributes: Vec<_> = attributes.split(';').map(str::trim).collect();
    attributes.sort_unstable();
    let (max_age, same_site) = (
        format!("Max-Age={seconds}"),
        format!("SameSite={same_site}"),
    );
    assert_eq!(
        attributes,
        ["HttpOnly", &max_age, "Path=/", &same_site, "Secure"]
    );
}

#[tokio::test]
async fn container_a_person_signs_in() -> TestResult {
    let install = install("signs_in", "ada@example.com").await?;
    let mut browser = install.fixes.browser();
    let closed = browser.get(ME).await?;
    assert_eq!(
        (closed.status, error_code(&closed).as_str()),
        (401, "signed_out")
    );

    let start = browser
        .get("/sign-in?return_to=%2Fsettings%3Fx%3D1")
        .await?;
    assert_eq!(start.status, 303, "{start:?}");
    let asked: HashMap<_, _> = Url::parse(location(&start)?)?
        .query_pairs()
        .into_owned()
        .collect();
    assert_eq!(asked["scope"], "openid email profile");
    assert_eq!(
        asked["redirect_uri"],
        format!("{}/sign-in/callback", install.fixes.url)
    );
    assert_eq!(asked["code_challenge"].len(), 43, "as long as a SHA-256");
    assert_protected(start.cookie(SIGN_IN), "Lax", 600);

    let back = browser
        .get(&install.approve(&start, ADA, Token::Good)?)
        .await?;
    assert_eq!(
        (back.status, back.header("location")),
        (303, Some("/settings?x=1"))
    );
    assert_protected(back.cookie(SESSION), "Strict", 43200);
    assert_eq!(back.header("cache-control"), Some("no-store"));
    assert!(
        !browser.cookies.contains_key(SIGN_IN),
        "the sign-in cookie is cleared"
    );
    assert_eq!(install.provider.tokens_given(), 1);

    let me = browser.get(ME).await?;
    assert_eq!(me.status, 200, "{me:?}");
    assert_eq!(me.header("cache-control"), Some("no-store"));
    let person = me.json()?;
    assert!(person["id"].is_string(), "{person}");
    let expected = json!({"id": person["id"], "name": "Ada Lovelace", "email": "ada@example.com", "is_admin": true, "project_roles": []});
    assert_eq!(person, expected);

    let secret = &browser.cookies[SESSION];
    assert_eq!(URL_SAFE_NO_PAD.decode(secret)?.len(), 32, "256 bits");
    let hashes: Vec<Vec<u8>> = sqlx::query_scalar("SELECT token_hash FROM access.sessions")
        .fetch_all(&install.fixes.database)
        .await?;
    let hash = digest::digest(&digest::SHA256, secret.as_bytes());
    assert_eq!(hashes, [hash.as_ref()], "the database has only the SHA-256");
    let seconds = "SELECT extract(epoch FROM expires_at - created_at)::bigint FROM access.sessions";
    assert_eq!(install.fixes.number(seconds).await?, 12 * 60 * 60);

    sqlx::query("UPDATE access.people SET is_admin = false")
        .execute(&install.fixes.database)
        .await?;
    let me = browser.get(ME).await?.json()?;
    assert_eq!(me["is_admin"], false, "each request reads the role again");

    // The recovery of the README: no Admin is left, and the named person signs in again.
    let again = install.person_after_sign_in(ADA).await?;
    assert_eq!(again, expected, "the same person is Admin again");
    install.end(&[&browser]).await
}

#[tokio::test]
async fn container_another_site_changes_nothing() -> TestResult {
    let install = install("another_site", "ada@example.com").await?;
    let mut browser = install.fixes.browser();
    install.sign_in(&mut browser, ADA, Token::Good, "/").await?;
    assert_eq!(browser.get(ME).await?.status, 200);

    let own = install.fixes.url.clone();
    let other_name = own.replace("127.0.0.1", "localhost");
    let longer = format!("{own}.evil.example");
    let other_sites = [
        None,
        Some("null"),
        Some("https://evil.example"),
        Some(&*other_name),
        Some(&*longer),
    ];
    for origin in other_sites {
        let answer = browser.send("DELETE", CURRENT_SESSION, origin).await?;
        assert_eq!(
            (answer.status, error_code(&answer).as_str()),
            (403, "wrong_origin"),
            "{origin:?}"
        );
    }
    // The origin is checked first, so another site learns nothing about paths or sessions.
    let unknown = browser
        .send("POST", "/api/v1/unknown", Some("https://evil.example"))
        .await?;
    assert_eq!(
        (unknown.status, error_code(&unknown).as_str()),
        (403, "wrong_origin")
    );
    assert_eq!(install.fixes.number(SESSIONS).await?, 1);
    assert_eq!(
        browser.get(ME).await?.status,
        200,
        "the session still works"
    );

    let from_fixes = browser.send("DELETE", CURRENT_SESSION, Some(&own)).await?;
    assert_eq!(from_fixes.status, 204, "{from_fixes:?}");
    install.end(&[&browser]).await
}

#[tokio::test]
async fn container_a_session_answers_until_sign_out() -> TestResult {
    let install = install("sign_out", "ada@example.com").await?;
    let mut other = install.fixes.browser();
    install.sign_in(&mut other, ADA, Token::Good, "/").await?;
    let mut browser = install.fixes.browser();
    install.sign_in(&mut browser, ADA, Token::Good, "/").await?;
    assert_eq!(browser.get(ME).await?.status, 200);
    let copy = browser.cookies[SESSION].clone();
    let bytes = URL_SAFE_NO_PAD.decode(&copy)?;
    let other_bytes = URL_SAFE_NO_PAD.decode(&other.cookies[SESSION])?;
    let same = bytes.iter().zip(&other_bytes).filter(|(a, b)| a == b);
    // Random bytes are the same at 8 of the 32 places in less than one of 10^11 runs.
    assert!(same.count() < 8, "the whole secret is random");

    let own = install.fixes.url.clone();
    let out = browser.send("DELETE", CURRENT_SESSION, Some(&own)).await?;
    assert_eq!(out.status, 204, "{out:?}");
    assert_protected(out.cookie(SESSION), "Strict", 0);
    assert!(
        !browser.cookies.contains_key(SESSION),
        "the session cookie is cleared"
    );
    assert_eq!(install.fixes.number(SESSIONS).await?, 1);
    let me = other.get(ME).await?;
    assert_eq!(me.status, 200, "a sign-out ends only its own session");

    browser.cookies.insert(SESSION.to_owned(), copy);
    for (method, path) in [("GET", ME), ("DELETE", CURRENT_SESSION)] {
        let refused = browser.send(method, path, Some(&own)).await?;
        assert_eq!(
            (refused.status, error_code(&refused).as_str()),
            (401, "signed_out")
        );
    }
    install.person_after_sign_in(ADA).await?;
    let me = other.get(ME).await?;
    assert_eq!(me.status, 200, "a sign-in deletes only ended sessions");
    install.end(&[&browser, &other]).await
}

#[tokio::test]
async fn container_only_the_named_person_becomes_admin() -> TestResult {
    let install = install("first_admin", "Ada@Example.com").await?;
    let not_verified = Person {
        subject: "s-1",
        email_verified: Some(false),
        ..ADA
    };
    let silent_about_it = Person {
        subject: "s-2",
        email_verified: None,
        ..ADA
    };
    let grace = Person {
        subject: "s-3",
        email: Some("grace@example.com"),
        name: Some("Grace Hopper"),
        ..ADA
    };
    let subject_is_the_setting = Person {
        subject: "Ada@Example.com",
        ..grace
    };
    for person in [not_verified, silent_about_it, grace, subject_is_the_setting] {
        let me = install.person_after_sign_in(person).await?;
        assert_eq!(me["is_admin"], false, "{person:?}");
    }

    let named = Person {
        email: Some("ADA@example.com"),
        ..ADA
    };
    let first = install.person_after_sign_in(named).await?;
    assert_eq!(first["is_admin"], true, "{first}");

    let same_address_later = Person {
        subject: "s-4",
        ..ADA
    };
    let later = install.person_after_sign_in(same_address_later).await?;
    assert_eq!(
        later["is_admin"], false,
        "the setting gives nothing while an Admin exists"
    );

    let moved = Person {
        email: Some("ada@new.example"),
        name: Some("Ada King"),
        ..ADA
    };
    let again = install.person_after_sign_in(moved).await?;
    let expected = json!({"id": first["id"], "name": "Ada King", "email": "ada@new.example", "is_admin": true, "project_roles": []});
    assert_eq!(
        again, expected,
        "the subject is the person; name and address are only shown"
    );
    let of_the_issuer: i64 =
        sqlx::query_scalar("SELECT count(*) FROM access.people WHERE issuer = $1")
            .bind(install.provider.issuer())
            .fetch_one(&install.fixes.database)
            .await?;
    assert_eq!(of_the_issuer, 6, "a person is a subject of one issuer");
    assert_eq!(install.fixes.number(PEOPLE).await?, 6);
    assert_eq!(install.fixes.number(ADMINS).await?, 1);
    install.end(&[]).await
}

#[tokio::test]
async fn container_two_named_people_at_the_same_time_give_one_admin() -> TestResult {
    let install = install("admin_race", "ada@example.com").await?;
    let mut returns = Vec::new();
    for subject in ["s-1", "s-2", "s-3", "s-4"] {
        let mut browser = install.fixes.browser();
        let start = browser.get("/sign-in").await?;
        let person = Person { subject, ..ADA };
        returns.push((browser, install.approve(&start, person, Token::Good)?));
    }
    let [(a, to_a), (b, to_b), (c, to_c), (d, to_d)] = &mut returns[..] else {
        return Err("not four people".into());
    };
    // Nobody can save a session before all four wait, so the four sign-ins really overlap.
    let mut barrier = install.fixes.database.begin().await?;
    sqlx::query("LOCK TABLE access.sessions IN EXCLUSIVE MODE")
        .execute(&mut *barrier)
        .await?;
    let open_barrier = async {
        let waiting = "SELECT count(DISTINCT pid) FROM pg_locks WHERE NOT granted
             AND database = (SELECT oid FROM pg_database WHERE datname = current_database())";
        let all_wait = async {
            while install.fixes.number(waiting).await? < 4 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            TestResult::Ok(())
        };
        // NOTE: a sign-in waits only 1.5 s, so on a very slow machine this can fail, but never pass wrongly.
        let in_time = tokio::time::timeout(Duration::from_secs(20), all_wait).await;
        in_time.map_err(|_| "fewer than four sign-ins wait for the lock")??;
        Ok(barrier.commit().await?)
    };
    let answers = tokio::try_join!(
        a.get(to_a),
        b.get(to_b),
        c.get(to_c),
        d.get(to_d),
        open_barrier
    )?;
    for answer in [answers.0, answers.1, answers.2, answers.3] {
        assert_eq!(answer.header("location"), Some("/"), "{answer:?}");
    }
    assert_eq!(install.fixes.number(PEOPLE).await?, 4);
    assert_eq!(install.fixes.number(ADMINS).await?, 1);
    let browsers: Vec<_> = returns.iter().map(|(browser, _)| browser).collect();
    install.end(&browsers).await
}

#[tokio::test]
async fn container_a_subject_names_the_first_admin() -> TestResult {
    let install = install("admin_by_subject", "subject-of-ada").await?;
    let nameless = Person {
        email: None,
        email_verified: None,
        name: None,
        ..ADA
    };
    let other_case = Person {
        subject: "Subject-Of-Ada",
        ..nameless
    };
    let same_name = Person {
        subject: "s-1",
        name: Some("subject-of-ada"),
        ..nameless
    };
    let same_address = Person {
        subject: "s-2",
        email: Some("subject-of-ada"),
        ..ADA
    };
    for person in [other_case, same_name, same_address] {
        let me = install.person_after_sign_in(person).await?;
        assert_eq!(me["is_admin"], false, "{person:?}");
    }
    let me = install.person_after_sign_in(nameless).await?;
    let expected = json!({"id": me["id"], "name": "subject-of-ada", "email": null, "is_admin": true, "project_roles": []});
    assert_eq!(
        me, expected,
        "without a name and an address, the name is the subject"
    );
    install.end(&[]).await
}

#[tokio::test]
async fn container_an_ended_session_is_refused_and_a_new_one_returns_to_the_page() -> TestResult {
    let install = install("ended_session", "ada@example.com").await?;
    let mut browser = install.fixes.browser();
    install.sign_in(&mut browser, ADA, Token::Good, "/").await?;
    assert_eq!(browser.get(ME).await?.status, 200);

    let end = "UPDATE access.sessions SET expires_at = now() - interval '1 second'";
    let ended = sqlx::query(end).execute(&install.fixes.database).await?;
    assert_eq!(ended.rows_affected(), 1);
    let refused = browser.get(ME).await?;
    assert_eq!(
        (refused.status, error_code(&refused).as_str()),
        (401, "signed_out")
    );

    let page = "/projects?tab=people&team=a%2Bb#top";
    let back = install
        .sign_in(&mut browser, ADA, Token::Good, page)
        .await?;
    assert_eq!((back.status, back.header("location")), (303, Some(page)));
    assert_eq!(browser.get(ME).await?.status, 200);
    assert_eq!(
        install.fixes.number(SESSIONS).await?,
        1,
        "the ended session is deleted"
    );
    install.end(&[&browser]).await
}
