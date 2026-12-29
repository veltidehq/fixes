//! What Fixes refuses as a Plugin when it loads a program. Each limit has its largest program that loads.

use super::programs::{Component, binary};
use super::{MIB, Server};
use crate::plugins::{Fault, Sandbox};

/// Proves that the component of the other tests has no mistake of its own.
#[tokio::test]
async fn a_component_without_the_help_of_rust_is_a_plugin() {
    let server = Server::with(Component::default().program()).await;
    assert!(server.call("").await.unwrap().is_empty());
}

pub async fn load(program: Vec<u8>) -> Option<Fault> {
    Sandbox::new().unwrap().load(program).await.err()
}

/// The program is refused, and the cause has this part.
pub async fn assert_no_plugin(program: Vec<u8>, part: &str) {
    match load(program).await {
        Some(Fault::NotAPlugin { cause }) => assert!(cause.contains(part), "{part}: {cause}"),
        other => panic!("{part}: {other:?}"),
    }
}

#[tokio::test]
async fn bytes_that_are_no_component_are_refused() {
    let text = Component::default().text().into_bytes();
    let mut cut = Component::default().program();
    cut.pop();
    // Above 1 MiB, the limit for the structure, which must not be the cause here.
    let large_module = format!(r#"(module (memory 32) (data "{}"))"#, "a".repeat(2 * MIB));
    for (program, part) in [
        (Vec::new(), "unexpected end"),
        (b"hello, I am a Plugin".to_vec(), "magic"),
        (text, "magic"),
        (cut, "unexpected end"),
        (binary("(module)"), "not a component"),
        (binary(&large_module), "not a component"),
    ] {
        assert_no_plugin(program, part).await;
    }
}

#[tokio::test]
async fn a_component_without_the_interface_is_refused() {
    let part = "fixes:plugin/signals@0.1.0";
    assert_no_plugin(binary("(component)"), part).await;
    let text = Component::default().text();
    let later = text.replace("signals@0.1.0", "signals@0.2.0");
    assert_no_plugin(binary(&later), part).await;
}

#[tokio::test]
async fn a_component_whose_read_is_not_the_one_of_the_interface_is_refused() {
    let answer = "(result (result (list string)))";
    let text = Component::default().text();
    let without_error = text.replace(answer, "(result (list string))");
    assert_no_plugin(binary(&without_error), "`read` has another type").await;
    let no_function = r#"(component (type $read (list string))
        (instance $signals (export "read" (type $read)))
        (export "fixes:plugin/signals@0.1.0" (instance $signals)))"#;
    assert_no_plugin(binary(no_function), "`read` is no function").await;
}

#[tokio::test]
async fn a_program_loads_after_a_refused_one() {
    let sandbox = Sandbox::new().unwrap();
    assert!(sandbox.load(with_size(4 * MIB + 1)).await.is_err());
    let good = sandbox.load(Component::default().program());
    let loaded = tokio::time::timeout(std::time::Duration::from_secs(60), good).await;
    assert!(loaded.unwrap().is_ok());
}

fn import(name: &str, item: &str) -> Vec<u8> {
    Component::with_outside(format!(r#"(import "{name}" {item})"#))
}

#[tokio::test]
async fn an_import_that_is_not_wasi_0_2_is_refused() {
    let random = r#"(instance (export "get-random-u64" (func (result u64))))"#;
    assert_eq!(load(import("wasi:random/random@0.2.0", random)).await, None);

    let http = r#"(instance (export "fields" (type (sub resource))))"#;
    for (name, item) in [
        ("wasi:random/random@0.3.0", random),
        ("wasi:http/types@0.2.0", http),
        ("fixes:plugin/secrets@0.1.0", random),
        ("run", "(func)"),
        // Nothing to call, so wasmtime alone takes them.
        ("other:host/api@1.0.0", "(instance)"),
        ("wasi:http/types@0.2.0", "(instance)"),
        ("wasi:random/random@0.3.0", "(instance)"),
        ("wasi:random/random", "(instance)"),
        ("wasi:random/random@0.20.0", "(instance)"),
        ("other:random/random@0.2.0", "(instance)"),
        ("level", "(type (sub resource))"),
    ] {
        assert_no_plugin(import(name, item), name).await;
    }

    // One wrong import is enough, after a good one and before it. With one type for both, they are in one section.
    let good = r#"(import "wasi:random/random@0.2.0" (instance (type $empty)))"#;
    let wrong = r#"(import "other:host/api@1.0.0" (instance (type $empty)))"#;
    for [first, second] in [[good, wrong], [wrong, good]] {
        let imports = format!("(type $empty (instance)) {first} {second}");
        assert_no_plugin(Component::with_outside(imports), "other:host/api@1.0.0").await;
    }
}

#[tokio::test]
async fn a_memory_that_the_limit_cannot_count_is_refused() {
    let shared = Component::with_outside("(core module (memory 1 2 shared))");
    assert_no_plugin(shared, "threads").await;
    let of_64_bits = Component::with_outside("(core module (memory i64 1))");
    assert_no_plugin(of_64_bits, "memory64").await;

    assert_no_plugin(Component::with_inside("(memory 1)"), "memories").await;
    let other_module = "(core module $other (memory 1)) (core instance (instantiate $other))";
    assert_no_plugin(Component::with_outside(other_module), "memories").await;
}

/// Objects of WebAssembly need a second memory, and tasks more than one stack. Each call has one of both in the pool.
#[tokio::test]
async fn a_program_that_takes_the_place_of_another_call_is_refused() {
    let objects = Component::with_inside("(table 1 externref)");
    assert_no_plugin(objects, "gc").await;
    let exception = Component::with_inside("(tag $a) (func (throw $a))");
    assert_no_plugin(exception, "GC").await;
    let tasks = Component::with_outside("(core func (canon waitable-set.new))");
    assert_no_plugin(tasks, "async").await;
}

#[tokio::test]
async fn a_memory_or_a_table_that_starts_above_its_limit_is_refused() {
    // Pages of 64 KiB.
    let largest = Server::with(Component::with_memory("1024")).await;
    assert!(largest.call("").await.unwrap().is_empty());
    assert_no_plugin(Component::with_memory("1025"), "memory").await;

    let table = |entries: usize| Component::with_inside(format!("(table {entries} funcref)"));
    assert_eq!(load(table(20_000)).await, None);
    assert_no_plugin(table(20_001), "table").await;
}

#[tokio::test]
async fn a_program_has_at_most_8_tables() {
    let tables = |all: usize| Component::with_inside("(table 1 funcref)".repeat(all));
    assert_eq!(load(tables(8)).await, None);
    assert_no_plugin(tables(9), "tables").await;

    let in_two_modules = |others: usize| {
        let others = "(table 1 funcref)".repeat(others);
        Component {
            outside: format!("(core module $other {others}) (core instance (instantiate $other))"),
            inside: "(table 1 funcref)".to_owned(),
            ..Component::default()
        }
        .program()
    };
    assert_eq!(load(in_two_modules(7)).await, None);
    assert_no_plugin(in_two_modules(8), "tables").await;
}

/// The program with an empty section at its end, so that it has this size.
fn with_size(size: usize) -> Vec<u8> {
    let mut program = Component::default().program();
    let rest = size - program.len() - 6;
    // The kind of the section, then the length in five parts of seven bits.
    program.push(0);
    program.extend((0..5).map(|part| {
        let bits = (rest >> (7 * part)) & 0x7f;
        let more = if part < 4 { 0x80 } else { 0 };
        u8::try_from(bits | more).unwrap()
    }));
    program.resize(size, 0);
    program
}

#[tokio::test]
async fn a_program_has_at_most_four_mebibytes() {
    let limit = 4 * MIB;
    assert_eq!(load(with_size(limit)).await, None);
    let size = limit + 1;
    let expected = Some(Fault::TooLarge { size, limit });
    assert_eq!(load(with_size(size)).await, expected);
    // The size comes first: Fixes does not read a program that is too large.
    let expected = Some(Fault::TooLarge { size, limit });
    assert_eq!(load(vec![b'a'; size]).await, expected);
}

/// The component has two functions. The others are in another module, because the limit is for all of them.
#[tokio::test]
async fn a_program_has_at_most_20_000_functions() {
    let functions = |all: usize| {
        let others = "(func)".repeat(all - 2);
        Component::with_outside(format!("(core module {others})"))
    };
    assert_eq!(load(functions(20_000)).await, None);
    assert_no_plugin(functions(20_001), "functions").await;
}

#[tokio::test]
async fn a_function_has_at_most_128_kibibytes() {
    // One byte each for the number of variables, each instruction, and the end.
    let function = |size: usize| {
        let instructions = "nop ".repeat(size - 2);
        Component::with_inside(format!("(func {instructions})"))
    };
    assert_eq!(load(function(131_072)).await, None);
    assert_no_plugin(function(131_073), "function").await;
}

/// The main module of the component is one, and a module in another component counts too.
#[tokio::test]
async fn a_program_has_at_most_8_modules() {
    let modules = |others: usize| {
        let others = "(core module)".repeat(others);
        Component::with_outside(format!("(core module) (component {others})"))
    };
    assert_eq!(load(modules(6)).await, None);
    assert_no_plugin(modules(7), "9 modules").await;
}

#[tokio::test]
async fn a_program_has_at_most_8_instances_of_modules() {
    let instances = |all: usize| {
        let others = "(core instance (instantiate $empty))".repeat(all - 1);
        Component::with_outside(format!("(core module $empty) {others}"))
    };
    assert_eq!(load(instances(8)).await, None);
    // The text of Fixes: wasmtime has the same limit, but it counts only after the build.
    assert_no_plugin(instances(9), "it has 9 instances of modules").await;
}

/// Wasmtime needs 16 bytes for each global, and some more for the instance itself.
#[tokio::test]
async fn an_instance_has_at_most_one_mebibyte_of_state() {
    let globals = |count: usize| Component::with_inside("(global i64 (i64.const 0))".repeat(count));
    assert_eq!(load(globals(65_000)).await, None);
    assert_no_plugin(globals(65_536), "instance").await;

    // All instances together have the same limit.
    let in_two_modules = |count: usize| {
        let globals = "(global i64 (i64.const 0))".repeat(count);
        Component {
            outside: format!("(core module $other {globals}) (core instance (instantiate $other))"),
            inside: globals,
            ..Component::default()
        }
        .program()
    };
    assert_eq!(load(in_two_modules(32_000)).await, None);
    assert_no_plugin(in_two_modules(33_000), "aggregated").await;
}

/// The component has one instance of a component, for its interface.
#[tokio::test]
async fn a_program_has_at_most_100_instances_of_components() {
    let instances = |all: usize| {
        let others = "(instance (instantiate $empty))".repeat(all - 1);
        Component::with_outside(format!("(component $empty) {others}"))
    };
    assert_eq!(load(instances(100)).await, None);
    assert_no_plugin(instances(101), "instances").await;
    // Such an instance only gives names to things, and starts nothing.
    let names = r#"(instance (export "byte" (type $byte)))"#.repeat(150);
    let names = Component::with_outside(format!("(type $byte u8) {names}"));
    assert_eq!(load(names).await, None);
}

/// Without this rule, each level multiplies the instances of the next one, and the build needs gigabytes.
#[tokio::test]
async fn a_component_in_a_component_has_and_starts_no_other() {
    let part = "component in";
    assert_no_plugin(Component::with_outside("(component (component))"), part).await;
    let starts = "(component $empty)
        (component (alias outer 1 $empty (component $inner)) (instance (instantiate $inner)))";
    assert_no_plugin(Component::with_outside(starts), part).await;
}

/// Such a name comes from the program, and somebody reads the cause. The name has signs of two bytes.
#[tokio::test]
async fn a_cause_has_at_most_500_signs() {
    let name = "é".repeat(2_000);
    let import = Component::with_inside(format!(r#"(import "{name}" "a" (func))"#));
    match load(import).await {
        Some(Fault::NotAPlugin { cause }) => assert_eq!(cause.chars().count(), 500, "{cause}"),
        other => panic!("{other:?}"),
    }
}
