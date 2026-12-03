//! Portable application dispatch and target-specific package bindings.
mod control;
mod control_rust;
mod graph;
mod library;
mod report;
mod rust;

use std::{fs, path::Path};

enum Application {
    Dispatch(graph::Graph),
    Control(control::Graph),
}
impl Application {
    fn load(path: &Path) -> Result<Self, String> {
        #[derive(serde::Deserialize)]
        struct Header {
            format: String,
        }
        let bytes = crate::providers::read_input(path)?;
        let header: Header =
            serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        match header.format.as_str() {
            "oddlang-application-v1" => graph::Graph::decode(path, &bytes).map(Self::Dispatch),
            "oddlang-control-application-v1" => {
                control::Graph::decode(path, &bytes).map(Self::Control)
            }
            other => Err(format!("unsupported application format {other}")),
        }
    }
}
pub fn check(graph: &Path) -> Result<(), String> {
    Application::load(graph).map(|_| ())
}
pub fn inspect(graph: &Path) -> Result<String, String> {
    match Application::load(graph)? {
        Application::Dispatch(graph) => report::inspect(&graph),
        Application::Control(graph) => graph.inspect(),
    }
}
pub fn build_rust(graph: &Path, binding: &Path, output: &Path) -> Result<(), String> {
    let graph = Application::load(graph)?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stage = tempfile::tempdir_in(parent).map_err(|e| e.to_string())?;
    match graph {
        Application::Dispatch(graph) => {
            fs::write(stage.path().join("main.rs"), rust::render(&graph, binding)?)
                .map_err(|e| e.to_string())?
        }
        Application::Control(graph) => control_rust::emit(&graph, binding, stage.path())?,
    }
    crate::native_package::publish(stage.path(), output)
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let bytes = crate::providers::read_input(path)?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}
