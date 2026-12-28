//! Starts the real program with a configuration or a database that is not usable.

mod commands;
mod encryption_key;
mod metrics_address;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const PASSWORD: &str = "do-not-log-me";
const KEY: &str = "FIXES_ENCRYPTION_KEY";
const KEY_FILE: &str = "FIXES_ENCRYPTION_KEY_FILE";

/// An encryption key of `bytes` bytes as an install gives it. 32 bytes are a good one.
fn encryption_key(bytes: usize) -> String {
    STANDARD.encode(&b"a-test-key-of-Fixes-do-not-use!!+"[..bytes])
}

/// A web folder that is good enough to pass the configuration check.
fn web_folder(test: &str) -> std::io::Result<PathBuf> {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    std::fs::create_dir_all(&folder)?;
    std::fs::write(folder.join("index.html"), "<h1>Fixes</h1>")?;
    Ok(folder)
}

fn program(database_url: Option<&str>, web: &Path) -> Command {
    let mut program = Command::new(env!("CARGO_BIN_EXE_fixes-server"));
    program
        .env_clear()
        .env("FIXES_LISTEN", "127.0.0.1:0")
        .env(KEY, encryption_key(32))
        .env("FIXES_WEB_DIR", web);
    if let Some(url) = database_url {
        program.env("DATABASE_URL", url);
    }
    program
}

fn start(database_url: Option<&str>, web: &Path) -> std::io::Result<Output> {
    program(database_url, web).output()
}

/// The program failed, and exactly one JSON log line names the cause, without the password.
fn assert_stops(output: &Output, cause: &str) -> TestResult {
    let log = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{log}{errors}");
    assert_eq!(log.lines().count(), 1, "{log}");
    let line: serde_json::Value = serde_json::from_str(&log)?;
    assert_eq!(line["level"], "ERROR");
    let named = line["cause"].as_str().unwrap_or_default();
    assert!(named.contains(cause), "{named}");
    assert!(
        !format!("{log}{errors}").contains(PASSWORD),
        "{log}{errors}"
    );
    Ok(())
}

fn assert_database_stops(test: &str, address: &str, cause: &str) -> TestResult {
    let url = format!("postgres://fixes:{PASSWORD}@{address}/fixes?sslmode=disable");
    let begin = Instant::now();
    let output = start(Some(&url), &web_folder(test)?)?;
    assert_stops(&output, cause)?;
    assert!(begin.elapsed() < Duration::from_secs(11));
    Ok(())
}

#[test]
fn refused_connection_stops_the_start() -> TestResult {
    assert_database_stops("refused", "127.0.0.1:1", "refused")
}

#[test]
fn unknown_host_stops_the_start() -> TestResult {
    assert_database_stops("unknown-host", "database.invalid", "lookup address")
}

#[test]
fn silent_database_stops_the_start() -> TestResult {
    let silent = TcpListener::bind("127.0.0.1:0")?;
    assert_database_stops(
        "silent",
        &silent.local_addr()?.to_string(),
        "no answer in 5 s",
    )
}

#[test]
fn wrong_password_stops_the_start() -> TestResult {
    let database = TcpListener::bind("127.0.0.1:0")?;
    let address = database.local_addr()?.to_string();
    let refusal = thread::spawn(move || refuse_password(&database));
    assert_database_stops("password", &address, "password authentication failed")?;
    let received = refusal.join().map_err(|_| "the test database failed")??;
    assert!(received.contains(PASSWORD), "the program sent no password");
    Ok(())
}

/// The part of the PostgreSQL protocol that asks for a password and refuses it.
fn refuse_password(database: &TcpListener) -> std::io::Result<String> {
    let (mut client, _) = database.accept()?;
    let mut message = [0; 1024];
    let _startup = client.read(&mut message)?;
    client.write_all(b"R\0\0\0\x08\0\0\0\x03")?;
    let length = client.read(&mut message)?;

    let fields = b"SFATAL\0VFATAL\0C28P01\0Mpassword authentication failed for user \"fixes\"\0\0";
    let size = u32::try_from(fields.len() + 4).map_err(std::io::Error::other)?;
    client.write_all(b"E")?;
    client.write_all(&size.to_be_bytes())?;
    client.write_all(fields)?;
    Ok(String::from_utf8_lossy(&message[..length]).into_owned())
}

#[test]
fn bad_database_url_stops_the_start_without_its_value() -> TestResult {
    let web = web_folder("database-url")?;
    assert_stops(&start(None, &web)?, "DATABASE_URL is missing")?;
    for url in [
        format!("mysql://fixes:{PASSWORD}@localhost/fixes"),
        format!("postgres://fixes:{PASSWORD}@localhost:port/fixes"),
        format!("postgres://localhost/fixes?sslmode={PASSWORD}"),
    ] {
        assert_stops(&start(Some(&url), &web)?, "DATABASE_URL")?;
    }
    Ok(())
}

#[test]
fn unknown_url_parameter_stops_the_start_without_its_value() -> TestResult {
    let url = format!("postgres://fixes@127.0.0.1:1/fixes?sslmode=disable&pasword={PASSWORD}");
    let output = start(Some(&url), &web_folder("parameter")?)?;
    assert_stops(&output, "DATABASE_URL has an unknown parameter")
}

#[test]
fn missing_web_interface_stops_the_start() -> TestResult {
    let empty = Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-web");
    std::fs::create_dir_all(&empty)?;
    let output = start(Some("postgres://fixes@localhost/fixes"), &empty)?;
    assert_stops(&output, "FIXES_WEB_DIR")
}

/// A Compose file with `${RUST_LOG:-}` gives an empty value. The operator still needs the cause of a stop.
#[test]
fn an_empty_log_level_or_spaces_around_one_hide_nothing() -> TestResult {
    for levels in ["", " \n", " info\n", "sqlx=warn, info"] {
        let output = start_with("log-level", &[("RUST_LOG", levels)])?;
        assert_stops(&output, "cannot connect to the database")?;
    }
    Ok(())
}

/// The four sign-in settings with good values. The client secret is the value that no log may have.
const SIGN_IN: [(&str, &str); 4] = [
    ("FIXES_OIDC_ISSUER", "https://accounts.example"),
    ("FIXES_OIDC_CLIENT_ID", "fixes"),
    ("FIXES_OIDC_CLIENT_SECRET", PASSWORD),
    ("FIXES_FIRST_ADMIN", "ada@example.com"),
];

/// Starts with a database that refuses, so only a check of the settings can name a setting.
fn start_with(test: &str, settings: &[(&str, &str)]) -> std::io::Result<Output> {
    let database = "postgres://fixes@127.0.0.1:1/fixes?sslmode=disable";
    let mut program = program(Some(database), &web_folder(test)?);
    program.envs(settings.iter().copied()).output()
}

#[test]
fn some_sign_in_settings_stop_the_start_without_their_values() -> TestResult {
    for (missing, _) in SIGN_IN {
        let others: Vec<_> = SIGN_IN
            .into_iter()
            .filter(|(name, _)| *name != missing)
            .collect();
        assert_stops(&start_with("sign-in-missing", &others)?, missing)?;
        let empty = [&others[..], &[(missing, "")]].concat();
        assert_stops(&start_with("sign-in-empty", &empty)?, missing)?;
    }
    Ok(())
}

#[test]
fn an_address_without_protection_stops_the_start() -> TestResult {
    for (setting, value) in [
        ("FIXES_OIDC_ISSUER", "http://accounts.example"),
        ("FIXES_OIDC_ISSUER", "http://127.0.0.1.example"),
        ("FIXES_URL", "http://fixes.example"),
        ("FIXES_URL", "https://fixes.example/fixes"),
        ("FIXES_URL", "https://name:hidden@fixes.example"),
        ("FIXES_URL", "https://fixes.example/?x=1"),
        ("FIXES_URL", "https://fixes.example/#x"),
        ("FIXES_OIDC_ISSUER", "https://name:hidden@accounts.example"),
        ("FIXES_OIDC_ISSUER", "https://accounts.example/?x=1"),
    ] {
        let settings = [&SIGN_IN[..], &[(setting, value)]].concat();
        let output = start_with("sign-in-address", &settings)?;
        assert_stops(&output, setting)?;
        let log = String::from_utf8_lossy(&output.stdout);
        assert!(!log.contains(value), "the log has the value: {log}");
    }
    Ok(())
}

#[test]
fn stop_signal_ends_a_start_that_waits_for_the_database() -> TestResult {
    let silent = TcpListener::bind("127.0.0.1:0")?;
    let url = format!("postgres://fixes@{}/fixes", silent.local_addr()?);
    let server = program(Some(&url), &web_folder("stop")?)
        .stdout(Stdio::piped())
        .spawn()?;
    let _connection = silent.accept()?;

    let begin = Instant::now();
    let sent = Command::new("kill").arg(server.id().to_string()).status()?;
    assert!(sent.success());
    let output = server.wait_with_output()?;
    let log = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{log}");
    assert!(begin.elapsed() < Duration::from_secs(3), "{log}");
    Ok(())
}
