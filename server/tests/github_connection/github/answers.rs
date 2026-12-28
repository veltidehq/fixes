//! What the stand-in GitHub answers: the page that takes a manifest, and the operations of the API.

use std::collections::HashMap;
use std::sync::Arc;

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::header::{CONTENT_TYPE, LOCATION};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use url::Url;
use url::form_urlencoded::parse;

use super::{
    APP, CONVERSION, GITHUB_TEXT, INSTALLATIONS, Installation, Planted, REPOSITORIES, Received,
    Shared, TOKEN, Token, random_text,
};
use crate::TestResult;

const API: &str = "/api/v3";
const PERSON: &str = "ada-at-github";

pub(super) async fn answer(
    State(shared): State<Arc<Shared>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(path) = uri.path().strip_prefix(API) else {
        return match take_manifest(&shared, &method, &uri, &body) {
            Ok(return_address) => redirect(&return_address),
            Err(problem) => (StatusCode::BAD_REQUEST, problem.to_string()).into_response(),
        };
    };
    let parts: Vec<_> = path.trim_start_matches('/').split('/').collect();
    let operation = match (method.as_str(), &parts[..]) {
        ("POST", ["app-manifests", _, "conversions"]) => CONVERSION.to_owned(),
        ("GET", ["app"]) => APP.to_owned(),
        ("GET", ["app", "installations"]) => INSTALLATIONS.to_owned(),
        ("POST", ["app", "installations", _, "access_tokens"]) => TOKEN.to_owned(),
        ("GET", ["installation", "repositories"]) => REPOSITORIES.to_owned(),
        _ => format!("{method} {path}"),
    };
    let headers: HashMap<_, _> = headers
        .iter()
        .map(|(name, value)| {
            let value = value.to_str().unwrap_or("").to_owned();
            (name.to_string(), value)
        })
        .collect();
    let credential = headers.get("authorization").cloned().unwrap_or_default();
    let credential = credential.strip_prefix("Bearer ").unwrap_or("").to_owned();
    let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
    {
        let mut state = shared.state();
        if !credential.is_empty() {
            state.secrets.push(credential.clone());
        }
        state.received.push(Received {
            operation: operation.clone(),
            path: path.to_owned(),
            headers: headers.clone(),
            body: asked.clone(),
        });
    }
    if operation == CONVERSION {
        let mut is_held = shared.is_held.subscribe();
        // The sender is in `shared`, so this wait has no error.
        drop(is_held.wait_for(|is_held| !is_held).await);
    }
    if !headers.contains_key("user-agent") {
        return refusal(StatusCode::FORBIDDEN, &credential);
    }
    let planted = shared.state().planted.get(&*operation).cloned();
    if let Some(planted) = planted {
        return planted_answer(planted, &credential);
    }
    let query: HashMap<_, _> = parse(uri.query().unwrap_or("").as_bytes())
        .into_owned()
        .collect();
    let answer = match (&*operation, &parts[..]) {
        (CONVERSION, [_, code, _]) => exchange(&shared, code),
        (APP, _) => described(&shared, &credential),
        (INSTALLATIONS, _) => installations(&shared, &credential, &query),
        (TOKEN, [_, _, installation, _]) => token(&shared, &credential, installation, &asked),
        (REPOSITORIES, _) => repositories(&shared, &credential, &query),
        _ => Err(StatusCode::NOT_FOUND),
    };
    answer.unwrap_or_else(|status| refusal(status, &credential))
}

fn redirect(address: &str) -> Response {
    (StatusCode::FOUND, [(LOCATION, address)], GITHUB_TEXT).into_response()
}

/// A real API can repeat a part of a credential in its message.
fn refusal(status: StatusCode, credential: &str) -> Response {
    let message = format!("Bad credentials {credential}. {GITHUB_TEXT}");
    (status, Json(json!({"message": message}))).into_response()
}

fn planted_answer(planted: Planted, credential: &str) -> Response {
    let status = |status| StatusCode::from_u16(status).unwrap_or(StatusCode::IM_A_TEAPOT);
    match planted {
        Planted::Status(number) => refusal(status(number), credential),
        Planted::StatusWith(number, name, value) => {
            let mut answer = refusal(status(number), credential);
            let name = HeaderName::from_static(name);
            answer
                .headers_mut()
                .insert(name, HeaderValue::from_static(value));
            answer
        }
        Planted::Redirect(address) => redirect(&address),
        Planted::Body(body) => ([(CONTENT_TYPE, "application/json")], body).into_response(),
    }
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
    let value = |text: &[u8], name: &str| {
        let mut values = parse(text).into_owned();
        let found = values.find(|(field, _)| field == name);
        found.map(|(_, value)| value).ok_or(format!("no {name}"))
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

type Outcome = Result<Response, StatusCode>;

/// GitHub gives the credentials one time for each code.
fn exchange(shared: &Shared, code: &str) -> Outcome {
    let mut state = shared.state();
    let (manifest, owner) = state.codes.remove(code).ok_or(StatusCode::NOT_FOUND)?;
    let app = state.make_app(&shared.address, &manifest, &owner);
    let app = app.map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    Ok((StatusCode::CREATED, Json(app)).into_response())
}

/// The operations of the App itself need a JWT that the key of the App signed.
fn check_app(shared: &Shared, jwt: &str) -> Result<(), StatusCode> {
    let state = shared.state();
    let app = state.app.as_ref().ok_or(StatusCode::UNAUTHORIZED)?;
    let is_good = app.key.accepts(jwt, app.id);
    is_good.then_some(()).ok_or(StatusCode::UNAUTHORIZED)
}

fn described(shared: &Shared, jwt: &str) -> Outcome {
    check_app(shared, jwt)?;
    let state = shared.state();
    let description = state.app.as_ref().map(|app| app.description.clone());
    Ok(Json(description).into_response())
}

/// One page as GitHub cuts it: 30 on a page without `per_page`, and 100 at most.
fn page<T: Clone>(all: &[T], query: &HashMap<String, String>) -> Vec<T> {
    let number = |name: &str| query.get(name).and_then(|value| value.parse().ok());
    let size = number("per_page").unwrap_or(30_usize).clamp(1, 100);
    let before = (number("page").unwrap_or(1).max(1) - 1) * size;
    all.iter().skip(before).take(size).cloned().collect()
}

fn installations(shared: &Shared, jwt: &str, query: &HashMap<String, String>) -> Outcome {
    check_app(shared, jwt)?;
    let state = shared.state();
    let rights = state
        .app
        .as_ref()
        .map(|app| &app.description["permissions"]);
    let of_page = page(&state.installations, query).into_iter().map(|one| {
        json!({
            "id": one.id,
            "account": {"login": one.account, "type": "Organization"},
            "repository_selection": "selected",
            "permissions": rights,
            "suspended_at": one.is_suspended.then_some("2026-12-01T08:00:00Z"),
        })
    });
    Ok(Json(of_page.collect::<Vec<_>>()).into_response())
}

fn repository((id, full_name): &(u64, String)) -> Value {
    let name = full_name.rsplit('/').next();
    json!({"id": id, "name": name, "full_name": full_name, "private": true})
}

fn token(shared: &Shared, jwt: &str, installation: &str, asked: &Value) -> Outcome {
    check_app(shared, jwt)?;
    let mut state = shared.state();
    let mut all = state.installations.iter();
    let found = all.find(|one| one.id.to_string() == installation);
    let Installation {
        id,
        is_suspended,
        repositories,
        ..
    } = found.ok_or(StatusCode::NOT_FOUND)?.clone();
    if is_suspended {
        return Err(StatusCode::FORBIDDEN);
    }
    let wanted = asked["repository_ids"].as_array();
    let named: Vec<_> = repositories
        .iter()
        .filter(|(id, _)| wanted.is_some_and(|wanted| wanted.contains(&json!(id))))
        .map(repository)
        .collect();
    if wanted.is_some_and(|wanted| wanted.len() != named.len()) {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let value = random_text("ghs_").map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    // Without named rights, a token has all rights of the App. GitHub always adds `metadata`.
    let app = state
        .app
        .as_ref()
        .map(|app| &app.description["permissions"]);
    let mut rights = match &asked["permissions"] {
        Value::Null => app.cloned().unwrap_or_default(),
        named => named.clone(),
    };
    rights["metadata"] = json!("read");
    let mut answer = json!({
        "token": value,
        "expires_at": "2099-01-01T00:00:00Z",
        "permissions": rights,
        "repository_selection": if wanted.is_some() { "selected" } else { "all" },
    });
    if wanted.is_some() {
        answer["repositories"] = json!(named);
        if let Some(change) = state.token_change {
            change(&mut answer);
        }
    }
    let token = Token {
        installation: id,
        can_list: wanted.is_none(),
    };
    state.secrets.push(value.clone());
    state.tokens.insert(value, token);
    Ok((StatusCode::CREATED, Json(answer)).into_response())
}

fn repositories(shared: &Shared, value: &str, query: &HashMap<String, String>) -> Outcome {
    let state = shared.state();
    let token = state.tokens.get(value).ok_or(StatusCode::UNAUTHORIZED)?;
    if !token.can_list {
        return Err(StatusCode::FORBIDDEN);
    }
    let mut all = state.installations.iter();
    let all = all.find(|one| one.id == token.installation);
    let all = &all.ok_or(StatusCode::NOT_FOUND)?.repositories;
    let of_page: Vec<_> = page(all, query).iter().map(repository).collect();
    let body = json!({
        "total_count": all.len(),
        "repository_selection": "selected",
        "repositories": of_page,
    });
    Ok(Json(body).into_response())
}
