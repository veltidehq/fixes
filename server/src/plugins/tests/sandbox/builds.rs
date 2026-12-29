//! Shapes of a program that Fixes refuses because of the memory for their build, and the turn of each build.

use std::time::Instant;

use super::MIB;
use super::load::{assert_no_plugin, load};
use super::programs::{Component, binary, test_plugin};
use crate::plugins::Sandbox;

#[tokio::test]
async fn a_block_or_a_function_that_gives_many_values_is_refused() {
    let part = "multi-value";
    let block = "(func (block (result i32 i32) i32.const 1 i32.const 2) drop drop)";
    assert_no_plugin(Component::with_inside(block), part).await;
    let function = "(func (result i32 i32) i32.const 1 i32.const 2)";
    // The same check of wasmtime, with another text.
    assert_no_plugin(Component::with_inside(function), "multiple values").await;
}

/// The program has 64 instances of components, a name of this length in its structure, and 2 MiB in a module.
fn with_name(length: usize) -> Vec<u8> {
    let name = "a".repeat(length);
    let data = "a".repeat(2 * MIB);
    let instances = "(instance (instantiate $named))".repeat(63);
    Component::with_outside(format!(
        r#"(core type (func)) (core module (data "{data}")) (component $named (type (enum "{name}"))) {instances}"#
    ))
}

#[tokio::test]
async fn the_structure_of_all_instances_has_at_most_one_mebibyte() {
    // All bytes of the structure but the name.
    let others = 470;
    let largest = MIB / 64 - others;
    assert_eq!(load(with_name(largest)).await, None);
    assert_no_plugin(with_name(largest + 1), "structure").await;
}

#[tokio::test]
async fn a_structure_without_instances_has_the_same_limit() {
    let name = "a".repeat(100_000);
    let types = format!(r#"(type (enum "{name}"))"#).repeat(11);
    assert_no_plugin(binary(&format!("(component {types})")), "structure").await;
}

#[tokio::test]
async fn the_bytes_of_a_function_times_its_variables_have_a_limit() {
    // The module of the component has a function with 4 parameters, and they count for each function.
    let function = |size: usize, locals: usize| {
        // Three bytes for the locals and their number, and one for the end.
        let instructions = "nop ".repeat(size - 4);
        let locals = "i32 ".repeat(locals);
        format!("(func (local {locals}) {instructions})")
    };
    // Each change of the type starts a new group of locals, with two bytes, and all groups count.
    let of_groups = |size: usize, groups: usize| {
        let instructions = "nop ".repeat(size - 2 - 2 * groups);
        let locals = "i32 i64 ".repeat(groups / 2);
        format!("(func (local {locals}) {instructions})")
    };
    // The parameters in another module do not count.
    let outside = format!(
        "(core module (type (func (param {}))))",
        "i32 ".repeat(1_000)
    );
    let program = |inside: String| {
        let outside = outside.clone();
        Component {
            outside,
            inside,
            ..Component::default()
        }
        .program()
    };
    // The limit is 4 MiB: 65,536 bytes times 60 locals and 4 parameters.
    assert_eq!(load(program(function(65_536, 60))).await, None);
    assert_eq!(load(program(of_groups(65_536, 60))).await, None);
    for inside in [
        function(65_536, 61),
        function(65_537, 60),
        of_groups(65_537, 60),
        format!(
            "(type (func (param i32 i32 i32 i32 i32))) {}",
            function(65_536, 60)
        ),
    ] {
        assert_no_plugin(program(inside), "variables").await;
    }
}

/// The build repeats the imports of a module for each of its instances: 21 KB needed more than 4 GB before this rule.
#[tokio::test]
async fn the_instances_of_modules_in_a_component_count_for_each_start() {
    let program = |modules: usize, starts: usize| {
        let modules = "(core instance (instantiate $empty))".repeat(modules);
        let starts = "(instance (instantiate $starts))".repeat(starts);
        Component::with_outside(format!(
            "(component $starts (core module $empty) {modules}) {starts}"
        ))
    };
    // The program has one instance of a module and one of a component more.
    assert_eq!(load(program(1, 6)).await, None);
    for (modules, starts, all) in [(1, 7, 9), (2, 3, 9), (8, 0, 9), (900, 98, 900)] {
        let cause = format!("it has {all} instances of modules");
        assert_no_plugin(program(modules, starts), &cause).await;
    }
}

/// The build of a refused program can need gigabytes, so a refusal takes much less time than a build.
#[tokio::test]
async fn a_program_is_refused_before_its_build() {
    let sandbox = Sandbox::new().unwrap();
    // The main module of the component is one more.
    let modules = |others: usize| {
        let module = format!("(core module {})", "(func)".repeat(200));
        Component::with_outside(module.repeat(others))
    };
    let (largest, refused) = (modules(7), modules(8));
    let start = Instant::now();
    assert!(sandbox.load(largest).await.is_ok());
    let build = start.elapsed();
    let start = Instant::now();
    assert!(sandbox.load(refused).await.is_err());
    let refusal = start.elapsed();
    assert!(refusal < build / 10, "{refusal:?} after {build:?}");
}

/// A build goes on when nobody waits for it any more, so the next one must wait for it.
#[tokio::test]
async fn a_build_waits_for_one_that_nobody_waits_for() {
    let (sandbox, long) = (Sandbox::new().unwrap(), test_plugin());
    let short = Component::default().program();
    let start = Instant::now();
    assert!(sandbox.load(long.clone()).await.is_ok());
    let long_time = start.elapsed();

    tokio::select! {
        biased;
        _ = sandbox.load(long) => panic!("the build ended at once"),
        () = std::future::ready(()) => {}
    }
    let start = Instant::now();
    assert!(sandbox.load(short).await.is_ok());
    let time = start.elapsed();
    // Alone, the short build needs less than a hundredth of the long one.
    assert!(time > long_time / 10, "{time:?} after {long_time:?}");
}
