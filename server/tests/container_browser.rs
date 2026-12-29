//! A real browser on the real server and the built interface, started as Compose starts them: one user, no command.
//! The steps are in `web/install/`. It needs `web/build/` and the Chromium of Playwright, as the task `check:containers`.

// NOTE: `pub`, because this program uses only a part of these modules.
#[path = "github_connection/github/mod.rs"]
pub mod github;
pub mod identity_provider;
#[path = "model_settings/endpoint.rs"]
pub mod model_endpoint;
pub mod running_fixes;

use std::error::Error;
use std::path::Path;
use std::process::Command;

use github::GitHub;
use identity_provider::{CLIENT_ID, CLIENT_SECRET, Provider};
use model_endpoint::{Behaviour, Endpoint};
use running_fixes::{Database, Fixes};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// The key that the browser enters in the panel Model.
const MODEL_KEY: &str = "sk-the-model-key-of-the-browser-test";
const ACTIONS: &str = "SELECT action FROM access.audit_entries ORDER BY created_at, id";

#[tokio::test]
async fn container_an_admin_sets_fixes_up_in_a_real_browser() -> TestResult {
    let web = Path::new(env!("CARGO_MANIFEST_DIR")).join("../web");
    let build = web.join("build");
    assert!(
        build.join("index.html").is_file(),
        "build the web interface first"
    );
    let provider = Provider::start().await?;
    let github = GitHub::start().await?;
    github.install("acme", false, &["acme/billing".to_owned()]);
    let model = Endpoint::start(Behaviour::CallsTheTool).await?;
    let made = Database::create("browser").await?;
    let mut fixes = Fixes::start_with_one_user_on(made).await?;
    let build = build.to_string_lossy();
    let settings = [
        ("FIXES_WEB_DIR", &*build),
        ("FIXES_OIDC_ISSUER", provider.issuer()),
        ("FIXES_OIDC_CLIENT_ID", CLIENT_ID),
        ("FIXES_OIDC_CLIENT_SECRET", CLIENT_SECRET),
        ("FIXES_FIRST_ADMIN", "ada@example.com"),
    ];
    fixes.start_again_with(&settings).await?;

    let mut browser = Command::new("npx");
    browser
        .args(["--no", "--", "playwright", "test"])
        .args(["--config", "playwright.install.config.ts"])
        .current_dir(&web)
        .env("FIXES_INSTALL_URL", &fixes.url)
        // Another host name than the one of Fixes, so for the browser GitHub is another site.
        .env(
            "FIXES_INSTALL_GITHUB",
            github.address().replace("127.0.0.1", "localhost"),
        )
        .env("FIXES_INSTALL_MODEL", model.address())
        .env("FIXES_INSTALL_MODEL_KEY", MODEL_KEY);
    // On another thread, because the stand-ins answer on this one.
    let output = tokio::task::spawn_blocking(move || browser.output()).await??;
    println!("{}", String::from_utf8_lossy(&output.stdout));
    println!("{}", String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success(), "the steps in web/install failed");

    let actions: Vec<String> = sqlx::query_scalar(ACTIONS)
        .fetch_all(&fixes.database)
        .await?;
    let expected = [
        "first_admin_named",
        "github_app_connected",
        "github_private_key_saved",
        "github_webhook_secret_saved",
        "role_given",
        "model_key_saved",
        "model_changed",
        "project_added",
        "project_limits_changed",
        "role_taken",
        "maintainer_role_given",
        "viewer_role_given",
        "project_role_taken",
    ];
    assert_eq!(actions, expected);
    let mut secrets = provider.secrets();
    secrets.extend(github.secrets());
    secrets.push(MODEL_KEY.to_owned());
    fixes.stop_without_a_secret_in_the_log(&secrets).await
}
