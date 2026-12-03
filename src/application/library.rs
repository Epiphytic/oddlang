use super::graph::Operation;
use crate::{contracts::contained, providers::read_input, wire_schema::digest};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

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
    #[serde(default)]
    operations: Vec<Operation>,
    #[serde(default)]
    transforms: Vec<Transform>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Transform {
    id: String,
    parameters: Vec<String>,
    errors: Vec<String>,
}

#[derive(Default)]
pub(super) struct Exports {
    pub operations: Vec<Operation>,
    pub transforms: BTreeMap<String, usize>,
}

/// Read each confined module exactly once, after verifying its pin.
pub(super) fn for_each_import(
    graph: &Path,
    mut imports: Vec<Import>,
    mut consume: impl FnMut(&str, &[u8]) -> Result<(), String>,
) -> Result<(), String> {
    let base = graph
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    imports.sort_by(|a, b| a.path.cmp(&b.path));
    if imports.windows(2).any(|pair| pair[0].path == pair[1].path) {
        return Err("duplicate application library path".into());
    }
    for import in imports {
        let path = contained(base, &import.path)?;
        let bytes = read_input(&path)?;
        if digest(&bytes) != import.sha256 {
            return Err(format!(
                "application library digest mismatch for {}",
                import.path
            ));
        }
        consume(&import.path, &bytes)?;
    }
    Ok(())
}

pub(super) fn load(graph: &Path, imports: Vec<Import>) -> Result<Exports, String> {
    let mut exports = Exports::default();
    for_each_import(graph, imports, |name, bytes| {
        let library: Library =
            serde_json::from_slice(bytes).map_err(|error| format!("{name}: {error}"))?;
        if library.format != "oddlang-application-library-v1"
            || (library.operations.is_empty() && library.transforms.is_empty())
        {
            return Err(format!(
                "expected an application operation library at {}",
                name
            ));
        }
        exports.operations.extend(library.operations);
        for transform in library.transforms {
            crate::wire_schema::iri(&transform.id)?;
            for names in [&transform.parameters, &transform.errors] {
                if names.iter().any(String::is_empty)
                    || names.iter().collect::<BTreeSet<_>>().len() != names.len()
                {
                    return Err(format!("invalid transform declaration {}", transform.id));
                }
            }
            if exports
                .transforms
                .insert(transform.id.clone(), transform.parameters.len())
                .is_some()
            {
                return Err(format!("duplicate application transform {}", transform.id));
            }
        }
        Ok(())
    })?;
    Ok(exports)
}
