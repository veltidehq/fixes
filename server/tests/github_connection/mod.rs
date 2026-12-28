//! The connection to GitHub with the real program and a stand-in GitHub: the form, the return, the panel and the tokens.

mod connection_test;
mod encrypted;
mod failures;
mod form;
pub(crate) mod github;
mod log;
mod returned;
mod saved_together;
mod silent_database;
mod token;
mod waiting;

use std::time::Duration;

use serde_json::{Map, Value, json};
use tokio::time::{sleep, timeout};

use crate::identity_provider::Person;
use crate::people_access;
use crate::running_fixes::{Answer, Browser};
use crate::{Install, TestResult};
use github::{GitHub, PERMITTED};

const SETTINGS: &str = "/api/v1/github-settings";
const REGISTRATIONS: &str = "/api/v1/github-registrations";
const APPS: &str = "/api/v1/github-apps";
const TESTS: &str = "/api/v1/github-tests";
/// The page to which GitHub sends the browser.
const RETURN_PATH: &str = "/settings/github/registered";
const ORGANISATION: &str = "acme-corp";
const REGISTRATION_ROWS: &str = "SELECT count(*) FROM github.registrations";
const APP_ROWS: &str = "SELECT count(*) FROM github.app";
const CREDENTIAL_ROWS: &str = "SELECT count(*) FROM secrets.credentials";

/// Continue in the panel GitHub.
async fn start(
    browser: &mut Browser,
    address: &str,
    organisation: Option<&str>,
) -> TestResult<Answer> {
    let mut body = json!({"address": address});
    if let Some(organisation) = organisation {
        body["organization"] = json!(organisation);
    }
    let body = body.to_string();
    browser.send_json("POST", REGISTRATIONS, &body).await
}

/// Starts a registration and gives the address of its form.
pub(crate) async fn started(browser: &mut Browser, address: &str) -> TestResult<String> {
    let answer = start(browser, address, Some(ORGANISATION)).await?;
    assert_eq!(answer.status, 201, "{answer:?}");
    form_address(&answer)
}

fn form_address(answer: &Answer) -> TestResult<String> {
    let body = answer.json()?;
    let id = body["id"].as_str().ok_or("no id")?;
    assert_eq!(body, json!({"id": id}), "no other field");
    Ok(format!("{REGISTRATIONS}/{id}/form"))
}

/// The form of the server page as a browser reads it.
pub(crate) struct Form {
    /// The address at GitHub that gets the manifest.
    pub(crate) action: String,
    manifest: Value,
    button: String,
}

/// The value of an attribute in the one tag `name` of the page.
fn attribute(page: &str, name: &str, attribute: &str) -> TestResult<String> {
    let tags: Vec<_> = page.split(&format!("<{name} ")).skip(1).collect();
    let [tag] = tags[..] else {
        return Err(format!("not one tag {name}: {page}").into());
    };
    let tag = format!(" {}", tag.split('>').next().unwrap_or(""));
    let start = format!(" {attribute}=\"");
    let (_, value) = tag
        .split_once(&start)
        .ok_or(format!("{name} has no {attribute}"))?;
    let value = value.split('"').next().unwrap_or("");
    // `&amp;` is the last one, so that no text is changed two times.
    let signs = [
        ("&quot;", "\""),
        ("&#34;", "\""),
        ("&#39;", "'"),
        ("&#x27;", "'"),
        ("&#x2F;", "/"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&amp;", "&"),
    ];
    let plain = signs
        .iter()
        .fold(value.to_owned(), |text, (from, to)| text.replace(from, to));
    Ok(plain)
}

pub(crate) fn read_form(answer: &Answer) -> TestResult<Form> {
    assert_eq!(answer.status, 200, "{answer:?}");
    let page = &answer.body;
    let method = attribute(page, "form", "method")?.to_lowercase();
    assert_eq!(method, "post", "{page}");
    assert_eq!(attribute(page, "input", "name")?, "manifest");
    let button = page.split("<button").nth(1).ok_or("no button")?;
    let button = button.split("</button").next().unwrap_or("");
    Ok(Form {
        action: attribute(page, "form", "action")?,
        manifest: serde_json::from_str(&attribute(page, "input", "value")?)?,
        button: button.split('>').nth(1).unwrap_or("").trim().to_owned(),
    })
}

/// What GitHub puts into the address of the return.
#[derive(Clone)]
pub(crate) struct Returned {
    pub(crate) code: String,
    pub(crate) state: String,
}

/// Opens the form and confirms it at GitHub, as a person does it.
async fn confirm(browser: &mut Browser, github: &GitHub, address: &str) -> TestResult<Returned> {
    let form = read_form(&browser.get(address).await?)?;
    let path = form.action.strip_prefix(&github.address());
    let path = path.ok_or("the form goes to another address")?;
    let body: String = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("manifest", &form.manifest.to_string())
        .finish();
    let content = ("application/x-www-form-urlencoded", body.as_str());
    let answer = Browser::at(&github.address())
        .send_body("POST", path, Some("null"), Some(content))
        .await?;
    assert_eq!(answer.status, 302, "GitHub refused the form: {answer:?}");
    let back = url::Url::parse(answer.header("location").ok_or("no Location")?)?;
    let value = |name: &str| {
        let mut values = back.query_pairs().into_owned();
        let found = values.find(|(field, _)| field == name);
        found.map(|(_, value)| value).ok_or(format!("no {name}"))
    };
    Ok(Returned {
        code: value("code")?,
        state: value("state")?,
    })
}

/// A whole registration until the moment before the page of the return sends its request.
pub(crate) async fn returned(browser: &mut Browser, github: &GitHub) -> TestResult<Returned> {
    let address = started(browser, &github.address()).await?;
    confirm(browser, github, &address).await
}

/// What the page of the return sends.
pub(crate) async fn send_return(browser: &mut Browser, returned: &Returned) -> TestResult<Answer> {
    let body = json!({"code": returned.code, "state": returned.state}).to_string();
    browser.send_json("POST", APPS, &body).await
}

/// Connects a new App. Gives the connection.
pub(crate) async fn connect(browser: &mut Browser, github: &GitHub) -> TestResult<Value> {
    let returned = returned(browser, github).await?;
    let answer = send_return(browser, &returned).await?;
    let (reason, connection) = result(&answer)?;
    assert_eq!(reason, None, "{answer:?}");
    assert!(connection.is_object(), "{answer:?}");
    Ok(connection)
}

fn fields(body: &Value) -> Vec<&str> {
    let fields = body.as_object().into_iter().flat_map(Map::keys);
    let mut fields: Vec<_> = fields.map(String::as_str).collect();
    fields.sort_unstable();
    fields
}

/// The reason and the connection of a return that Fixes took. No reason is a pass.
fn result(answer: &Answer) -> TestResult<(Option<String>, Value)> {
    assert_eq!(answer.status, 200, "{answer:?}");
    let body = answer.json()?;
    assert_eq!(fields(&body), ["connection", "reason", "status"], "{body}");
    let reason = &body["reason"];
    assert!(reason.is_null() || reason.is_string(), "{body}");
    // The status is a part of the reason.
    assert!(reason.is_string() || body["status"].is_null(), "{body}");
    Ok((
        reason.as_str().map(str::to_owned),
        body["connection"].clone(),
    ))
}

/// The connection test of the panel.
async fn test(browser: &mut Browser) -> TestResult<Answer> {
    let own = browser.address().to_owned();
    browser.send("POST", TESTS, Some(&own)).await
}

/// The result of a test that Fixes did.
fn tested(answer: &Answer) -> TestResult<Value> {
    assert_eq!(answer.status, 200, "{answer:?}");
    let body = answer.json()?;
    let expected = [
        "reason",
        "repositories",
        "repository_count",
        "status",
        "suspended_accounts",
    ];
    assert_eq!(fields(&body), expected, "{body}");
    let is_failure = body["reason"].is_string();
    assert!(is_failure || body["status"].is_null(), "{body}");
    Ok(body)
}

/// The connection that Fixes names now, which is `null` without an App.
pub(crate) async fn connection(browser: &mut Browser) -> TestResult<Value> {
    let settings = browser.get(SETTINGS).await?;
    assert_eq!(settings.status, 200, "{settings:?}");
    let settings = settings.json()?;
    assert_eq!(fields(&settings), ["connection"], "{settings}");
    Ok(settings["connection"].clone())
}

/// Waits until the condition is true.
pub(crate) async fn until(
    what: &str,
    mut is_true: impl AsyncFnMut() -> TestResult<bool>,
) -> TestResult {
    let wait = async {
        while !is_true().await? {
            sleep(Duration::from_millis(20)).await;
        }
        TestResult::Ok(())
    };
    let in_time = timeout(Duration::from_secs(10), wait).await;
    in_time.map_err(|_| format!("not in time: {what}"))?
}

/// Fails when a request to GitHub is not in the list, or has not the three headers of each request.
fn assert_good_requests(github: &GitHub) {
    for request in github.received() {
        assert!(PERMITTED.contains(&&*request.operation), "{request:?}");
        for (name, expected) in [
            ("user-agent", "fixes"),
            ("accept", "application/vnd.github+json"),
            ("x-github-api-version", "2022-11-28"),
        ] {
            let sent = request.headers.get(name).map(String::as_str);
            assert_eq!(sent, Some(expected), "{} {name}", request.operation);
        }
    }
}

/// Ends the install. Fails when the log has a secret of GitHub, or when GitHub got a request that Fixes may not send.
pub(crate) async fn end(
    install: Install,
    github: &GitHub,
    browsers: &[&Browser],
    people: &[Person],
) -> TestResult {
    assert_good_requests(github);
    let log = install.fixes.log_so_far()?;
    assert_no_secret_of(github, &[log], "the log");
    people_access::end(install, browsers, people).await
}

fn assert_no_secret_of(github: &GitHub, texts: &[String], place: &str) {
    let secrets = github.secrets();
    let secrets: Vec<_> = secrets.iter().map(String::as_str).collect();
    crate::model_settings::assert_no_secret(texts, &secrets, place);
}
