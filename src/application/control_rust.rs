//! Lower the reachable portion of each control entry to a typed Rust state machine.
use super::{
    control::{Entry, Flow, Graph},
    library::{Import, for_each_import},
};
use crate::wire_schema::symbol;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    path::Path,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Overlay {
    format: String,
    entries: Vec<Binary>,
    #[serde(default)]
    functions: Vec<Function>,
    #[serde(default)]
    imports: Vec<Import>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binary {
    id: String,
    binary: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Function {
    operation: String,
    path: Vec<String>,
}

fn binary_name(name: &str) -> bool {
    name.as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

pub(super) fn emit(graph: &Graph, path: &Path, root: &Path) -> Result<(), String> {
    let bytes = crate::providers::read_input(path)?;
    let mut overlay: Overlay =
        serde_json::from_value(crate::providers::document(&bytes)?).map_err(|e| e.to_string())?;
    if overlay.format != "oddlang-control-rust-v1" {
        return Err("unsupported control Rust binding".into());
    }
    for_each_import(path, overlay.imports, |name, bytes| {
        let functions: Vec<Function> = serde_json::from_value(crate::providers::document(bytes)?)
            .map_err(|e| format!("{name}: {e}"))?;
        overlay.functions.extend(functions);
        Ok(())
    })?;
    let mut functions = BTreeMap::new();
    for f in overlay.functions {
        if f.path.len() < 2 || !f.path.iter().all(|part| symbol(part)) {
            return Err(format!("invalid function path for {}", f.operation));
        }
        if functions
            .insert(f.operation.clone(), f.path.join("::"))
            .is_some()
        {
            return Err(format!("duplicate function binding {}", f.operation));
        }
    }
    let operations: BTreeSet<_> = graph
        .entries
        .values()
        .map(|e| &e.factory)
        .chain(graph.nodes.values().map(|n| &n.operation))
        .collect();
    if let Some(id) = operations.iter().find(|id| !functions.contains_key(**id)) {
        return Err(format!("missing function binding {id}"));
    }
    if let Some(id) = functions.keys().find(|id| !operations.contains(id)) {
        return Err(format!("unused function binding {id}"));
    }
    let mut binaries = BTreeMap::new();
    let mut names = BTreeSet::new();
    for item in overlay.entries {
        if !binary_name(&item.binary) || !names.insert(item.binary.to_ascii_lowercase()) {
            return Err(format!("invalid or duplicate binary name {}", item.binary));
        }
        if binaries.insert(item.id.clone(), item.binary).is_some() {
            return Err(format!("duplicate binary binding {}", item.id));
        }
    }
    if !graph.entries.keys().eq(binaries.keys()) {
        return Err("bind exactly one binary for each graph entry".into());
    }
    let dir = root.join("bin");
    fs::create_dir(&dir).map_err(|e| e.to_string())?;
    for entry in graph.entries.values() {
        let src = render(graph, entry, &functions);
        fs::write(dir.join(format!("{}.rs", binaries[&entry.id])), src)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn render(graph: &Graph, entry: &Entry, functions: &BTreeMap<String, String>) -> String {
    let ids: BTreeMap<_, _> = graph.reachable[&entry.id]
        .iter()
        .enumerate()
        .map(|(i, id)| (id, i))
        .collect();
    let factory = &functions[&entry.factory];
    let mut out = format!(
        "fn main() -> ::std::process::ExitCode {{\n    let factory: fn() -> _ = ::{factory};\n    let mut context = factory();\n"
    );
    // A directly terminal entry needs only its factory and return operation.
    if matches!(&graph.nodes[&entry.entry].flow, Flow::Return {}) {
        let operation = &functions[&graph.nodes[&entry.entry].operation];
        writeln!(out,"    let call: fn(&mut _) -> ::std::process::ExitCode = ::{operation};\n    call(&mut context)\n}}").unwrap();
        return out;
    }
    out.push_str("    enum Node {\n");
    for index in ids.values() {
        writeln!(out, "        Step{index},").unwrap();
    }
    let start = ids[&entry.entry];
    writeln!(
        out,
        "    }}\n    let mut node = Node::Step{start};\n    loop {{\n        match node {{"
    )
    .unwrap();
    for (&id, index) in &ids {
        let node = &graph.nodes[id];
        let operation = &functions[&node.operation];
        writeln!(out, "            Node::Step{index} => {{").unwrap();
        match &node.flow {
            Flow::Effect { next } => {
                writeln!(out,"                let call: fn(&mut _) -> ::std::result::Result<(), ::std::process::ExitCode> = ::{operation};\n                if let Err(code) = call(&mut context) {{ return code; }}\n                node = Node::Step{};",ids[next]).unwrap();
            }
            Flow::Branch { yes, no } => {
                writeln!(out,"                let call: fn(&mut _) -> bool = ::{operation};\n                node = if call(&mut context) {{ Node::Step{} }} else {{ Node::Step{} }};",ids[yes],ids[no]).unwrap();
            }
            Flow::Return {} => {
                writeln!(out,"                let call: fn(&mut _) -> ::std::process::ExitCode = ::{operation};\n                return call(&mut context);").unwrap();
            }
        }
        out.push_str("            }\n");
    }
    out.push_str("        }\n    }\n}\n");
    out
}
