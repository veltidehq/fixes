//! The start of a registration and the page with the form: what goes to GitHub, where it goes, and who can open it.

use aws_lc_rs::digest;
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use url::Url;
use uuid::Uuid;

use super::github::GitHub;
use super::{ORGANISATION, REGISTRATION_ROWS, REGISTRATIONS, RETURN_PATH};
use super::{end, form_address, read_form, start, started};
use crate::people_access::{GRACE, refusal, set_admin, signed_in};
use crate::running_fixes::Answer;
use crate::{ADA, TestResult, install};

/// The page may post to exactly this origin, and it can load nothing but its own style.
fn assert_policy(page: &Answer, origin: &str) -> TestResult {
    let styles: Vec<_> = page.body.split("<style>").skip(1).collect();
    let [style] = styles[..] else {
        return Err(format!("not one style: {page:?}").into());
    };
    let style = style.split("</style>").next().unwrap_or("");
    let hash = STANDARD.encode(digest::digest(&digest::SHA256, style.as_bytes()));
    let policy = format!(
        "default-src 'none'; style-src 'sha256-{hash}'; form-action {origin}; base-uri 'none'; frame-ancestors 'none'"
    );
    assert_eq!(page.headers("content-security-policy"), [policy]);
    Ok(())
}

/// The address at GitHub without the `state`, and the `state`.
fn split_state(action: &str) -> TestResult<(String, String)> {
    let (address, state) = action.split_once("?state=").ok_or("no state")?;
    Ok((address.to_owned(), state.to_owned()))
}

#[tokio::test]
async fn container_the_form_gives_github_the_filled_in_app() -> TestResult {
    let install = install("github_form", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let own = install.fixes.url.clone();

    let answer = start(&mut ada, "https://github.com", Some(ORGANISATION)).await?;
    assert_eq!(answer.status, 201, "{answer:?}");
    assert_eq!(answer.header("cache-control"), Some("no-store"));
    let page = ada.get(&form_address(&answer)?).await?;
    let form = read_form(&page)?;
    let (action, state) = split_state(&form.action)?;
    let expected = format!("https://github.com/organizations/{ORGANISATION}/settings/apps/new");
    assert_eq!(action, expected);
    let bytes = URL_SAFE_NO_PAD.decode(state)?;
    assert_eq!(bytes.len(), 32, "256 bits");
    assert_eq!(form.button, "Continue to github.com");

    let mut manifest = form.manifest;
    if let Some(events) = manifest["default_events"].as_array_mut() {
        events.sort_by_key(Value::to_string);
    }
    let expected = json!({
        "name": format!("Fixes {ORGANISATION}"),
        "url": own,
        "hook_attributes": {"url": format!("{own}/webhooks/github")},
        "redirect_url": format!("{own}{RETURN_PATH}"),
        "setup_url": format!("{own}/settings/github"),
        "public": false,
        "default_permissions": {
            "contents": "write",
            "issues": "write",
            "metadata": "read",
            "pull_requests": "write",
        },
        "default_events": ["issue_comment", "issues", "pull_request", "release"],
    });
    assert_eq!(manifest, expected);

    assert_policy(&page, "https://github.com")?;
    for (name, expected) in [
        ("content-type", "text/html; charset=utf-8"),
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "same-origin"),
    ] {
        assert_eq!(page.headers(name), [expected], "{name}");
    }
    assert!(page.body.contains("<html lang=\"en\""), "{page:?}");
    assert!(page.body.contains("<title>"), "{page:?}");
    let first_step = "Sign in to github.com first.";
    assert!(page.body.contains(first_step), "{page:?}");
    // Only this page can post to another site.
    for path in ["/", "/settings/github", "/api/v1/people/me"] {
        let other = ada.get(path).await?;
        let policy = other.headers("content-security-policy");
        assert_eq!(policy, ["frame-ancestors 'none'"], "{path}");
    }

    // For a person, the page of GitHub is another one, and each registration has a `state` of its own.
    let answer = start(&mut ada, "https://github.com", None).await?;
    let form = read_form(&ada.get(&form_address(&answer)?).await?)?;
    let (action, other_state) = split_state(&form.action)?;
    assert_eq!(action, "https://github.com/settings/apps/new");
    let other_bytes = URL_SAFE_NO_PAD.decode(other_state)?;
    let same = bytes.iter().zip(&other_bytes).filter(|(a, b)| a == b);
    assert!(same.count() < 8, "the whole `state` is random");
    // GitHub refuses a name with more than 34 signs.
    let long = "a".repeat(39);
    let answer = start(&mut ada, "https://github.com", Some(&long)).await?;
    let form = read_form(&ada.get(&form_address(&answer)?).await?)?;
    let name = form.manifest["name"].as_str().ok_or("no name")?;
    assert!(name.starts_with("Fixes a") && name.len() <= 34, "{name}");
    crate::people_access::end(install, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_the_form_goes_only_to_a_permitted_address() -> TestResult {
    let install = install("github_address", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    for address in [
        "http://github.com",
        "http://github.example",
        "http://10.0.0.1",
        "http://127.0.0.1.example",
        "ftp://github.example",
        "github.com",
        "https://github.example/acme",
        "https://ada@github.example",
        "https://:hidden@github.example",
        "https://github.example?x=1",
        "https://github.example#x",
        "https://www.github.com",
        "https://api.github.com",
        "https://acme.ghe.com",
    ] {
        let answer = start(&mut ada, address, None).await?;
        let expected = (400, "address_not_permitted".to_owned());
        assert_eq!(refusal(&answer), expected, "{address}");
    }
    for body in [
        "{",
        "{}",
        r#"{"organization": "acme"}"#,
        r#"{"address": ""}"#,
        r#"{"address": "  "}"#,
        r#"{"address": 5}"#,
        r#"{"address": "https://github.com", "organization": ""}"#,
        r#"{"address": "https://github.com", "organization": "acme corp"}"#,
        r#"{"address": "https://github.com", "organization": "acme/../other"}"#,
        r#"{"address": "https://github.com", "organization": "acme?x"}"#,
        r#"{"address": "https://github.com", "organization": "acme%2Fx"}"#,
        r#"{"address": "https://github.com", "organization": "\"><b>"}"#,
        r#"{"address": "https://github.com", "organisation": "acme"}"#,
    ] {
        let answer = ada.send_json("POST", REGISTRATIONS, body).await?;
        let expected = (400, "invalid_request".to_owned());
        assert_eq!(refusal(&answer), expected, "{body}");
    }
    assert_eq!(install.fixes.number(REGISTRATION_ROWS).await?, 0);

    // Spaces and a `/` at the end go away. The policy names the same origin as the form.
    for (address, origin, host) in [
        ("  https://github.com/ ", "https://github.com", "github.com"),
        (
            "https://github.example:8443/",
            "https://github.example:8443",
            "github.example:8443",
        ),
        (
            "http://localhost:3000",
            "http://localhost:3000",
            "localhost:3000",
        ),
    ] {
        let answer = start(&mut ada, address, Some("acme_1-x")).await?;
        assert_eq!(answer.status, 201, "{address}: {answer:?}");
        let page = ada.get(&form_address(&answer)?).await?;
        let form = read_form(&page)?;
        let (action, _) = split_state(&form.action)?;
        let expected = format!("{origin}/organizations/acme_1-x/settings/apps/new");
        assert_eq!(action, expected, "{address}");
        assert_eq!(Url::parse(&action)?.origin().ascii_serialization(), origin);
        assert_eq!(form.button, format!("Continue to {host}"));
        assert_policy(&page, origin)?;
    }
    crate::people_access::end(install, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_a_form_is_only_for_the_person_who_started_it_and_for_one_hour() -> TestResult {
    let install = install("github_form_owner", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    set_admin(&install, &grace_id, true).await?;
    let github = GitHub::start().await?;
    let not_found = (404, "not_found".to_owned());

    let address = started(&mut ada, &github.address()).await?;
    assert_eq!(ada.get(&address).await?.status, 200);
    let of_another_person = grace.get(&address).await?;
    assert_eq!(refusal(&of_another_person), not_found);
    let unknown = format!("{REGISTRATIONS}/{}/form", Uuid::now_v7());
    assert_eq!(refusal(&ada.get(&unknown).await?), not_found);

    // 59 minutes are good, and 61 minutes are not.
    for (minutes, rows, status) in [("59 minutes", 1, 200), ("61 minutes", 2, 404)] {
        let age = "UPDATE github.registrations SET created_at = now() - $1::text::interval";
        let aged = sqlx::query(age)
            .bind(minutes)
            .execute(&install.fixes.database)
            .await?;
        assert_eq!(aged.rows_affected(), rows);
        // The start of another Admin ends no registration that is still good.
        if status == 200 {
            started(&mut grace, &github.address()).await?;
        }
        assert_eq!(ada.get(&address).await?.status, status, "{minutes}");
    }
    // The next start removes the old ones.
    let later = started(&mut ada, &github.address()).await?;
    assert_ne!(address, later);
    assert_eq!(install.fixes.number(REGISTRATION_ROWS).await?, 1);
    assert_eq!(ada.get(&later).await?.status, 200);
    assert!(github.received().is_empty(), "Fixes asked GitHub");
    end(install, &github, &[&ada, &grace], &[ADA, GRACE]).await
}
