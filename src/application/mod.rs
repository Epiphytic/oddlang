//! Portable application dispatch and target-specific package bindings.
mod graph;
mod library;
mod report;
mod rust;

use std::{fs, path::Path};

pub fn check(graph: &Path) -> Result<(), String> {
    graph::Graph::load(graph).map(|_| ())
}

pub fn inspect(graph: &Path) -> Result<String, String> {
    report::inspect(&graph::Graph::load(graph)?)
}

pub fn build_rust(graph: &Path, binding: &Path, output: &Path) -> Result<(), String> {
    let graph = graph::Graph::load(graph)?;
    let source = rust::render(&graph, binding)?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stage = tempfile::tempdir_in(parent).map_err(|e| e.to_string())?;
    fs::write(stage.path().join("main.rs"), source).map_err(|e| e.to_string())?;
    crate::native_package::publish(stage.path(), output)
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let bytes = crate::providers::read_input(path)?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}
