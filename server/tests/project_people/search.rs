//! The people whom an Admin can add to a Project: a search by name and address, without the people who have a role there.

use serde_json::Value;
use url::form_urlencoded::Serializer;
use uuid::Uuid;

use super::{MAINTAINER, VIEWER, add_project, changed, person, rows_of};
use crate::install_with_sign_in::install_on;
use crate::people_access::{GRACE, PEOPLE_LIST, add_person, end, signed_in};
use crate::running_fixes::{Browser, Database};
use crate::{ADA, Install, TestResult, install};

/// A person of the configured provider with this name and address.
async fn named(install: &Install, name: &str, email: Option<&str>) -> TestResult<String> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO access.people (id, issuer, subject, name, email) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(install.provider.issuer())
    .bind(id.to_string())
    .bind(name)
    .bind(email)
    .execute(&install.fixes.database)
    .await?;
    Ok(id.to_string())
}

async fn page(browser: &mut Browser, query: &[(&str, &str)]) -> TestResult<Value> {
    let query = Serializer::new(String::new()).extend_pairs(query).finish();
    let answer = browser.get(&format!("{PEOPLE_LIST}?{query}")).await?;
    assert_eq!(answer.status, 200, "{query}: {answer:?}");
    answer.json()
}

fn names(page: &Value) -> Vec<&str> {
    let names = rows_of(page).iter().filter_map(|one| one["name"].as_str());
    names.collect()
}

#[tokio::test]
async fn container_a_search_finds_a_part_of_the_name_or_the_address() -> TestResult {
    let install = install("people_search", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    for (name, email) in [
        ("Zoë Öst", Some("zo@example.com")),
        ("Kim Possible", Some("Kim.Last@Example.com")),
        ("100% Sure", None),
        ("snake_case", None),
        (r"back\slash", None),
    ] {
        named(&install, name, email).await?;
    }
    for (search, expected) in [
        ("ZOË", &["Zoë Öst"][..]),
        ("öst", &["Zoë Öst"]),
        ("ë Ö", &["Zoë Öst"]),
        ("kim", &["Kim Possible"]),
        ("LAST@example", &["Kim Possible"]),
        ("lovelace", &["Ada Lovelace"]),
        // Admins first, then the newest person.
        ("@example.com", &["Ada Lovelace", "Kim Possible", "Zoë Öst"]),
        // Only signs, also where PostgreSQL has a rule for them.
        ("%", &["100% Sure"]),
        ("_", &["snake_case"]),
        (r"\", &[r"back\slash"]),
        ("a%e", &[]),
        ("k_m", &[]),
        ("nobody", &[]),
        ("'", &[]),
    ] {
        let found = page(&mut ada, &[("search", search)]).await?;
        assert_eq!(names(&found), expected, "{search}");
        assert_eq!(found["next_cursor"], Value::Null, "{search}");
    }
    end(install, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_only_people_without_a_role_in_the_project_can_be_added() -> TestResult {
    let install = install("people_to_add", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (grace, grace_id) = signed_in(&install, GRACE).await?;
    let billing = add_project(&install, "Billing").await?;
    let ledger = add_project(&install, "Ledger").await?;
    let viewer = person(&install, 1).await?;
    // This person cannot sign in again, and is still in the list of the panel Access.
    add_person(&install, "https://earlier.example", 2, false).await?;
    changed(&mut ada, &billing, &grace_id, MAINTAINER).await?;
    changed(&mut ada, &billing, &viewer, VIEWER).await?;

    let all = page(&mut ada, &[]).await?;
    let everybody = ["Ada Lovelace", "Person 2", "Person 1", "Grace Hopper"];
    assert_eq!(names(&all), everybody);
    let of = |project| ("without_role_in", project);
    let for_billing = page(&mut ada, &[of(&*billing)]).await?;
    assert_eq!(names(&for_billing), ["Ada Lovelace"]);
    // A role in another Project does not count.
    let for_ledger = page(&mut ada, &[of(&*ledger)]).await?;
    let expected = ["Ada Lovelace", "Person 1", "Grace Hopper"];
    assert_eq!(names(&for_ledger), expected);
    for (project, expected) in [(&ledger, &["Grace Hopper"][..]), (&billing, &[])] {
        let query = [of(&**project), ("search", "grace")];
        assert_eq!(names(&page(&mut ada, &query).await?), expected);
    }
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}

/// An operator chooses the locale of the database. With C, PostgreSQL knows only the small letters of ASCII.
#[tokio::test]
async fn container_the_locale_of_the_database_does_not_change_the_search() -> TestResult {
    let made = Database::create_with_locale_c("people_search_c").await?;
    let install = install_on(made, "ada@example.com").await?;
    let small: String = sqlx::query_scalar("SELECT lower('И')")
        .fetch_one(&install.fixes.database)
        .await?;
    assert_eq!(small, "И", "this database has another locale");
    let (mut ada, _) = signed_in(&install, ADA).await?;
    named(&install, "Иван Öst", Some("Émile@example.com")).await?;
    for search in ["иван", "ИВАН", "öST", "émile"] {
        let found = page(&mut ada, &[("search", search)]).await?;
        assert_eq!(names(&found), ["Иван Öst"], "{search}");
    }
    end(install, &[&ada], &[ADA]).await
}

/// The next page keeps both filters, and neither of them makes a page shorter.
#[tokio::test]
async fn container_the_search_has_pages_of_25_people_who_match() -> TestResult {
    let install = install("people_search_pages", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let billing = add_project(&install, "Billing").await?;
    let mut expected = Vec::new();
    for number in 0..27_usize {
        expected.push(named(&install, &format!("Matching {number}"), None).await?);
        named(&install, "Another person", None).await?;
        let has_a_role = named(&install, "Match with a role", None).await?;
        changed(&mut ada, &billing, &has_a_role, VIEWER).await?;
    }
    expected.reverse();
    let filter = [("search", "match"), ("without_role_in", &*billing)];
    let first = page(&mut ada, &filter).await?;
    let cursor = first["next_cursor"].as_str().ok_or("no cursor")?;
    let second = [&filter[..], &[("cursor", cursor)]].concat();
    let second = page(&mut ada, &second).await?;
    assert_eq!(second["next_cursor"], Value::Null);
    assert_eq!((names(&first).len(), names(&second).len()), (25, 2));
    let found = rows_of(&first).iter().chain(rows_of(&second));
    let found: Vec<_> = found.filter_map(|one| one["id"].as_str()).collect();
    assert_eq!(found, expected);
    end(install, &[&ada], &[ADA]).await
}
