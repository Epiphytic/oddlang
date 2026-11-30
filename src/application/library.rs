use super::graph::Operation;
use crate::{contracts::contained, providers::read_input, wire_schema::digest};
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Import {
    path: String,
    sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Library {
    format: String,
    operations: Vec<Operation>,
}

pub(super) fn load(graph: &Path, mut imports: Vec<Import>) -> Result<Vec<Operation>, String> {
    if imports.is_empty() {
        return Ok(Vec::new());
    }
    let base = graph
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    imports.sort_by(|a, b| a.path.cmp(&b.path));
    if imports.windows(2).any(|pair| pair[0].path == pair[1].path) {
        return Err("duplicate application library path".into());
    }
    let mut exports = Vec::new();
    for import in imports {
        let path = contained(base, &import.path)?;
        let bytes = read_input(&path)?;
        if digest(&bytes) != import.sha256 {
            return Err(format!(
                "application library digest mismatch for {}",
                import.path
            ));
        }
        let library: Library =
            serde_json::from_slice(&bytes).map_err(|error| format!("{}: {error}", import.path))?;
        if library.format != "oddlang-application-library-v1" || library.operations.is_empty() {
            return Err(format!(
                "expected an application operation library at {}",
                import.path
            ));
        }
        exports.extend(library.operations);
    }
    Ok(exports)
}
