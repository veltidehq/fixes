//! A GitHub for tests. It listens on a loopback port, keeps each request, takes a code one time and checks each signature.

mod answers;
mod app_key;
mod pages;

use std::collections::HashMap;
use std::error::Error;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use aws_lc_rs::rand;
use axum::Router;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::watch;

use app_key::AppKey;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// A text that only GitHub has. Fixes must not show or log it, because such a text can repeat a credential.
pub const GITHUB_TEXT: &str = "internal-text-of-the-stand-in-github-5e2b";
pub const CONVERSION: &str = "POST /app-manifests/{code}/conversions";
pub const APP: &str = "GET /app";
pub const INSTALLATIONS: &str = "GET /app/installations";
pub const TOKEN: &str = "POST /app/installations/{installation_id}/access_tokens";
pub const REPOSITORIES: &str = "GET /installation/repositories";
/// Each call that Fixes may do. None of them can merge, approve or write a branch.
pub const PERMITTED: [&str; 5] = [CONVERSION, APP, INSTALLATIONS, TOKEN, REPOSITORIES];

/// What GitHub does in place of its good answer.
#[derive(Clone, Debug)]
pub enum Planted {
    /// This status, with a body that repeats the credential of the request.
    Status(u16),
    /// This status with one more header.
    StatusWith(u16, &'static str, &'static str),
    /// A 302 to this address.
    Redirect(String),
    /// A good status with exactly this body.
    Body(String),
}

/// Changes a good answer of GitHub before it goes out.
pub type Change = fn(&mut Value);

/// A request to the API as GitHub got it.
#[derive(Clone, Debug)]
pub struct Received {
    /// The method and the path with names in place of values, for example `POST /app-manifests/{code}/conversions`.
    pub operation: String,
    /// Without `/api/v3`.
    pub path: String,
    pub headers: HashMap<String, String>,
    /// `null` for a request without a body.
    pub body: Value,
}

/// An account that installed the App.
#[derive(Clone)]
struct Installation {
    id: u64,
    account: String,
    is_suspended: bool,
    /// The account did not accept the newest right of the App.
    lacks_a_right: bool,
    /// The ID and the full name of each repository.
    repositories: Vec<(u64, String)>,
}

/// The App that GitHub made from the last code.
struct App {
    id: u64,
    key: AppKey,
    /// The answer to `GET /app`, which has no credential.
    description: Value,
}

struct Token {
    installation: u64,
    can_list: bool,
}

#[derive(Default)]
struct State {
    /// The return address of each manifest that waits for a person in a browser.
    unconfirmed: Vec<String>,
    /// The manifest and the owner that belong to each code that nobody used.
    codes: HashMap<String, (Value, String)>,
    app: Option<App>,
    apps_made: u64,
    installations: Vec<Installation>,
    /// Also the ones that are gone, so that no ID comes back.
    installations_made: u64,
    tokens: HashMap<String, Token>,
    planted: HashMap<&'static str, Planted>,
    new_app_change: Option<Change>,
    token_change: Option<Change>,
    received: Vec<Received>,
    secrets: Vec<String>,
}

struct Shared {
    /// Where the web pages of this GitHub are.
    address: String,
    state: Mutex<State>,
    /// While it is `true`, an exchange of a code and a question for a token get no answer.
    is_held: watch::Sender<bool>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct GitHub {
    shared: Arc<Shared>,
}

/// A text that nobody can guess, with only the signs of a code.
fn random_text(start: &str) -> TestResult<String> {
    let mut bytes = [0; 20];
    rand::fill(&mut bytes)?;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("{start}{hex}"))
}

impl GitHub {
    pub async fn start() -> TestResult<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let shared = Arc::new(Shared {
            address: format!("http://{}", listener.local_addr()?),
            state: Mutex::default(),
            is_held: watch::Sender::new(false),
        });
        shared.state().secrets.push(GITHUB_TEXT.to_owned());
        let router = Router::new()
            .fallback(answers::answer)
            .with_state(shared.clone());
        tokio::spawn(async move { axum::serve(listener, router).await });
        Ok(Self { shared })
    }

    /// The address that an Admin enters. The API is below `/api/v3` of it.
    pub fn address(&self) -> String {
        self.shared.address.clone()
    }

    /// The same GitHub with `https`, which it does not speak.
    pub fn address_with_tls(&self) -> String {
        self.shared.address.replace("http://", "https://")
    }

    /// The account installs the App for repositories with these full names. Gives the ID of the first one.
    pub fn install(&self, account: &str, is_suspended: bool, names: &[String]) -> u64 {
        let mut state = self.shared.state();
        state.installations_made += 1;
        let number = state.installations_made;
        let first = number * 10_000;
        state.installations.push(Installation {
            id: 700 + number,
            account: account.to_owned(),
            is_suspended,
            lacks_a_right: false,
            repositories: (first..).zip(names.iter().cloned()).collect(),
        });
        first
    }

    /// The account takes a right away, or gives it back.
    pub fn let_a_right_miss(&self, account: &str, lacks_a_right: bool) {
        let mut state = self.shared.state();
        let of_account = |one: &&mut Installation| one.account == account;
        for one in state.installations.iter_mut().filter(of_account) {
            one.lacks_a_right = lacks_a_right;
        }
    }

    /// Gives a repository another name, or moves it to the account of the new name when the App is installed there.
    /// An ID that GitHub does not have is a new repository.
    pub fn rename(&self, id: u64, full_name: &str) {
        let owner = full_name.split('/').next();
        let mut state = self.shared.state();
        for one in &mut state.installations {
            one.repositories.retain(|(existing, _)| *existing != id);
            if Some(&*one.account) == owner {
                one.repositories.push((id, full_name.to_owned()));
            }
        }
    }

    /// Nobody has the App installed any more.
    pub fn uninstall(&self) {
        self.shared.state().installations.clear();
    }

    pub fn plant(&self, operation: &'static str, answer: Planted) {
        self.shared.state().planted.insert(operation, answer);
    }

    pub fn remove_planted(&self) {
        self.shared.state().planted.clear();
    }

    /// Changes each later answer that has the credentials of a new App.
    pub fn change_new_app(&self, change: Option<Change>) {
        self.shared.state().new_app_change = change;
    }

    /// Changes each later token for named repositories.
    pub fn change_token(&self, change: Option<Change>) {
        self.shared.state().token_change = change;
    }

    /// Changes the App that exists, as somebody does it at GitHub.
    pub fn change_app(&self, change: Change) -> TestResult {
        let mut state = self.shared.state();
        let app = state.app.as_mut().ok_or("GitHub has no App")?;
        change(&mut app.description);
        Ok(())
    }

    /// Holds each exchange of a code and each question for a token back until `release`.
    pub fn hold(&self) {
        self.shared.is_held.send_replace(true);
    }

    pub fn release(&self) {
        self.shared.is_held.send_replace(false);
    }

    /// Each request to the API since the start, the oldest first.
    pub fn received(&self) -> Vec<Received> {
        self.shared.state().received.clone()
    }

    /// The requests with this operation.
    pub fn received_for(&self, operation: &str) -> Vec<Received> {
        let mut received = self.received();
        received.retain(|one| one.operation == operation);
        received
    }

    /// Each credential that GitHub made or got, and its own text. No answer, row or log line may have one.
    pub fn secrets(&self) -> Vec<String> {
        self.shared.state().secrets.clone()
    }
}

impl State {
    /// Makes the App of a manifest. Gives the answer to the exchange of the code.
    fn make_app(&mut self, address: &str, manifest: &Value, owner: &str) -> TestResult<Value> {
        self.apps_made += 1;
        let id = 4_100 + self.apps_made;
        let name = manifest["name"].as_str().ok_or("no name")?;
        let slug = format!("{}-{id}", name.to_lowercase().replace(' ', "-"));
        let key = AppKey::make()?;
        let description = json!({
            "id": id,
            "slug": slug,
            "client_id": format!("Iv23li{id}"),
            "owner": {"login": owner, "id": 77, "type": "Organization"},
            "name": name,
            "external_url": manifest["url"],
            "html_url": format!("{address}/github-apps/{slug}"),
            "permissions": manifest["default_permissions"],
            "events": manifest["default_events"],
        });
        let mut answer = description.clone();
        let [client, webhook] = [random_text("client-")?, random_text("webhook-")?];
        answer["pem"] = json!(key.pem);
        answer["client_secret"] = json!(client);
        answer["webhook_secret"] = json!(webhook);
        self.secrets.extend([client, webhook]);
        self.secrets.extend(key.parts.clone());
        self.app = Some(App {
            id,
            key,
            description,
        });
        if let Some(change) = self.new_app_change {
            change(&mut answer);
        }
        Ok(answer)
    }
}
