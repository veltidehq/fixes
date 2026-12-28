//! What the Admin may enter, and the page that posts to GitHub.

use aws_lc_rs::digest;
use axum::body::to_bytes;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use super::*;
// NOTE: by its name, because this module has the same one.
use crate::github::form;

const FIXES: &str = "https://fixes.example";

fn registration(address: &str, organisation: Option<&str>) -> Registration {
    Registration {
        id: Uuid::now_v7(),
        state: "the-state_1".to_owned(),
        address: address.to_owned(),
        organisation: organisation.map(str::to_owned),
    }
}

#[test]
fn an_address_is_the_root_of_a_github_server_and_has_one_api() {
    for (entered, address, api) in [
        (
            " https://github.com/ ",
            "https://github.com",
            "https://api.github.com",
        ),
        (
            "https://GitHub.com:443",
            "https://github.com",
            "https://api.github.com",
        ),
        (
            "https://git.example//",
            "https://git.example",
            "https://git.example/api/v3",
        ),
        (
            "https://git.example:8443",
            "https://git.example:8443",
            "https://git.example:8443/api/v3",
        ),
        (
            "http://127.0.0.1:3000",
            "http://127.0.0.1:3000",
            "http://127.0.0.1:3000/api/v3",
        ),
        // Another server, whose name only ends in the same way.
        (
            "https://notgithub.com",
            "https://notgithub.com",
            "https://notgithub.com/api/v3",
        ),
    ] {
        let start = Start::read(fields(&json!({"address": entered}))).unwrap();
        assert_eq!(start.address, address, "{entered}");
        assert_eq!(base(&start.address), api, "{entered}");
    }
    for entered in [
        "https://github.com.",
        "https://api.github.com.",
        "https://API.GitHub.com",
        "https://acme.ghe.com",
        "http://github.com",
        "https://git.example/acme",
        "https://git.example?",
        "https://git.example#",
        "https://ada@git.example",
        // The page policy cannot name these, so the browser would stop the form.
        "http://[::1]:3000",
        "https://[2001:db8::1]",
        "https://git;x.example",
        "https://git_hub.example",
        "https://git,x.example",
        "file:///etc",
        "/",
    ] {
        let refused = Start::read(fields(&json!({"address": entered}))).unwrap_err();
        assert!(matches!(refused, Error::AddressNotPermitted), "{entered}");
    }
}

#[test]
fn a_start_that_fixes_cannot_read_is_refused() {
    let good = "https://git.example";
    for body in [
        json!({}),
        json!({"address": " "}),
        json!({"address": "https://git.\nexample"}),
        json!({"address": format!("https://{}", "a".repeat(2_000))}),
        json!({"address": good, "organization": " "}),
        json!({"address": good, "organization": "a/b"}),
        json!({"address": good, "organization": "\u{e9}"}),
        json!({"address": good, "organization": "a".repeat(101)}),
        json!({"address": good, "state": "x"}),
    ] {
        let refused = Start::read(fields(&body)).unwrap_err();
        assert!(matches!(refused, Error::InvalidRequest), "{body}");
    }
}

#[test]
fn the_manifest_asks_for_the_rights_and_events_of_version_1() {
    let expected = json!({
        "name": "Fixes acme",
        "url": FIXES,
        "hook_attributes": {"url": "https://fixes.example/webhooks/github"},
        "redirect_url": "https://fixes.example/settings/github/registered",
        "setup_url": "https://fixes.example/settings/github",
        "public": false,
        "default_permissions": rights(),
        "default_events": ["issues", "issue_comment", "pull_request", "release"],
    });
    let of_acme = registration("https://github.com", Some("acme"));
    assert_eq!(manifest(&of_acme, FIXES), expected);
    let name = |organisation: Option<&str>| {
        let manifest = manifest(&registration("https://github.com", organisation), FIXES);
        manifest["name"].as_str().unwrap().to_owned()
    };
    assert_eq!(name(None), "Fixes");
    // GitHub refuses a name with more than 34 signs.
    assert_eq!(
        name(Some(&"a".repeat(28))),
        format!("Fixes {}", "a".repeat(28))
    );
    assert_eq!(
        name(Some(&"a".repeat(29))),
        format!("Fixes {}", "a".repeat(28))
    );
}

async fn page(registration: &Registration) -> (String, String) {
    let answer = form::page(registration, FIXES);
    let policy = answer.headers()["content-security-policy"]
        .to_str()
        .unwrap()
        .to_owned();
    let body = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
    (policy, String::from_utf8(body.to_vec()).unwrap())
}

#[tokio::test]
async fn the_page_posts_only_to_the_server_of_its_registration() {
    for (address, organisation, action) in [
        (
            "https://github.com",
            None,
            "https://github.com/settings/apps/new?state=the-state_1",
        ),
        (
            "https://git.example:8443",
            Some("acme"),
            "https://git.example:8443/organizations/acme/settings/apps/new?state=the-state_1",
        ),
    ] {
        let (policy, html) = page(&registration(address, organisation)).await;
        let style = html
            .split("<style>")
            .nth(1)
            .unwrap()
            .split("</style>")
            .next()
            .unwrap();
        let hash = STANDARD.encode(digest::digest(&digest::SHA256, style.as_bytes()));
        let expected = format!(
            "default-src 'none'; style-src 'sha256-{hash}'; form-action {address}; base-uri 'none'; frame-ancestors 'none'"
        );
        assert_eq!(policy, expected);
        assert!(
            html.contains(&format!("<form method=\"post\" action=\"{action}\">")),
            "{html}"
        );
        assert_eq!(html.matches("<form").count(), 1);
        assert!(!html.contains("<script"), "{html}");
    }
}

#[tokio::test]
async fn each_value_in_the_page_is_escaped() {
    assert_eq!(
        form::escaped("<b a=\"1\" b='2'>&amp;"),
        "&lt;b a=&quot;1&quot; b=&#39;2&#39;&gt;&amp;amp;"
    );
    // No input can have these signs today. The page must be safe also when a later check of the input forgets one.
    let hostile = "\"><script>alert(1)</script>";
    let (_, html) = page(&registration(&format!("https://{hostile}"), Some(hostile))).await;
    assert!(!html.contains("<script"), "{html}");
}

#[test]
fn a_code_has_only_signs_that_mean_nothing_in_an_address() {
    for code in ["a", "aZ09-_", &"a".repeat(200)] {
        assert_eq!(Code::read(code.to_owned()).unwrap().as_str(), code);
    }
    for code in [
        "",
        "a/b",
        "..",
        "a.b",
        "a%2Fb",
        "a?b",
        "a#b",
        "a b",
        "a\r\n",
        "\u{e9}",
        &"a".repeat(201),
    ] {
        assert!(Code::read(code.to_owned()).is_none(), "{code:?}");
    }
    let refused = |body: Value| matches!(Return::read(fields(&body)), Err(Error::InvalidRequest));
    assert!(!refused(json!({"code": "a", "state": "b"})));
    assert!(refused(json!({"code": "a"})));
    assert!(refused(json!({"state": "b"})));
    assert!(refused(json!({"code": "a", "state": ""})));
    assert!(refused(
        json!({"code": "a", "state": "b", "address": "https://evil.example"})
    ));
}
