//! Portable control graph and definite-assignment validation.
use super::library::{Import, for_each_import};
use crate::wire_schema::iri;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    format: String,
    entries: Vec<Entry>,
    imports: Vec<Import>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    pub id: String,
    pub factory: String,
    pub entry: String,
    #[serde(default)]
    pub provides: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Library {
    format: String,
    nodes: Vec<Node>,
}
#[derive(Deserialize, Serialize)]
pub(super) struct Node {
    pub id: String,
    pub operation: String,
    #[serde(default)]
    pub reads: Vec<String>,
    #[serde(default)]
    pub writes: Vec<String>,
    #[serde(flatten)]
    pub flow: Flow,
}
#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Flow {
    Effect { next: String },
    Branch { yes: String, no: String },
    Return {},
}
impl Flow {
    fn targets(&self) -> impl Iterator<Item = &String> {
        let targets = match self {
            Self::Effect { next } => [Some(next), None],
            Self::Branch { yes, no } => [Some(yes), Some(no)],
            Self::Return {} => [None, None],
        };
        targets.into_iter().flatten()
    }
    fn signature(&self) -> &'static str {
        match self {
            Self::Effect { .. } => "effect",
            Self::Branch { .. } => "branch",
            Self::Return {} => "return",
        }
    }
}
pub(super) struct Graph {
    pub entries: BTreeMap<String, Entry>,
    pub nodes: BTreeMap<String, Node>,
    pub reachable: BTreeMap<String, BTreeSet<String>>,
}

fn parse<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    serde_json::from_value(crate::providers::document(bytes)?).map_err(|e| e.to_string())
}
fn facts(values: &mut [String]) -> Result<(), String> {
    values.sort();
    for value in values.iter() {
        iri(value)?;
    }
    if let Some(pair) = values.windows(2).find(|pair| pair[0] == pair[1]) {
        return Err(format!("duplicate data identity {}", pair[0]));
    }
    Ok(())
}

impl Graph {
    pub fn decode(path: &Path, bytes: &[u8]) -> Result<Self, String> {
        let doc: Document = parse(bytes)?;
        if doc.format != "oddlang-control-application-v1" || doc.entries.is_empty() {
            return Err("control graph requires at least one entry".into());
        }
        let mut nodes = BTreeMap::new();
        for_each_import(path, doc.imports, |name, bytes| {
            let lib: Library = parse(bytes).map_err(|e| format!("{name}: {e}"))?;
            if lib.format != "oddlang-control-library-v1" || lib.nodes.is_empty() {
                return Err(format!("invalid control library {name}"));
            }
            for mut node in lib.nodes {
                iri(&node.id)?;
                iri(&node.operation)?;
                facts(&mut node.reads)?;
                facts(&mut node.writes)?;
                if let Some(prev) = nodes.insert(node.id.clone(), node) {
                    return Err(format!("duplicate control node {}", prev.id));
                }
            }
            Ok(())
        })?;
        let mut entries = BTreeMap::new();
        for mut entry in doc.entries {
            iri(&entry.id)?;
            iri(&entry.factory)?;
            facts(&mut entry.provides)?;
            if nodes.contains_key(&entry.id) {
                return Err(format!(
                    "duplicate control entry/node identity {}",
                    entry.id
                ));
            }
            if !nodes.contains_key(&entry.entry) {
                return Err(format!("unknown entry node {}", entry.entry));
            }
            if let Some(prev) = entries.insert(entry.id.clone(), entry) {
                return Err(format!("duplicate control entry {}", prev.id));
            }
        }
        let factories: BTreeSet<_> = entries
            .values()
            .map(|entry| entry.factory.as_str())
            .collect();
        if let Some(node) = nodes
            .values()
            .find(|n| factories.contains(n.operation.as_str()))
        {
            return Err(format!(
                "conflicting factory and node signature for {}",
                node.operation
            ));
        }
        let order = topological(&nodes)?;
        let mut reachable = BTreeMap::new();
        let mut used = BTreeSet::new();
        let mut signatures = BTreeMap::new();
        for entry in entries.values() {
            let mut input: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::from([(
                entry.entry.as_str(),
                entry.provides.iter().map(String::as_str).collect(),
            )]);
            let mut path_nodes = BTreeSet::new();
            for &id in &order {
                let Some(mut available) = input.remove(id) else {
                    continue;
                };
                let node = &nodes[id];
                let sig = node.flow.signature();
                if signatures
                    .insert((&entry.factory, &node.operation), sig)
                    .is_some_and(|prev| prev != sig)
                {
                    return Err(format!(
                        "conflicting callable signature for {} in {}",
                        node.operation, entry.factory
                    ));
                }
                if let Some(missing) = node
                    .reads
                    .iter()
                    .find(|fact| !available.contains(fact.as_str()))
                {
                    return Err(format!(
                        "{} reads {missing} before assignment on every path from {}",
                        node.id, entry.id
                    ));
                }
                path_nodes.insert(id.to_owned());
                used.insert(id);
                available.extend(node.writes.iter().map(String::as_str));
                for successor in node.flow.targets() {
                    input
                        .entry(successor)
                        .and_modify(|incoming| incoming.retain(|fact| available.contains(fact)))
                        .or_insert_with(|| available.clone());
                }
            }
            reachable.insert(entry.id.clone(), path_nodes);
        }
        if let Some(unused) = nodes.keys().find(|id| !used.contains(id.as_str())) {
            return Err(format!("unreachable control node {unused}"));
        }
        Ok(Self {
            entries,
            nodes,
            reachable,
        })
    }
    pub fn inspect(&self) -> Result<String, String> {
        let report = json!({"format":"oddlang-control-report-v1","entries":self.entries.values().collect::<Vec<_>>(),"nodes":self.nodes.values().collect::<Vec<_>>(),"reachable":self.reachable});
        serde_json::to_string_pretty(&report).map_err(|e| e.to_string())
    }
}

fn topological(nodes: &BTreeMap<String, Node>) -> Result<Vec<&str>, String> {
    let mut incoming: BTreeMap<&str, usize> = nodes.keys().map(|id| (id.as_str(), 0)).collect();
    for node in nodes.values() {
        for target in node.flow.targets() {
            *incoming
                .get_mut(target.as_str())
                .ok_or_else(|| format!("{} targets unknown node {target}", node.id))? += 1;
        }
    }
    let mut ready: BTreeSet<&str> = incoming
        .iter()
        .filter_map(|(&id, &count)| (count == 0).then_some(id))
        .collect();
    let mut order = Vec::new();
    while let Some(id) = ready.pop_first() {
        order.push(id);
        for next in nodes[id].flow.targets() {
            let count = incoming
                .get_mut(next.as_str())
                .expect("target checked above");
            *count -= 1;
            if *count == 0 {
                ready.insert(next.as_str());
            }
        }
    }
    if order.len() != nodes.len() {
        return Err("cycle in control graph".into());
    }
    Ok(order)
}
