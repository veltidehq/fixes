//! The Plugin Interface in Rust. A Plugin fills `Guest` and calls `fixes_plugin::export!`.
// NOTE: only generated code, in a crate of its own: the lint `unsafe_code` ignores it when a Plugin calls the macro from there.

wit_bindgen::generate!({
    path: "../../wit",
    world: "signal-plugin",
    pub_export_macro: true,
    default_bindings_module: "fixes_plugin",
});
