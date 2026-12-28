//! The manifest of the App: what the form of GitHub already has filled in.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::registration::Registration;

/// Rights by their name at GitHub, each with `read`, `write` or `admin`.
pub type Rights = BTreeMap<String, String>;

/// What version 1 of Fixes needs. Without `workflows`, GitHub itself refuses a push that changes a workflow.
pub const RIGHTS: [(&str, &str); 4] = [
    ("contents", "write"),
    ("issues", "write"),
    ("metadata", "read"),
    ("pull_requests", "write"),
];
const EVENTS: [&str; 4] = ["issues", "issue_comment", "pull_request", "release"];
/// GitHub refuses a longer name.
const NAME_LIMIT: usize = 34;

/// `fixes` is the address of Fixes without a path.
pub fn manifest(registration: &Registration, fixes: &str) -> Value {
    json!({
        "name": name(registration.organisation.as_deref()),
        "url": fixes,
        "hook_attributes": {"url": format!("{fixes}/webhooks/github")},
        "redirect_url": format!("{fixes}/settings/github/registered"),
        "setup_url": format!("{fixes}/settings/github"),
        // Only the account that owns the App can install it.
        "public": false,
        "default_permissions": BTreeMap::from(RIGHTS),
        "default_events": EVENTS,
    })
}

fn name(organisation: Option<&str>) -> String {
    let name = format!("Fixes {}", organisation.unwrap_or_default());
    // The name of an account has only ASCII.
    let name: String = name.chars().take(NAME_LIMIT).collect();
    name.trim_end().to_owned()
}

/// Says whether the App has each right that Fixes asked for, or a higher one.
pub fn has_each_right(rights: &Rights) -> bool {
    RIGHTS.iter().all(|(name, needed)| {
        let given = rights.get(*name);
        given.is_some_and(|given| level(given) >= level(needed))
    })
}

fn level(right: &str) -> u8 {
    match right {
        "read" => 1,
        "write" => 2,
        "admin" => 3,
        _ => 0,
    }
}
