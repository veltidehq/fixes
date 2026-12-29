//! Starts wasmtime with the limits that it checks at the load of a program, and the clock that interrupts a call.

use std::thread;
use std::time::Duration;

use wasmtime::{Config, Engine, PoolingAllocationConfig};

use super::guest::MAX_MEMORY;
use super::{Fault, no_engine};

pub const MAX_MODULE_INSTANCES: u32 = 8;
const MAX_TABLES: u32 = 8;
const MAX_TABLE_ENTRIES: usize = 20_000;
/// 1 MiB.
const MAX_INSTANCE_STATE: usize = 1 << 20;
/// 512 KiB for the calls inside a Plugin.
const MAX_STACK: usize = 512 << 10;
/// How long a call can compute before other work gets its turn.
pub const TURN: Duration = Duration::from_millis(10);

pub fn start(calls: u32) -> Result<Engine, Fault> {
    let mut pool = PoolingAllocationConfig::default();
    pool.total_component_instances(calls)
        .total_core_instances(calls * MAX_MODULE_INSTANCES)
        .total_memories(calls)
        .total_tables(calls * MAX_TABLES)
        .total_stacks(calls)
        .max_core_instances_per_component(MAX_MODULE_INSTANCES)
        .max_memories_per_component(1)
        .max_tables_per_component(MAX_TABLES)
        // The default is one, also when the component may have more.
        .max_tables_per_module(MAX_TABLES)
        .max_component_instance_size(MAX_INSTANCE_STATE)
        .max_core_instance_size(MAX_INSTANCE_STATE)
        .max_memory_size(MAX_MEMORY)
        .table_elements(MAX_TABLE_ENTRIES);

    let mut config = Config::new();
    config
        .allocation_strategy(pool)
        .epoch_interruption(true)
        .max_wasm_stack(MAX_STACK)
        // Nothing of an event may stay for the next call, also not after a mistake of the compiler.
        .async_stack_zeroing(true)
        // The limit of the memory does not see shared memory.
        .wasm_threads(false)
        .wasm_memory64(false)
        // Without this, a small program can need much memory for its build.
        .wasm_multi_value(false)
        // So the memory for the build of each function does not add up.
        .parallel_compilation(false)
        // Each of these two can take a place of another call: a second memory, or a second stack.
        .gc_support(false)
        .concurrency_support(false);
    let engine = Engine::new(&config).map_err(no_engine)?;
    interrupt_calls(&engine)?;
    Ok(engine)
}

/// A thread and not a task, because Plugins can hold all threads that run tasks. It ends when the engine is gone.
fn interrupt_calls(engine: &Engine) -> Result<(), Fault> {
    let engine = engine.weak();
    let turns = move || {
        while let Some(engine) = engine.upgrade() {
            engine.increment_epoch();
            drop(engine);
            thread::sleep(TURN);
        }
    };
    let thread = thread::Builder::new().name("plugin-turns".to_owned());
    thread.spawn(turns).map(drop).map_err(no_engine)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use wasmtime::{Instance, Module, Store, Trap};

    use super::*;

    /// A thread that keeps the engine would also keep the memory of all calls.
    #[test]
    fn the_thread_does_not_keep_the_engine() {
        let engine = start(1).unwrap();
        let seen = engine.weak();
        interrupt_one_call(&engine);
        drop(engine);
        let start = Instant::now();
        while seen.upgrade().is_some() {
            assert!(start.elapsed() < TURN * 1_000, "the thread has the engine");
            thread::sleep(TURN);
        }
    }

    /// Both settings change no answer, so no call can show that one is missing.
    #[test]
    fn a_build_uses_one_thread_and_a_call_gets_a_clean_stack() {
        let engine = start(1).unwrap();
        assert!(!engine.get_parallel_compilation());
        assert!(engine.get_async_stack_zeroing());
    }

    /// Only the thread can end this call, so it had its first turn.
    fn interrupt_one_call(engine: &Engine) {
        let endless = r#"(module (func (export "endless") (loop (br 0))))"#;
        let module = Module::new(engine, wat::parse_str(endless).unwrap()).unwrap();
        let mut store = Store::new(engine, ());
        store.set_epoch_deadline(1);
        let instance = Instance::new(&mut store, &module, &[]).unwrap();
        let call = instance.get_typed_func::<(), ()>(&mut store, "endless");
        let error = call.unwrap().call(&mut store, ()).unwrap_err();
        assert_eq!(error.downcast_ref(), Some(&Trap::Interrupt));
    }
}
