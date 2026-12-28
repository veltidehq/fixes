//! The web pages of the stand-in GitHub: they take a manifest, and in a browser a person confirms it.

use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{Html, IntoResponse, Response};
use serde_json::Value;
use url::Url;
use url::form_urlencoded::parse;

use super::answers::redirect;
use super::{Shared, TestResult, random_text};

const PERSON: &str = "ada-at-github";
const CONFIRMATION: &str = "/settings/apps/manifest";

pub(super) fn answer(
    shared: &Shared,
    method: &Method,
    uri: &Uri,
    headers: &HeaderMap,
    body: &[u8],
) -> Response {
    let answer = if uri.path() == CONFIRMATION {
        confirmation(shared, method, uri)
    } else {
        take_manifest(shared, method, uri, body).map(|return_address| {
            // GitHub first shows its own page. Without it, the policy of the page of Fixes stops the way back.
            let is_browser = headers.contains_key("sec-fetch-mode");
            if !is_browser {
                return redirect(&return_address);
            }
            let unconfirmed = &mut shared.state().unconfirmed;
            unconfirmed.push(return_address);
            redirect(&format!("{CONFIRMATION}?number={}", unconfirmed.len() - 1))
        })
    };
    answer.unwrap_or_else(|problem| (StatusCode::BAD_REQUEST, problem.to_string()).into_response())
}

/// A GET shows the button, and its POST sends the browser back to Fixes.
fn confirmation(shared: &Shared, method: &Method, uri: &Uri) -> TestResult<Response> {
    let number: usize = value(uri.query().unwrap_or("").as_bytes(), "number")?.parse()?;
    if method == Method::POST {
        let state = shared.state();
        let address = state.unconfirmed.get(number);
        return Ok(redirect(address.ok_or("no such manifest")?));
    }
    let page = format!(
        "<!doctype html><html lang=\"en\"><title>GitHub</title><h1>Register new GitHub App</h1>
         <form method=\"post\" action=\"{CONFIRMATION}?number={number}\"><button>Create GitHub App</button></form></html>"
    );
    Ok(Html(page).into_response())
}

fn value(text: &[u8], name: &str) -> TestResult<String> {
    let mut values = parse(text).into_owned();
    let found = values.find(|(field, _)| field == name);
    Ok(found.map(|(_, value)| value).ok_or(format!("no {name}"))?)
}

/// The person confirms the form. Gives the address of the return to Fixes with a new code.
fn take_manifest(shared: &Shared, method: &Method, uri: &Uri, body: &[u8]) -> TestResult<String> {
    if method != Method::POST {
        return Err("not a POST of a form".into());
    }
    let parts: Vec<_> = uri.path().trim_start_matches('/').split('/').collect();
    let owner = match &parts[..] {
        ["settings", "apps", "new"] => PERSON,
        ["organizations", organization, "settings", "apps", "new"] => organization,
        _ => return Err("not the page that takes a manifest".into()),
    };
    let state = value(uri.query().unwrap_or("").as_bytes(), "state")?;
    let manifest: Value = serde_json::from_str(&value(body, "manifest")?)?;
    let mut address = Url::parse(manifest["redirect_url"].as_str().ok_or("no redirect_url")?)?;
    let code = random_text("")?;
    address
        .query_pairs_mut()
        .append_pair("code", &code)
        .append_pair("state", &state);
    let mut data = shared.state();
    data.secrets.push(code.clone());
    data.codes.insert(code, (manifest, owner.to_owned()));
    Ok(address.into())
}
