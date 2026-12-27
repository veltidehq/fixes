//! The setting of the metrics port, `FIXES_METRICS_LISTEN`, when Fixes cannot use it. No test here needs a database.

use std::net::TcpListener;
use std::process::Output;

use super::{PASSWORD, TestResult, assert_stops, program, web_folder};

const SETTING: &str = "FIXES_METRICS_LISTEN";

/// Starts with a database that refuses, so only a check before the database can name the setting.
fn start_with(test: &str, arguments: &[&str], value: &str) -> std::io::Result<Output> {
    let database = "postgres://fixes@127.0.0.1:1/fixes?sslmode=disable";
    let mut program = program(Some(database), &web_folder(test)?);
    program.args(arguments).env(SETTING, value).output()
}

#[test]
fn a_metrics_setting_that_is_not_an_address_stops_the_start_without_its_value() -> TestResult {
    let commands: [&[&str]; 2] = [&[], &["serve"]];
    for arguments in commands {
        for value in ["localhost", "127.0.0.1", "http://127.0.0.1:9464", PASSWORD] {
            let output = start_with("metrics-address", arguments, value)?;
            assert_stops(&output, SETTING)?;
            let log = String::from_utf8_lossy(&output.stdout);
            assert!(!log.contains(value), "{arguments:?}: the log has the value");
        }
        // An empty value is a mistake too, and not the same as no setting.
        assert_stops(&start_with("metrics-address", arguments, "")?, SETTING)?;
    }
    Ok(())
}

/// Fixes takes the port before it opens the database, so that a wrong chart value shows at once.
#[test]
fn a_metrics_port_that_is_in_use_stops_the_start() -> TestResult {
    let in_use = TcpListener::bind("127.0.0.1:0")?;
    let address = in_use.local_addr()?.to_string();
    let commands: [&[&str]; 2] = [&[], &["serve"]];
    for arguments in commands {
        let output = start_with("metrics-in-use", arguments, &address)?;
        assert_stops(&output, SETTING)?;
    }
    Ok(())
}
