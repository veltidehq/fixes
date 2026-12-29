//! Reads the numbers of a program before its build, because the build has no limits of its own.

use wasmtime::wasmparser::{
    BinaryReaderError, ComponentInstance, CompositeInnerType, FunctionBody, Instance, Parser,
    Payload, TypeSectionReader,
};

use super::Fault;
use super::engine::MAX_MODULE_INSTANCES;

/// 4 MiB.
const MAX_BYTES: usize = 4 << 20;
/// A program can start only 8 instances of modules. The memory of the build grows with the square of this number.
const MAX_MODULES: usize = 8;
/// In all modules together.
const MAX_FUNCTIONS: usize = 20_000;
/// 128 KiB, with the variables and the end of the function.
const MAX_FUNCTION_BYTES: usize = 128 << 10;
const MAX_COMPONENT_INSTANCES: usize = 100;
/// 1 MiB for the structure times the instances of components, because the build repeats it for each instance.
const MAX_STRUCTURE: usize = 1 << 20;
/// 4 MiB for the bytes of a function times its variables, because the build can need memory for each pair.
const MAX_BYTES_TIMES_VARIABLES: usize = 4 << 20;
/// The packages of WASI 0.2 that a program can import.
const PACKAGES: [&str; 6] = ["cli", "clocks", "filesystem", "io", "random", "sockets"];

pub fn check(program: &[u8]) -> Result<(), Fault> {
    if program.len() > MAX_BYTES {
        return Err(Fault::TooLarge {
            size: program.len(),
            limit: MAX_BYTES,
        });
    }
    // The numbers are for a component, so their cause would be wrong for a module.
    if Parser::is_core_wasm(program) {
        return Err(Fault::no_plugin("it is a module, not a component"));
    }
    let mut numbers = Numbers::default();
    for payload in Parser::new(0).parse_all(program) {
        let payload = payload.map_err(Fault::no_plugin)?;
        numbers.read(&payload).map_err(Fault::no_plugin)?;
        numbers.check()?;
    }
    Ok(())
}

#[derive(Default)]
struct Numbers {
    modules: usize,
    functions: usize,
    largest_function: usize,
    component_instances: usize,
    /// Of the program itself, without the ones of a component in it.
    module_instances: usize,
    /// As they are written in the components of the program. Each start of such a component repeats its own.
    module_instances_in_components: usize,
    /// The bytes of the sections of components, without modules, components in it and custom sections.
    structure: usize,
    /// The most parameters of a function type in the current module.
    most_parameters: usize,
    largest_bytes_times_variables: usize,
    /// The modules and components around the current place. The program itself is not in this list.
    around: Vec<Part>,
    has_component_in_component: bool,
    /// An import of the program that is not in `PACKAGES`.
    foreign_import: Option<String>,
}

enum Part {
    Module,
    Component,
}

impl Numbers {
    fn read(&mut self, payload: &Payload<'_>) -> Result<(), BinaryReaderError> {
        self.structure += self.structure_bytes(payload);
        match payload {
            Payload::ModuleSection { .. } => {
                self.modules += 1;
                self.around.push(Part::Module);
            }
            Payload::ComponentSection { .. } => {
                self.has_component_in_component |= self.is_in_component();
                self.around.push(Part::Component);
            }
            Payload::End(_) => {
                self.around.pop();
            }
            // Wasmtime refuses only a function or a resource that it does not know, and not the import itself.
            Payload::ComponentImportSection(imports) if self.around.is_empty() => {
                for import in imports.clone() {
                    let name = import?.name.name;
                    if !is_wasi_0_2(name) {
                        self.foreign_import = Some(name.to_owned());
                    }
                }
            }
            Payload::TypeSection(types) => self.most_parameters = most_parameters(types)?,
            Payload::FunctionSection(functions) => self.functions += functions.count() as usize,
            Payload::CodeSectionEntry(function) => {
                self.largest_function = self.largest_function.max(function.range().len());
                let product = self.bytes_times_variables(function)?;
                self.largest_bytes_times_variables =
                    self.largest_bytes_times_variables.max(product);
            }
            // The build copies all imports of a module for each instance, before wasmtime counts the instances.
            Payload::InstanceSection(instances) => {
                for instance in instances.clone() {
                    if matches!(instance?, Instance::Instantiate { .. }) {
                        if self.is_in_component() {
                            self.module_instances_in_components += 1;
                        } else {
                            self.module_instances += 1;
                        }
                    }
                }
            }
            Payload::ComponentInstanceSection(instances) => {
                for instance in instances.clone() {
                    if matches!(instance?, ComponentInstance::Instantiate { .. }) {
                        self.component_instances += 1;
                        self.has_component_in_component |= self.is_in_component();
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn structure_bytes(&self, payload: &Payload<'_>) -> usize {
        let is_in_module = matches!(self.around.last(), Some(Part::Module));
        match payload {
            Payload::ModuleSection { .. }
            | Payload::ComponentSection { .. }
            | Payload::CustomSection(_) => 0,
            _ if is_in_module => 0,
            _ => payload.as_section().map_or(0, |(_, range)| range.len()),
        }
    }

    /// The variables are the locals and the most parameters in the module, so the number is never too low.
    fn bytes_times_variables(
        &self,
        function: &FunctionBody<'_>,
    ) -> Result<usize, BinaryReaderError> {
        let mut variables = self.most_parameters;
        for group in function.get_locals_reader()? {
            let (count, _) = group?;
            variables = variables.saturating_add(count as usize);
        }
        Ok(function.range().len().saturating_mul(variables))
    }

    fn is_in_component(&self) -> bool {
        matches!(self.around.last(), Some(Part::Component))
    }

    /// Each instance of a component counts for each component, so the number is never too low.
    fn all_module_instances(&self) -> usize {
        let starts = self.component_instances.max(1);
        self.module_instances + self.module_instances_in_components.saturating_mul(starts)
    }

    fn check(&self) -> Result<(), Fault> {
        // Each level multiplies the instances of the next one.
        if self.has_component_in_component {
            return Err(Fault::no_plugin(
                "it has a component in a component, or one that starts another",
            ));
        }
        if let Some(name) = &self.foreign_import {
            let cause = format!("Fixes does not give its import `{name}`");
            return Err(Fault::no_plugin(cause));
        }
        for (name, number, limit) in [
            ("modules", self.modules, MAX_MODULES),
            ("functions", self.functions, MAX_FUNCTIONS),
            (
                "bytes in one function",
                self.largest_function,
                MAX_FUNCTION_BYTES,
            ),
            (
                "instances of components",
                self.component_instances,
                MAX_COMPONENT_INSTANCES,
            ),
            (
                "instances of modules",
                self.all_module_instances(),
                MAX_MODULE_INSTANCES as usize,
            ),
            (
                "bytes of structure in all instances",
                self.structure
                    .saturating_mul(self.component_instances.max(1)),
                MAX_STRUCTURE,
            ),
            (
                "as bytes times variables of one function",
                self.largest_bytes_times_variables,
                MAX_BYTES_TIMES_VARIABLES,
            ),
        ] {
            if number > limit {
                let cause = format!("it has {number} {name}, but the limit is {limit}");
                return Err(Fault::no_plugin(cause));
            }
        }
        Ok(())
    }
}

/// For example `wasi:io/poll@0.2.6`.
fn is_wasi_0_2(import: &str) -> bool {
    let name = import.strip_prefix("wasi:");
    let parts = name.and_then(|name| name.split_once('/'));
    parts.is_some_and(|(package, interface)| {
        let version = interface.split_once('@').map(|(_, version)| version);
        PACKAGES.contains(&package) && version.is_some_and(|version| version.starts_with("0.2."))
    })
}

fn most_parameters(types: &TypeSectionReader<'_>) -> Result<usize, BinaryReaderError> {
    let mut most = 0;
    for group in types.clone() {
        for of_group in group?.types() {
            if let CompositeInnerType::Func(function) = &of_group.composite_type.inner {
                most = most.max(function.params().len());
            }
        }
    }
    Ok(most)
}
