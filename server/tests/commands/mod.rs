//! The two commands of an install on Kubernetes, `migrate` and `serve`. No test here needs a database.

mod database_tls;

use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use super::{KEY, PASSWORD, TestResult, assert_stops, program, web_folder};

const SERVER_USER: &str = "FIXES_SERVER_DATABASE_URL";
/// The cause of a start that got as far as the database, which refuses each connection here.
const DATABASE: &str = "cannot connect to the database";
const OWNER_ADDRESS: &str = "postgres://fixes_owner@127.0.0.1:1/fixes?sslmode=disable";
const SERVER_ADDRESS: &str = "postgres://fixes_server@127.0.0.1:1/fixes?sslmode=disable";

/// Runs the program with good settings for each command, then `settings`. Only a check before the database can stop it earlier.
/// Each program here stops, and its cause must not name a user of the two addresses.
fn run(test: &str, arguments: &[&str], settings: &[(&str, &str)]) -> TestResult<Output> {
    let mut program = program(Some(OWNER_ADDRESS), &web_folder(test)?);
    program.args(arguments).env(SERVER_USER, SERVER_ADDRESS);
    let output = program.envs(settings.iter().copied()).output()?;
    let cause = cause(&output)?;
    for value in ["fixes_owner", "fixes_server"] {
        assert!(!cause.contains(value), "{arguments:?}: {cause}");
    }
    Ok(output)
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

/// A file for a Kubernetes Secret often ends with a line break.
#[test]
fn a_line_break_at_the_end_of_an_address_is_not_a_part_of_it() -> TestResult {
    let ends = ["\n", "\r\n", "?sslmode=disable\n"];
    for end in ends {
        let owner = format!("postgres://fixes_owner@127.0.0.1:1/fixes{end}");
        let server = format!("postgres://fixes_server@127.0.0.1:1/fixes{end}");
        let settings = [("DATABASE_URL", &*owner), (SERVER_USER, &*server)];
        for command in ["migrate", "serve"] {
            let output = run("address-line-break", &[command], &settings)?;
            assert_stops(&output, DATABASE)?;
            let cause = cause(&output)?;
            assert!(!cause.contains("127.0.0.1"), "the host: {cause}");
        }
    }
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

/// The exit code 0 of the init container starts the server, so an interrupted `migrate` must not give it.
#[test]
fn a_stop_signal_ends_migrate_with_an_error() -> TestResult {
    let silent = TcpListener::bind("127.0.0.1:0")?;
    let owner = format!("postgres://fixes_owner@{}/fixes", silent.local_addr()?);
    let migrate = program(Some(&owner), &web_folder("migrate-stop")?)
        .arg("migrate")
        .env(SERVER_USER, SERVER_ADDRESS)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let _connection = silent.accept()?;
    let sent = Command::new("kill")
        .arg(migrate.id().to_string())
        .status()?;
    assert!(sent.success());
    let output = migrate.wait_with_output()?;
    let log = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{log}");
    assert!(log.contains("a stop signal ended `migrate`"), "{log}");
    Ok(())
}
