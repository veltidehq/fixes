//! Giving and taking the role Admin: the next request, the last Admin, two changes at the same time, wrong input.

use std::time::{Duration, Instant};

use serde_json::json;
use uuid::Uuid;

use super::{EARLIER, GRACE, PEOPLE_LIST, PERSON_21, SETTINGS};
use super::{add_person, admins, change_role, end, people_rows, refusal, set_admin, signed_in};
use crate::identity_provider::Token;
use crate::running_fixes::Answer;
use crate::{ADA, ADMINS, Install, ME, SESSIONS, TestResult, error_code, failure, install};

/// The requests that wait for a lock in the database of the test.
const WAITING: &str = "SELECT count(DISTINCT pid) FROM pg_locks WHERE NOT granted
     AND database = (SELECT oid FROM pg_database WHERE datname = current_database())";

fn forbidden() -> (u16, String) {
    (403, "forbidden".to_owned())
}

fn last_admin() -> (u16, String) {
    (409, "last_admin".to_owned())
}

#[tokio::test]
async fn container_a_removed_admin_is_refused_at_the_next_request() -> TestResult {
    let install = install("role_next_request", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    // Grace got the role after her sign-in, so her session is from before it too.
    set_admin(&install, &grace_id, true).await?;

    let removed = change_role(&mut grace, &ada_id, false).await?;
    assert_eq!(removed.status, 200, "{removed:?}");
    let ada_row = json!({"id": ada_id, "name": "Ada Lovelace", "email": "ada@example.com", "is_admin": false});
    assert_eq!(removed.json()?, ada_row);
    assert_eq!(removed.header("cache-control"), Some("no-store"));
    for path in [PEOPLE_LIST, SETTINGS] {
        let refused = ada.get(path).await?;
        assert_eq!(refusal(&refused), forbidden(), "{path}");
    }
    let refused = change_role(&mut ada, &grace_id, false).await?;
    assert_eq!(refusal(&refused), forbidden());
    let refused = change_role(&mut ada, &ada_id, true).await?;
    assert_eq!(
        refusal(&refused),
        forbidden(),
        "nobody gives the role to oneself"
    );
    assert_eq!(admins(&install).await?, std::slice::from_ref(&grace_id));
    // A removed role ends no session.
    let me = ada.get(ME).await?;
    let mut ada_herself = ada_row;
    ada_herself["project_roles"] = json!([]);
    assert_eq!(me.json()?, ada_herself, "{me:?}");
    assert_eq!(install.fixes.number(SESSIONS).await?, 2);

    let given = change_role(&mut grace, &ada_id, true).await?;
    assert_eq!(given.status, 200, "{given:?}");
    assert_eq!(given.json()?["is_admin"], true);
    let list = ada.get(PEOPLE_LIST).await?;
    assert_eq!(list.status, 200, "the role is back at the next request");

    // A change to the value that the person already has writes nothing.
    let without_role = add_person(&install, install.provider.issuer(), 1, false).await?;
    let before = people_rows(&install).await?;
    for (person, is_admin) in [(&ada_id, true), (&grace_id, true), (&without_role, false)] {
        let same = change_role(&mut grace, person, is_admin).await?;
        assert_eq!(same.status, 200, "{same:?}");
        let expected = (json!(person), json!(is_admin));
        let body = same.json()?;
        assert_eq!((body["id"].clone(), body["is_admin"].clone()), expected);
    }
    assert_eq!(people_rows(&install).await?, before);
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}

#[tokio::test]
async fn container_the_last_admin_stays_admin() -> TestResult {
    let install = install("last_admin", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;

    let before = people_rows(&install).await?;
    let own = change_role(&mut ada, &ada_id, false).await?;
    assert_eq!(refusal(&own), last_admin(), "the only Admin");
    assert_eq!(people_rows(&install).await?, before);

    // An Admin of an earlier provider cannot sign in again, so that person does not count.
    let earlier = add_person(&install, EARLIER, 1, true).await?;
    let before = people_rows(&install).await?;
    let own = change_role(&mut ada, &ada_id, false).await?;
    assert_eq!(
        refusal(&own),
        last_admin(),
        "the other Admin is of an earlier provider"
    );
    assert_eq!(people_rows(&install).await?, before);
    let taken = change_role(&mut ada, &earlier, false).await?;
    assert_eq!(
        taken.status, 200,
        "Ada stays, so this change leaves an Admin"
    );

    // An Admin can take the own role away when another Admin of this provider stays.
    set_admin(&install, &grace_id, true).await?;
    let own = change_role(&mut ada, &ada_id, false).await?;
    assert_eq!(own.status, 200, "{own:?}");
    assert_eq!(own.json()?["is_admin"], false);
    assert_eq!(admins(&install).await?, std::slice::from_ref(&grace_id));

    // Another person as the last Admin: the one who asks has a session from before the provider changed.
    let move_ada = "UPDATE access.people SET is_admin = true, issuer = $2 WHERE id = $1::uuid";
    let moved = sqlx::query(move_ada).bind(&ada_id).bind(EARLIER);
    let moved = moved.execute(&install.fixes.database).await?;
    assert_eq!(moved.rows_affected(), 1);
    let before = people_rows(&install).await?;
    let other = change_role(&mut ada, &grace_id, false).await?;
    assert_eq!(
        refusal(&other),
        last_admin(),
        "the last Admin of this provider"
    );
    let own = change_role(&mut grace, &grace_id, false).await?;
    assert_eq!(refusal(&own), last_admin());
    assert_eq!(people_rows(&install).await?, before);
    assert_eq!(install.fixes.number(ADMINS).await?, 2);

    // The only Admin is of an earlier provider: without that person, nobody could give the role.
    set_admin(&install, &grace_id, false).await?;
    let before = people_rows(&install).await?;
    let own = change_role(&mut ada, &ada_id, false).await?;
    assert_eq!(refusal(&own), last_admin(), "the only Admin of all");
    assert_eq!(people_rows(&install).await?, before);
    // The rule is only for a role that goes away, so this Admin can still name another one.
    let given = change_role(&mut ada, &grace_id, true).await?;
    assert_eq!(given.status, 200, "{given:?}");
    assert_eq!(install.fixes.number(ADMINS).await?, 2);
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}

/// Waits until the number of requests that wait for a lock is as `is_expected` says.
pub(crate) async fn until_waiting(
    install: &Install,
    is_expected: impl Fn(i64) -> bool,
) -> TestResult {
    let as_expected = async {
        while !is_expected(install.fixes.number(WAITING).await?) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        TestResult::Ok(())
    };
    // NOTE: a request waits only 1.5 s, so on a very slow machine this can fail, but never pass wrongly.
    let in_time = tokio::time::timeout(Duration::from_secs(20), as_expected).await;
    in_time.map_err(|_| "the number of requests that wait for a lock is wrong for 20 s")?
}

/// Runs both changes so that they overlap: nobody gets the lock of the people before both wait.
pub(crate) async fn at_the_same_time(
    install: &Install,
    one: impl Future<Output = TestResult<Answer>>,
    other: impl Future<Output = TestResult<Answer>>,
) -> TestResult<[(u16, String); 2]> {
    let mut barrier = install.fixes.database.begin().await?;
    sqlx::query("LOCK TABLE access.people IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *barrier)
        .await?;
    let open_barrier = async {
        until_waiting(install, |requests| requests >= 2).await?;
        Ok(barrier.commit().await?)
    };
    let (one, other, ()) = tokio::try_join!(one, other, open_barrier)?;
    let mut outcomes = [one, other].map(|answer| {
        let is_done = answer.status == 200;
        let code = if is_done {
            String::new()
        } else {
            error_code(&answer)
        };
        (answer.status, code)
    });
    outcomes.sort_unstable();
    Ok(outcomes)
}

#[tokio::test]
async fn container_two_admins_at_the_same_time_leave_one() -> TestResult {
    let install = install("role_race", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    let done = (200, String::new());
    // Each removes the other. Then each takes the own role away.
    for (for_ada, for_grace, second) in [
        (&grace_id, &ada_id, forbidden()),
        (&ada_id, &grace_id, last_admin()),
    ] {
        set_admin(&install, &ada_id, true).await?;
        set_admin(&install, &grace_id, true).await?;
        let by_ada = change_role(&mut ada, for_ada, false);
        let by_grace = change_role(&mut grace, for_grace, false);
        let outcomes = at_the_same_time(&install, by_ada, by_grace).await?;
        assert_eq!(outcomes, [done.clone(), second]);
        assert_eq!(install.fixes.number(ADMINS).await?, 1);
    }
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}

#[tokio::test]
async fn container_a_role_that_goes_away_during_the_wait_hides_who_exists() -> TestResult {
    let install = install("role_gone", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let mut other = install.fixes.database.begin().await?;
    sqlx::query("LOCK TABLE access.people IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *other)
        .await?;
    let nobody = Uuid::now_v7().to_string();
    let take_the_role = async {
        until_waiting(&install, |requests| requests >= 1).await?;
        let taken = sqlx::query("UPDATE access.people SET is_admin = false WHERE id = $1::uuid")
            .bind(&ada_id)
            .execute(&mut *other);
        assert_eq!(taken.await?.rows_affected(), 1);
        Ok(other.commit().await?)
    };
    let change = change_role(&mut ada, &nobody, true);
    let (answer, ()) = tokio::try_join!(change, take_the_role)?;
    assert_eq!(refusal(&answer), forbidden());
    end(install, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_a_change_checks_the_address_the_input_and_then_the_person() -> TestResult {
    let install = install("role_input", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let (grace, grace_id) = signed_in(&install, GRACE).await?;
    let own = install.fixes.url.clone();
    let of_grace = format!("{PEOPLE_LIST}/{grace_id}");
    let of_nobody = format!("{PEOPLE_LIST}/{}", Uuid::now_v7());
    let json = "application/json";
    let good = Some((json, r#"{"is_admin": true}"#));
    let before = people_rows(&install).await?;

    let wrong = [
        None,
        Some((json, "")),
        Some((json, "is_admin=true")),
        Some((json, r#"{"is_admin": true"#)),
        Some((json, "{}")),
        Some((json, "true")),
        Some((json, r#"{"is_admin": "true"}"#)),
        Some((json, r#"{"is_admin": 1}"#)),
        Some((json, r#"{"is_admin": null}"#)),
        Some((json, r#"{"is_admin": true, "name": "Mallory"}"#)),
        Some((json, r#"[{"is_admin": true}]"#)),
        Some((json, "[true]")),
        Some(("text/plain", r#"{"is_admin": true}"#)),
        Some(("", r#"{"is_admin": true}"#)),
        Some(("application/x-www-form-urlencoded", "is_admin=true")),
    ];
    for content in wrong {
        // The input comes before the person, so the answer does not say whether the person exists.
        for path in [&of_grace, &of_nobody] {
            let answer = ada.send_body("PATCH", path, Some(&own), content).await?;
            let expected = (400, "invalid_request".to_owned());
            assert_eq!(refusal(&answer), expected, "{content:?} {path}");
        }
    }
    for person in [&of_nobody[PEOPLE_LIST.len() + 1..], "not-a-uuid", "0"] {
        for is_admin in [true, false] {
            let answer = change_role(&mut ada, person, is_admin).await?;
            assert_eq!(refusal(&answer), (404, "not_found".to_owned()), "{person}");
        }
    }
    // `/people/me` is an address of its own, and the address of a person has only the change.
    for (method, path) in [
        ("PATCH", ME),
        ("GET", &*of_grace),
        ("PUT", &*of_grace),
        ("DELETE", &*of_grace),
        ("POST", PEOPLE_LIST),
        ("PATCH", SETTINGS),
    ] {
        let answer = ada.send_body(method, path, Some(&own), good).await?;
        let expected = (405, "method_not_allowed".to_owned());
        assert_eq!(refusal(&answer), expected, "{method} {path}");
    }
    for origin in [None, Some("null"), Some("https://evil.example")] {
        let answer = ada.send_body("PATCH", &of_grace, origin, good).await?;
        let expected = (403, "wrong_origin".to_owned());
        assert_eq!(refusal(&answer), expected, "{origin:?}");
    }
    let mut nobody = install.fixes.browser();
    let answer = change_role(&mut nobody, &grace_id, true).await?;
    assert_eq!(refusal(&answer), (401, "signed_out".to_owned()));
    assert_eq!(people_rows(&install).await?, before);

    // The same request with nothing wrong passes, so each refusal had its own cause.
    let given = ada.send_body("PATCH", &of_grace, Some(&own), good).await?;
    assert_eq!(given.status, 200, "{given:?}");
    assert_eq!(admins(&install).await?, [ada_id, grace_id]);
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}

#[tokio::test]
async fn container_a_change_that_gets_no_lock_in_time_changes_nothing() -> TestResult {
    let install = install("role_wait", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (grace, grace_id) = signed_in(&install, GRACE).await?;
    let before = people_rows(&install).await?;
    let mut other = install.fixes.database.begin().await?;
    sqlx::query("LOCK TABLE access.people IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *other)
        .await?;
    let start = Instant::now();
    let answer = change_role(&mut ada, &grace_id, true).await?;
    assert_eq!(refusal(&answer), (503, "not_ready".to_owned()));
    // The page waits 5 s before it says that Fixes gave no answer.
    assert!(start.elapsed() < Duration::from_secs(5));
    // PostgreSQL gave up too. If it did not, each new try would keep one more connection.
    until_waiting(&install, |requests| requests == 0).await?;
    other.commit().await?;

    // The next change waits for the end of the first one, which must not write anything late.
    let same = change_role(&mut ada, &grace_id, false).await?;
    assert_eq!(same.status, 200, "{same:?}");
    assert_eq!(people_rows(&install).await?, before);
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}

#[tokio::test]
async fn container_a_sign_in_that_gets_no_lock_in_time_keeps_no_connection() -> TestResult {
    let install = install("sign_in_wait", "ada@example.com").await?;
    let mut other = install.fixes.database.begin().await?;
    sqlx::query("LOCK TABLE access.people IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *other)
        .await?;
    // Only the first one is named in FIXES_FIRST_ADMIN and asks for the lock itself.
    let mut browsers = Vec::new();
    for person in [ADA, PERSON_21] {
        let mut browser = install.fixes.browser();
        let back = install
            .sign_in(&mut browser, person, Token::Good, "/")
            .await?;
        assert_eq!(failure(&back)?, ("server".to_owned(), "/".to_owned()));
        until_waiting(&install, |requests| requests == 0).await?;
        browsers.push(browser);
    }
    other.commit().await?;
    assert_eq!(install.fixes.number(SESSIONS).await?, 0);
    assert!(people_rows(&install).await?.is_empty());
    let browsers: Vec<_> = browsers.iter().collect();
    end(install, &browsers, &[ADA, PERSON_21]).await
}
