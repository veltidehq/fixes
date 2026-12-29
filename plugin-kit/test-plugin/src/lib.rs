//! A Plugin that does what the event asks for: gives Signals, uses too much, stops, or asks for something outside.

mod outside;

use std::hint::black_box;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use fixes_plugin::exports::fixes::plugin::signals::{Event, Guest};

/// The calls that this instance got.
static CALLS: AtomicU32 = AtomicU32::new(0);

struct TestPlugin;

impl Guest for TestPlugin {
    /// The first word of the body is the command, and the rest its argument. The error is for each other body.
    fn read(event: Event) -> Result<Vec<String>, ()> {
        let calls = CALLS.fetch_add(1, Ordering::Relaxed) + 1;
        let body = String::from_utf8(event.body).map_err(|_| ())?;
        let (command, argument) = body.split_once(' ').unwrap_or((&body, ""));
        let number = || argument.parse::<usize>().map_err(|_| ());
        Ok(match command {
            "signal" => {
                let headers = event.headers.iter();
                let headers: Vec<_> = headers
                    .map(|(name, value)| format!("{name}={value}"))
                    .collect();
                vec![signal(&headers.join("&"), argument)]
            }
            "count-calls" => vec![signal("calls", &calls.to_string())],
            "texts" => argument.lines().map(str::to_owned).collect(),
            "many-texts" => vec![String::new(); number()?],
            "long-text" => vec!["x".repeat(number()?)],
            "memory" => {
                let blocks: Vec<_> = (0..number()?)
                    .map(|_| black_box(vec![1_u8; 1 << 20]))
                    .collect();
                vec![signal("blocks", &blocks.len().to_string())]
            }
            "count" => {
                let mut number = 0_u64;
                loop {
                    number = black_box(number.wrapping_add(1));
                }
            }
            "sleep" => {
                std::thread::sleep(Duration::from_secs(3_600));
                vec![signal("sleep", "it is over")]
            }
            "panic" => panic!("{argument}"),
            "exit" => std::process::exit(argument.parse().map_err(|_| ())?),
            "recurse" => vec![signal("depth", &depth(1).to_string())],
            "print" => {
                println!("{argument}");
                eprintln!("{argument}");
                vec![outside::input()]
            }
            "look-up" => {
                let found = outside::look_up(argument);
                panic!("{argument}: {found:?}")
            }
            "outside" => outside::attempts(argument)?,
            "clock" => vec![outside::seconds()],
            "random" => vec![outside::random_number()],
            "random-bytes" => vec![outside::random_bytes(number()?)],
            _ => return Err(()),
        })
    }
}

fn depth(calls: u64) -> u64 {
    if black_box(calls) == 0 {
        0
    } else {
        1 + depth(black_box(calls + 1))
    }
}

/// The JSON of a Signal with this key and this title.
fn signal(key: &str, title: &str) -> String {
    let escape = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
    let (key, title) = (escape(key), escape(title));
    format!(r#"{{"format_version":"1.0","key":"{key}","title":"{title}"}}"#)
}

fixes_plugin::export!(TestPlugin);
