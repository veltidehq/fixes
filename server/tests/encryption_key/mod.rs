//! The start with an encryption key that is missing, there two times or not usable. No test here needs a database.

use std::path::Path;
use std::process::Output;

use super::{KEY, KEY_FILE, TestResult, assert_stops, encryption_key, program, web_folder};

/// The cause of a start that got as far as the database, which refuses each connection here.
const DATABASE: &str = "cannot connect to the database";
// NOTE: the name of one setting is the start of the other name, so each test gives the setting with its problem.
const NOT_32_BYTES: &str = "does not have 32 bytes";

/// Starts with these settings in place of the good key. Only a check before the database can name a setting.
fn start_with(test: &str, settings: &[(&str, &str)]) -> std::io::Result<Output> {
    let database = "postgres://fixes@127.0.0.1:1/fixes?sslmode=disable";
    let mut program = program(Some(database), &web_folder(test)?);
    program.env_remove(KEY);
    program.envs(settings.iter().copied()).output()
}

/// A file in the folder of the test, and its path as a setting has it.
fn key_file(test: &str, content: &str) -> std::io::Result<String> {
    let file = web_folder(test)?.join("encryption-key");
    std::fs::write(&file, content)?;
    Ok(file.to_string_lossy().into_owned())
}

fn assert_no_value(output: &Output, value: &str, case: &str) {
    let log = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    // The message gives only the case, because a value can be a key.
    let is_absent = !log.contains(value) && !errors.contains(value);
    assert!(is_absent, "the log has the value: {case}");
}

#[test]
fn a_start_without_an_encryption_key_stops_before_the_database() -> TestResult {
    let cases: [&[(&str, &str)]; 5] = [
        &[],
        &[(KEY, "")],
        // Spaces and line breaks around a value do not count, so this one is empty too.
        &[(KEY, " \n\t")],
        &[(KEY_FILE, "")],
        &[(KEY, ""), (KEY_FILE, "")],
    ];
    for settings in cases {
        let output = start_with("key-missing", settings)?;
        assert_stops(&output, &format!("{KEY} is missing"))?;
    }
    Ok(())
}

#[test]
fn both_encryption_key_settings_stop_the_start() -> TestResult {
    let good = encryption_key(32);
    let file = key_file("key-both", &good)?;
    let output = start_with("key-both", &[(KEY, &good), (KEY_FILE, &file)])?;
    assert_stops(&output, &format!("{KEY} and {KEY_FILE} are both set"))?;
    assert_no_value(&output, &good, "both settings");
    Ok(())
}

#[test]
fn an_encryption_key_that_is_not_usable_stops_the_start_without_its_value() -> TestResult {
    let good = encryption_key(32);
    let as_hex: String = good.bytes().map(|byte| format!("{byte:02x}")).collect();
    let cases = [
        ("16 bytes", encryption_key(16)),
        ("31 bytes", encryption_key(31)),
        ("33 bytes", encryption_key(33)),
        // 64 signs of base64 are 48 bytes.
        ("hex", as_hex[..64].to_owned()),
        ("not base64", format!("{}!", &good[..43])),
        ("two keys", format!("{good}{good}")),
    ];
    for (case, value) in &cases {
        let output = start_with("key-not-usable", &[(KEY, value)])?;
        assert_stops(&output, &format!("{KEY} {NOT_32_BYTES}"))?;
        assert_no_value(&output, value, case);

        let file = key_file("key-not-usable", value)?;
        let output = start_with("key-not-usable", &[(KEY_FILE, &file)])?;
        assert_stops(&output, &format!("{KEY_FILE} {NOT_32_BYTES}"))?;
        assert_no_value(&output, value, case);
    }
    Ok(())
}

#[test]
fn an_encryption_key_file_that_fixes_cannot_read_stops_the_start() -> TestResult {
    let folder = web_folder("key-file")?;
    let missing = folder.join("no-such-file");
    assert!(!Path::exists(&missing));
    let empty = key_file("key-file", "")?;
    let only_spaces = key_file("key-file-spaces", " \n")?;
    let not_readable = "names a file that Fixes cannot read";
    for (file, problem) in [
        (&*missing.to_string_lossy(), not_readable),
        (&*folder.to_string_lossy(), not_readable),
        (&empty, NOT_32_BYTES),
        (&only_spaces, NOT_32_BYTES),
    ] {
        let output = start_with("key-file", &[(KEY_FILE, file)])?;
        assert_stops(&output, &format!("{KEY_FILE} {problem}"))?;
    }
    Ok(())
}

/// The older tests of the start get their old causes only when a good key passes this check.
#[test]
fn a_usable_encryption_key_goes_on_to_the_database() -> TestResult {
    let good = encryption_key(32);
    let around = format!(" {good}\r\n");
    // `openssl rand -base64 32 > file` ends the file with a line break.
    let file = key_file("key-good", &format!("{good}\n"))?;
    let cases: [&[(&str, &str)]; 5] = [
        &[(KEY, &good)],
        &[(KEY, &around)],
        &[(KEY_FILE, &file)],
        // An empty setting counts as missing, so these have one key and not two.
        &[(KEY, ""), (KEY_FILE, &file)],
        &[(KEY, &good), (KEY_FILE, "")],
    ];
    for settings in cases {
        let output = start_with("key-good", settings)?;
        assert_stops(&output, DATABASE)?;
        assert_no_value(&output, &good, "a good key");
    }
    Ok(())
}
