//! One call of a Plugin: its own store and instance, with limits on memory, time and the size of the answer.

use std::fmt;
use std::time::Duration;

use tokio::task::yield_now;
use tokio::time::timeout;
use tracing::instrument::WithSubscriber;
use tracing::subscriber::NoSubscriber;
use wasmtime::component::types::ComponentItem;
use wasmtime::component::{InstancePre, ResourceTable};
use wasmtime::{Engine, ResourceLimiter, Store, UpdateDeadline};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

use super::Fault;

mod bindings {
    wasmtime::component::bindgen!({
        path: "../wit",
        world: "signal-plugin",
        exports: { default: async },
    });
}

pub use bindings::SignalPluginPre;
pub use bindings::exports::fixes::plugin::signals::Event;

/// 64 MiB.
pub const MAX_MEMORY: usize = 64 << 20;
const MAX_TIME: Duration = Duration::from_secs(5);
/// 16 MiB for each copy from the Plugin to the server.
const MAX_COPY: usize = 16 << 20;
/// 64 KiB for each request.
const MAX_RANDOM_BYTES: u64 = 64 << 10;
/// Streams, timers and other things of WASI that the Plugin holds.
const MAX_RESOURCES: usize = 1_000;
/// Also the resources that the program defines itself, which are not in the table of WASI.
const MAX_HANDLES: usize = 100_000;

/// Wasmtime compares the type of `read` only at a call, and then each event would be a fault.
pub fn prepare(program: InstancePre<Guest>) -> wasmtime::Result<SignalPluginPre<Guest>> {
    let plugin = SignalPluginPre::new(program)?;
    let program = plugin.instance_pre();
    let component = program.component();
    let signals = component.get_export_index(None, "fixes:plugin/signals@0.1.0");
    let Some((ComponentItem::ComponentFunc(read), _)) =
        component.get_export(signals.as_ref(), "read")
    else {
        wasmtime::bail!("`read` is no function");
    };
    read.typecheck::<(&Event,), (Result<Vec<String>, ()>,)>(&program.instance_type())
        .map_err(|error| error.context("`read` has another type"))?;
    Ok(plugin)
}

pub async fn call(
    engine: &Engine,
    plugin: &SignalPluginPre<Guest>,
    event: &Event,
) -> Result<Vec<String>, Fault> {
    let mut store = Store::new(engine, Guest::new());
    store.limiter(|guest| guest);
    store.set_hostcall_fuel(MAX_COPY);
    store.set_max_component_handles(MAX_HANDLES);
    store.set_epoch_deadline(1);
    // Not the yield of wasmtime: Tokio would then look at its timers and sockets only after 61 turns.
    store.epoch_deadline_callback(|_| Ok(UpdateDeadline::YieldCustom(1, Box::pin(yield_now()))));
    let answer = async {
        let instance = plugin.instantiate_async(&mut store).await?;
        let signals = instance.fixes_plugin_signals();
        signals.call_read(&mut store, event).await
    };
    // Wasmtime logs values of the Plugin at the level TRACE.
    let answer = timeout(MAX_TIME, answer).with_subscriber(NoSubscriber::default());
    match answer.await {
        Ok(Ok(answer)) => answer.map_err(|()| Fault::Unreadable),
        Ok(Err(error)) => Err(error.into()),
        Err(_) => Err(Fault::TooMuchTime { limit: MAX_TIME }),
    }
}

/// What the server holds for one call.
pub struct Guest {
    wasi: WasiCtx,
    resources: ResourceTable,
}

impl Guest {
    fn new() -> Self {
        let mut resources = ResourceTable::new();
        resources.set_max_capacity(MAX_RESOURCES);
        // The builder gives no file, value, input, address or name lookup by default, and drops what the Plugin prints.
        let wasi = WasiCtx::builder()
            .allow_tcp(false)
            .allow_udp(false)
            .max_random_size(MAX_RANDOM_BYTES)
            .build();
        Self { wasi, resources }
    }
}

impl WasiView for Guest {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.resources,
        }
    }
}

/// The Plugin asked for more memory than this limit.
#[derive(Debug)]
pub struct MemoryLimit(pub usize);

impl fmt::Display for MemoryLimit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "more than {} bytes of memory", self.0)
    }
}

impl std::error::Error for MemoryLimit {}

/// NOTE: the pool has the same limit, but it only tells the Plugin that its memory did not grow.
impl ResourceLimiter for Guest {
    fn memory_growing(
        &mut self,
        _current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        if desired > MAX_MEMORY {
            return Err(MemoryLimit(MAX_MEMORY).into());
        }
        Ok(true)
    }

    /// The pool has the limit for tables.
    fn table_growing(
        &mut self,
        _current: usize,
        _desired: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        Ok(true)
    }
}
