//! The two commands of an install on Kubernetes, `migrate` and `serve`. No test here needs a database.

use std::path::Path;
use std::process::{Command, Output};

use super::{KEY, PASSWORD, TestResult, assert_stops, program, web_folder};

const SERVER_USER: &str = "FIXES_SERVER_DATABASE_URL";
/// The cause of a start that got as far as the database, which refuses each connection here.
const DATABASE: &str = "cannot connect to the database";
const OWNER_ADDRESS: &str = "postgres://fixes_owner@127.0.0.1:1/fixes?sslmode=disable";
const SERVER_ADDRESS: &str = "postgres://fixes_server@127.0.0.1:1/fixes?sslmode=disable";

/// Runs the program with good settings for each command, then `settings`. Only a check before the database can stop it earlier.
fn run(test: &str, arguments: &[&str], settings: &[(&str, &str)]) -> std::io::Result<Output> {
    let mut program = program(Some(OWNER_ADDRESS), &web_folder(test)?);
    program.args(arguments).env(SERVER_USER, SERVER_ADDRESS);
    program.envs(settings.iter().copied()).output()
}

/// The cause in the one log line of a program that stopped.
fn cause(output: &Output) -> TestResult<String> {
    let line: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    Ok(line["cause"].as_str().ok_or("no cause")?.to_owned())
}

#[test]
fn an_unknown_argument_stops_the_start_and_names_the_two_commands() -> TestResult {
    let unknown: [&[&str]; 7] = [
        &["start"],
        &["Migrate"],
        &["--serve"],
        &["migrate", "serve"],
        &["serve", "now"],
        &[""],
        &[PASSWORD],
    ];
    for arguments in unknown {
        let output = run("unknown-argument", arguments, &[])?;
        assert_stops(&output, "migrate")?;
        assert_stops(&output, "serve")?;
        let cause = cause(&output)?;
        assert!(!cause.contains(DATABASE), "{arguments:?}: {cause}");
    }
    Ok(())
}

#[test]
fn migrate_needs_the_address_of_the_server_user() -> TestResult {
    let not_usable = [
        "",
        &format!("mysql://fixes_server:{PASSWORD}@localhost/fixes"),
        &format!("postgres://fixes_server:{PASSWORD}@localhost:port/fixes"),
        &format!("postgres://fixes_server@localhost/fixes?pasword={PASSWORD}"),
    ];
    for value in not_usable {
        let output = run("migrate-server-user", &["migrate"], &[(SERVER_USER, value)])?;
        assert_stops(&output, SERVER_USER)?;
    }
    let mut missing = program(Some(OWNER_ADDRESS), &web_folder("migrate-server-user")?);
    assert_stops(&missing.arg("migrate").output()?, SERVER_USER)?;

    // The name of one setting is the end of the other name, so the cause must not have the longer one.
    let output = run("migrate-owner", &["migrate"], &[("DATABASE_URL", "")])?;
    assert_stops(&output, "DATABASE_URL is missing")?;
    let cause = cause(&output)?;
    assert!(!cause.contains(SERVER_USER), "{cause}");
    Ok(())
}

/// The init container of the chart has only the two database Secrets.
#[test]
fn migrate_needs_no_encryption_key_no_web_folder_and_no_sign_in() -> TestResult {
    // The default web folder is below the working folder, so this one has none.
    let empty = Path::new(env!("CARGO_TARGET_TMPDIR")).join("migrate-settings");
    std::fs::create_dir_all(&empty)?;
    let mut program = Command::new(env!("CARGO_BIN_EXE_fixes-server"));
    program
        .arg("migrate")
        .current_dir(&empty)
        .env_clear()
        .env("DATABASE_URL", OWNER_ADDRESS)
        .env(SERVER_USER, SERVER_ADDRESS)
        // One sign-in setting without the others stops each other start.
        .env("FIXES_OIDC_ISSUER", "https://accounts.example");
    assert_stops(&program.output()?, DATABASE)
}

/// `serve` is the start of today without the migrations, so it reads each setting.
#[test]
fn serve_needs_the_settings_of_a_start_without_a_command() -> TestResult {
    let output = run("serve-settings", &["serve"], &[(KEY, "")])?;
    assert_stops(&output, &format!("{KEY} is missing"))?;
    let output = run(
        "serve-settings",
        &["serve"],
        &[("FIXES_URL", "http://fixes.example")],
    )?;
    assert_stops(&output, "FIXES_URL")?;
    assert_stops(&run("serve-settings", &["serve"], &[])?, DATABASE)
}
