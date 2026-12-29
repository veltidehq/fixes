//! The programs of the tests: the test Plugin in Rust, and components as text for what Rust cannot write.

use std::path::Path;
use std::process::Command;

/// Builds `plugin-kit/test-plugin/`. Cargo does nothing when the program is new, and makes parallel tests wait.
pub fn test_plugin() -> Vec<u8> {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let repository = repository.canonicalize().unwrap();
    // Not `target/`: the Cargo that runs this test can hold its lock.
    let folder = repository.join("target/plugins");
    let built = Command::new(env!("CARGO"))
        .args(["build", "--locked", "--release", "--package", "test-plugin"])
        .args(["--target", "wasm32-wasip2", "--target-dir"])
        .arg(&folder)
        .current_dir(&repository)
        .output()
        .unwrap();
    let messages = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "no test Plugin: {messages}");
    std::fs::read(folder.join("wasm32-wasip2/release/test_plugin.wasm")).unwrap()
}

/// The parts of a component that fills the interface. As it is, it answers each event with an empty list.
pub struct Component {
    /// Before all else in the component.
    pub outside: String,
    /// The first memory of the module. The event goes to its second page, so it needs at least 2.
    pub memory: &'static str,
    /// More fields of the module.
    pub inside: String,
    /// What the module gets when it starts.
    pub with: &'static str,
    /// The code of `read`. Its parameters are the places and lengths of the headers and of the body.
    pub read: &'static str,
}

impl Default for Component {
    fn default() -> Self {
        Self {
            outside: String::new(),
            memory: "2",
            inside: String::new(),
            with: "",
            // An answer of zeros: no error, and a list without texts.
            read: "i32.const 32",
        }
    }
}

impl Component {
    pub fn text(&self) -> String {
        let Self {
            outside,
            memory,
            inside,
            with,
            read,
        } = self;
        let event =
            r#"(record (field "headers" (list (tuple string string))) (field "body" (list u8)))"#;
        let answer = "(result (result (list string)))";
        format!(
            r#"(component
              {outside}
              (type $event {event})
              (core module $module
                {inside}
                (memory (export "memory") {memory})
                (func (export "realloc") (param i32 i32 i32 i32) (result i32) i32.const 65536)
                (func (export "read") (param i32 i32 i32 i32) (result i32) {read}))
              (core instance $plugin (instantiate $module {with}))
              (func $read (param "event" $event) {answer}
                (canon lift (core func $plugin "read")
                  (memory (core memory $plugin "memory")) (realloc (core func $plugin "realloc"))))
              (component $interface
                (type $inner {event})
                (import "import-type-event" (type $event (eq $inner)))
                (import "read" (func $read (param "event" $event) {answer}))
                (export $outer "event" (type $inner))
                (export "read" (func $read) (func (param "event" $outer) {answer})))
              (instance $signals (instantiate $interface
                (with "import-type-event" (type $event)) (with "read" (func $read))))
              (export "fixes:plugin/signals@0.1.0" (instance $signals)))"#
        )
    }

    pub fn program(&self) -> Vec<u8> {
        binary(&self.text())
    }

    pub fn with_outside(outside: impl Into<String>) -> Vec<u8> {
        let outside = outside.into();
        Self {
            outside,
            ..Self::default()
        }
        .program()
    }

    pub fn with_inside(inside: impl Into<String>) -> Vec<u8> {
        let inside = inside.into();
        Self {
            inside,
            ..Self::default()
        }
        .program()
    }

    pub fn with_memory(memory: &'static str) -> Vec<u8> {
        Self {
            memory,
            ..Self::default()
        }
        .program()
    }
}

pub fn binary(text: &str) -> Vec<u8> {
    wat::parse_str(text).unwrap()
}
