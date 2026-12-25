//! Who has access: the list of people, the role Admin and the sign-in settings, with the real program.

mod below_the_role;
#[path = "../contract/mod.rs"]
pub(crate) mod contract;
pub(crate) mod role_changes;

use serde_json::{Map, Value, json};
use url::form_urlencoded::byte_serialize;
use uuid::Uuid;

use crate::identity_provider::{CLIENT_ID, Person, Token};
use crate::running_fixes::{Answer, Browser};
use crate::{ADA, Install, ME, TestResult, error_code, install};

pub(crate) const PEOPLE_LIST: &str = "/api/v1/people";
const SETTINGS: &str = "/api/v1/sign-in-settings";
/// The issuer of people who signed in before the provider changed.
const EARLIER: &str = "https://earlier.example";

pub(crate) const GRACE: Person = Person {
    subject: "subject-of-grace",
    email: Some("grace@example.com"),
    email_verified: Some(true),
    name: Some("Grace Hopper"),
};
/// The person that `add_person` makes for the number 21.
const PERSON_21: Person = Person {
    subject: "subject-21",
    email: Some("person-21@example.com"),
    email_verified: None,
    name: Some("Person 21"),
};

/// A browser in which `person` signed in, and the ID that Fixes gave to the person.
pub(crate) async fn signed_in(install: &Install, person: Person) -> TestResult<(Browser, String)> {
    let mut browser = install.fixes.browser();
    install
        .sign_in(&mut browser, person, Token::Good, "/")
        .await?;
    let me = browser.get(ME).await?;
    assert_eq!(me.status, 200, "{me:?}");
    let id = me.json()?["id"].as_str().ok_or("no id")?.to_owned();
    Ok((browser, id))
}

/// Puts a person in the database who signed in at `issuer` at some time. Each fifth one has no address.
pub(crate) async fn add_person(
    install: &Install,
    issuer: &str,
    number: usize,
    is_admin: bool,
) -> TestResult<String> {
    let id = Uuid::now_v7();
    let email = (!number.is_multiple_of(5)).then(|| format!("person-{number}@example.com"));
    sqlx::query(
        "INSERT INTO access.people (id, issuer, subject, name, email, is_admin)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(issuer)
    .bind(format!("subject-{number}"))
    .bind(format!("Person {number}"))
    .bind(email)
    .bind(is_admin)
    .execute(&install.fixes.database)
    .await?;
    Ok(id.to_string())
}

/// Changes the role in the database, as an earlier change did.
pub(crate) async fn set_admin(install: &Install, person: &str, is_admin: bool) -> TestResult {
    let change = sqlx::query("UPDATE access.people SET is_admin = $2 WHERE id = $1::uuid")
        .bind(person)
        .bind(is_admin)
        .execute(&install.fixes.database);
    assert_eq!(change.await?.rows_affected(), 1);
    Ok(())
}

/// Each person with the role and the version of the row, which each write changes.
pub(crate) async fn people_rows(install: &Install) -> TestResult<Vec<(String, bool, String)>> {
    let rows = "SELECT id::text, is_admin, xmin::text FROM access.people ORDER BY id";
    Ok(sqlx::query_as(rows)
        .fetch_all(&install.fixes.database)
        .await?)
}

pub(crate) async fn admins(install: &Install) -> TestResult<Vec<String>> {
    let admins = "SELECT id::text FROM access.people WHERE is_admin ORDER BY id";
    Ok(sqlx::query_scalar(admins)
        .fetch_all(&install.fixes.database)
        .await?)
}

/// Asks Fixes to give or take the role Admin, as the page of the person in `browser` does.
pub(crate) async fn change_role(
    browser: &mut Browser,
    person: &str,
    is_admin: bool,
) -> TestResult<Answer> {
    let body = json!({ "is_admin": is_admin }).to_string();
    let path = format!("{PEOPLE_LIST}/{person}");
    browser.send_json("PATCH", &path, &body).await
}

/// The status and the code of an answer, which must have the error shape of the contract.
pub(crate) fn refusal(answer: &Answer) -> (u16, String) {
    let body = answer.json().unwrap_or_default();
    let has_the_shape =
        body["error"]["message"].is_string() && body["error"]["details"] == json!({});
    assert!(has_the_shape, "{answer:?}");
    (answer.status, error_code(answer))
}

/// Stops Fixes. Fails when its log has a secret of the test, or the name, address or subject of a person
/// in the database. `people` can also name somebody who is not in it.
pub(crate) async fn end(install: Install, browsers: &[&Browser], people: &[Person]) -> TestResult {
    let mut secrets = install.provider.secrets();
    for browser in browsers {
        secrets.extend(browser.cookie_values.iter().cloned());
    }
    for person in people {
        let words = [Some(person.subject), person.email, person.name];
        secrets.extend(words.into_iter().flatten().map(str::to_owned));
    }
    let words = "SELECT word FROM access.people, unnest(ARRAY[subject, name, email]) AS word
         WHERE word IS NOT NULL";
    let words: Vec<String> = sqlx::query_scalar(words)
        .fetch_all(&install.fixes.database)
        .await?;
    secrets.extend(words);
    install
        .fixes
        .stop_without_a_secret_in_the_log(&secrets)
        .await
}

fn people_of(page: &Value) -> &[Value] {
    page["people"].as_array().map_or(&[], Vec::as_slice)
}

/// Adds each later page of the list to `pages`, as Next page opens them.
async fn follow(browser: &mut Browser, pages: &mut Vec<Value>) -> TestResult {
    while let Some(cursor) = pages.last().and_then(|page| page["next_cursor"].as_str()) {
        assert!(pages.len() < 3, "the third page names one more page");
        let cursor: String = byte_serialize(cursor.as_bytes()).collect();
        let next = format!("{PEOPLE_LIST}?cursor={cursor}");
        let next = browser.get(&next).await?;
        assert_eq!(next.status, 200, "{next:?}");
        pages.push(next.json()?);
    }
    Ok(())
}

fn roles_and_ids(pages: &[Value]) -> Vec<(bool, String)> {
    let role_and_id = |person: &Value| {
        let id = person["id"].as_str().unwrap_or_default();
        (person["is_admin"] == true, id.to_owned())
    };
    pages.iter().flat_map(people_of).map(role_and_id).collect()
}

#[tokio::test]
async fn container_the_page_after_an_admin_has_the_other_admins_and_then_everybody_else()
-> TestResult {
    let install = install("many_admins", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let mut expected = vec![(true, ada_id)];
    // 45 Admins with Ada, so the first page ends with one of them. 50 people, so the last page is full.
    for number in 0..49_usize {
        let is_admin = !number.is_multiple_of(10);
        let id = add_person(&install, install.provider.issuer(), number, is_admin).await?;
        expected.push((is_admin, id));
    }
    expected.sort_by(|one, other| other.cmp(one));
    let first = ada.get(PEOPLE_LIST).await?;
    let mut pages = vec![first.json()?];
    follow(&mut ada, &mut pages).await?;
    assert_eq!(pages.len(), 2);
    assert_eq!(roles_and_ids(&pages), expected);
    end(install, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_an_admin_sees_each_person_and_the_sign_in_settings() -> TestResult {
    let install = install("people_list", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let (grace, grace_id) = signed_in(&install, GRACE).await?;
    let mut expected = vec![(true, ada_id.clone()), (false, grace_id)];
    for number in 0..52_usize {
        // Each fourth person is of an earlier provider, and the person 8 is an Admin of it.
        let is_earlier = number.is_multiple_of(4);
        let issuer = if is_earlier {
            EARLIER
        } else {
            install.provider.issuer()
        };
        let is_admin = [8, 21].contains(&number);
        let id = add_person(&install, issuer, number, is_admin).await?;
        expected.push((is_admin, id));
    }
    // Admins first, then the newest ID.
    expected.sort_by(|one, other| other.cmp(one));

    let first = ada.get(PEOPLE_LIST).await?;
    assert_eq!(first.status, 200, "{first:?}");
    assert_eq!(first.header("cache-control"), Some("no-store"));
    let mut pages: Vec<Value> = vec![first.json()?];
    // With a page that counts rows, this new person moves each later row, and one row comes twice.
    add_person(&install, install.provider.issuer(), 52, false).await?;
    follow(&mut ada, &mut pages).await?;
    let sizes: Vec<_> = pages.iter().map(|page| people_of(page).len()).collect();
    assert_eq!(sizes, [25, 25, 4]);
    for page in &pages {
        let mut fields: Vec<_> = page.as_object().into_iter().flat_map(Map::keys).collect();
        fields.sort_unstable();
        assert_eq!(fields, ["next_cursor", "people"], "{page}");
    }
    assert_eq!(pages[2]["next_cursor"], Value::Null);
    let listed: Vec<_> = pages.iter().flat_map(people_of).collect();
    assert_eq!(
        roles_and_ids(&pages),
        expected,
        "nobody is missing or there twice"
    );

    // The three Admins are the first rows: the two that the test added, then Ada.
    let ada_row =
        json!({"id": ada_id, "name": "Ada Lovelace", "email": "ada@example.com", "is_admin": true});
    assert_eq!(listed[2], &ada_row, "exactly the fields of a person");
    let earlier = listed.iter().find(|person| person["name"] == "Person 0");
    let earlier = earlier.ok_or("a person of an earlier provider is not in the list")?;
    let expected =
        json!({"id": earlier["id"], "name": "Person 0", "email": null, "is_admin": false});
    assert_eq!(*earlier, &expected);

    let cursor = pages[0]["next_cursor"].as_str().ok_or("no cursor")?;
    let half: String = cursor.chars().take(cursor.len() / 2).collect();
    let half: String = byte_serialize(half.as_bytes()).collect();
    for wrong in ["x", "not%20a%20cursor", &half] {
        let answer = ada.get(&format!("{PEOPLE_LIST}?cursor={wrong}")).await?;
        let expected = (400, "invalid_request".to_owned());
        assert_eq!(refusal(&answer), expected, "{wrong}");
    }

    let settings = ada.get(SETTINGS).await?;
    assert_eq!(settings.status, 200, "{settings:?}");
    assert_eq!(settings.header("cache-control"), Some("no-store"));
    let expected = json!({
        "issuer": install.provider.issuer(),
        "client_id": CLIENT_ID,
        "redirect_url": format!("{}/sign-in/callback", install.fixes.url),
        "first_admin": "ada@example.com",
    });
    let settings = settings.json()?;
    assert_eq!(settings, expected, "no other field, so no client secret");
    for path in [PEOPLE_LIST, SETTINGS] {
        let head = ada.send("HEAD", path, None).await?;
        assert_eq!((head.status, head.body.as_str()), (200, ""), "{path}");
    }
    end(install, &[&ada, &grace], &[ADA, GRACE, PERSON_21]).await
}
