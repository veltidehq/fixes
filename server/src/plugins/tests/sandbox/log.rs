//! A fault is in the log one time, with its connection, and nothing of the event or of the answer is there.

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::json;
use tracing::Level;

use super::programs::{Component, binary};
use super::{Server, connection};
use crate::plugins::tests::log::{Log, SECRET};
use crate::plugins::tests::{smallest, with};
use crate::plugins::{Connection, Fault, Kind, Sandbox};

/// The log of one call at each level, and the fault of the call.
/// NOTE: the server is ready before, because the build of a program writes more than 1 GB at this level.
async fn log_of(server: &Server, body: &[u8]) -> (Connection, String, Option<Fault>) {
    log_up_to(Level::TRACE, server, body).await
}

async fn log_up_to(
    level: Level,
    server: &Server,
    body: &[u8],
) -> (Connection, String, Option<Fault>) {
    let connection = connection("github", Kind::Issue);
    let log = Log::default();
    let guard = log.up_to(level);
    let fault = server.call_for(&connection, body).await.err();
    drop(guard);
    (connection, log.text(), fault)
}

/// Wasmtime writes lines of its own about its stores.
fn lines_of_fixes(log: &str) -> usize {
    log.lines()
        .filter(|line| line.contains("fixes_server::") || !line.contains(" wasmtime"))
        .count()
}

/// The messages repeat nothing, because CodeQL refuses a secret in the output of a test too.
#[track_caller]
fn assert_one_warning(connection: &Connection, log: &str, text: &str) {
    assert_eq!(log.matches("WARN").count(), 1);
    // Any other line could have the event in a form without the secret, for example its bytes as numbers.
    assert_eq!(lines_of_fixes(log), 1, "more than the warning");
    let warning = log.lines().find(|line| line.contains("WARN")).unwrap();
    // The whole line, because one more field could have the event. Only the time comes before it.
    let id = connection.id;
    let expected = format!("  WARN plugin{{connection={id}}}: fixes_server::plugins::{text}");
    let is_expected = warning
        .split_once('Z')
        .is_some_and(|(_, rest)| rest == expected);
    assert!(is_expected, "the warning has another text");
}

const FAULT: &str = "sandbox: a Plugin gave no answer fault=";
const REFUSAL: &str = "signal: a Signal was refused reason=";

#[tokio::test]
async fn a_fault_is_one_warning_without_text_of_the_event() {
    let server = Server::new().await;
    let panic = "it stopped: wasm trap: wasm `unreachable` instruction executed";
    for (command, text) in [
        ("panic", panic),
        ("look-up", panic),
        ("unknown", "it cannot read the event"),
    ] {
        let body = format!("{command} {SECRET}");
        let (connection, log, fault) = log_of(&server, body.as_bytes()).await;
        assert!(!log.contains(SECRET), "the log of {command} has the secret");
        let fault = fault.unwrap().to_string();
        assert!(!fault.contains(SECRET), "the fault of {command} has it");
        assert_one_warning(&connection, &log, &format!("{FAULT}{text}"));
    }
}

#[tokio::test]
async fn each_kind_of_fault_is_in_the_log() {
    let server = Server::new().await;
    for (body, text) in [
        (
            "memory 1000000",
            "it needed more than 67108864 bytes of memory",
        ),
        ("count", "it needed more than 5s"),
        ("exit 1", "it stopped: it ended itself"),
        ("many-texts 1001", "it gave more than 1000 Signals"),
    ] {
        let (connection, log, _) = log_of(&server, body.as_bytes()).await;
        assert_one_warning(&connection, &log, &format!("{FAULT}{text}"));
    }
}

/// A server in use shows only the higher levels, and a span of a lower level is then not there.
#[tokio::test]
async fn a_warning_has_its_connection_when_only_warnings_are_shown() {
    let server = Server::new().await;
    for (body, text) in [
        ("exit 1", format!("{FAULT}it stopped: it ended itself")),
        (
            "texts {}",
            format!("{REFUSAL}\"/format_version\" does not match the rule required"),
        ),
    ] {
        let (connection, log, _) = log_up_to(Level::WARN, &server, body.as_bytes()).await;
        assert_one_warning(&connection, &log, &text);
    }
}

/// The build has its own threads, so each new thread gets a log too. The caller has another one, because wasmtime writes
/// some lines of its own there.
#[test]
fn a_load_writes_nothing_to_the_log() {
    let (log, of_caller) = (Log::default(), Log::default());
    let of_thread = log.clone();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .on_thread_start(move || std::mem::forget(of_thread.everything()))
        .build()
        .unwrap();
    let sandbox = Sandbox::new().unwrap();
    let _guard = of_caller.everything();
    let load = async {
        tracing::trace!("the caller");
        // Proves that the log sees these threads.
        let line = tokio::task::spawn_blocking(|| tracing::trace!("a thread of a build"));
        line.await.unwrap();
        let good = sandbox.load(Component::default().program()).await;
        // The step after the build refuses this one.
        let refused = sandbox.load(binary("(component)")).await;
        (good.is_ok(), refused.is_err())
    };
    assert_eq!(runtime.block_on(load), (true, true));
    let text = log.text();
    assert!(text.contains("a thread of a build"));
    assert_eq!(text.lines().count(), 1, "{text}");
    let text = of_caller.text();
    assert!(text.contains("the caller"));
    assert_eq!(lines_of_fixes(&text), 1, "{text}");
}

/// Wasmtime repeats this number in its error, and the Plugin took it from the event.
#[tokio::test]
async fn a_number_of_the_event_is_not_in_the_fault() {
    let poll = r#"(import "wasi:io/poll@0.2.0" (instance $poll
        (export "pollable" (type $pollable (sub resource)))
        (export "[method]pollable.block" (func (param "self" (borrow $pollable))))))
      (core func $block (canon lower (func $poll "[method]pollable.block")))"#;
    let program = Component {
        outside: poll.to_owned(),
        inside: r#"(import "poll" "block" (func $block (param i32)))"#.to_owned(),
        with: r#"(with "poll" (instance (export "block" (func $block))))"#,
        // The third parameter is the place of the body.
        read: "(call $block (i32.load (local.get 2))) i32.const 32",
        ..Component::default()
    };
    let server = Server::with(program.program()).await;
    let number: u32 = 987_654_321;
    let (connection, log, fault) = log_of(&server, &number.to_le_bytes()).await;
    let fault = fault.unwrap();
    assert!(matches!(fault, Fault::Stopped { .. }), "another fault");
    assert!(!fault.to_string().contains("987654321"));
    assert!(!log.contains("987654321"), "the log has the number");
    let text = "it stopped: its answer or a call of WASI was wrong or too large";
    assert_one_warning(&connection, &log, &format!("{FAULT}{text}"));
}

#[tokio::test]
async fn a_refused_signal_is_one_warning_with_its_connection() {
    let server = Server::new().await;
    let good = smallest();
    let body = format!("texts {good}\n{}\n{good}", with("source", json!(SECRET)));
    let (connection, log, fault) = log_of(&server, body.as_bytes()).await;
    assert_eq!(fault, None);
    assert!(!log.contains(SECRET), "the log has the secret");
    let text = "\"\" does not match the rule additionalProperties";
    assert_one_warning(&connection, &log, &format!("{REFUSAL}{text}"));
}

#[tokio::test]
async fn an_answer_without_a_fault_logs_no_warning() {
    let server = Server::new().await;
    for body in ["texts".to_owned(), format!("signal {SECRET}")] {
        let (_, log, fault) = log_of(&server, body.as_bytes()).await;
        assert_eq!(fault, None);
        assert_eq!(lines_of_fixes(&log), 0, "the log has a line of Fixes");
        assert!(!log.contains(SECRET), "the log has the secret");
    }
}

const IS_CHILD: &str = "FIXES_TEST_PLUGIN_PRINTS";
const CALL_ENDED: &str = "the call ended";

/// Runs itself in a second process, because only there the output and the input are its own.
#[tokio::test]
async fn what_a_plugin_prints_is_dropped_and_it_reads_no_input() {
    if std::env::var_os(IS_CHILD).is_some() {
        let titles = Server::new().await.titles(format!("print {SECRET}")).await;
        assert_eq!(titles.concat(), "got \"\"");
        println!("{CALL_ENDED}");
        return;
    }
    let name =
        "plugins::tests::sandbox::log::what_a_plugin_prints_is_dropped_and_it_reads_no_input";
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(IS_CHILD, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The input ends here, because `take` drops it.
    let sent = child.stdin.take().unwrap().write_all(b"an input");
    let output = child.wait_with_output().unwrap();
    sent.unwrap();
    let printed = [output.stdout, output.stderr].concat();
    let printed = String::from_utf8(printed).unwrap();
    assert!(!printed.contains(SECRET), "the output has the secret");
    assert!(printed.contains(CALL_ENDED), "another answer or no call");
}
