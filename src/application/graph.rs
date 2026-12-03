use crate::wire_schema::iri;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    format: String,
    #[serde(default)]
    startup: Vec<Step>,
    routes: Vec<Route>,
    #[serde(default)]
    operations: Vec<Operation>,
    #[serde(default)]
    imports: Vec<super::library::Import>,
    unmatched: Rejection,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Route {
    pub argv: Vec<String>,
    pub operation: String,
    #[serde(default)]
    pub guards: Vec<Step>,
    #[serde(default)]
    pub transforms: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Step {
    pub operation: String,
    #[serde(default)]
    pub arguments: Vec<String>,
    pub on_error: Rejection,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Operation {
    id: String,
    #[serde(rename = "result")]
    _result: ResultType,
    pub on_success: Success,
    pub on_error: Rejection,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum ResultType {
    Text,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Success {
    #[serde(rename = "stdout")]
    _stdout: Output,
    pub exit: u8,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Output {
    ResultLine,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Rejection {
    pub stderr: Option<String>,
    pub error_prefix: Option<String>,
    pub exit: u8,
}

impl Rejection {
    fn validate(&self) -> Result<(), String> {
        if self.stderr.is_some() && self.error_prefix.is_some() {
            return Err("application rejection has two stderr sources".into());
        }
        Ok(())
    }
}

pub(super) struct Graph {
    pub startup: Vec<Step>,
    pub routes: Vec<Route>,
    pub operations: BTreeMap<String, Operation>,
    pub unmatched: Rejection,
}

impl Graph {
    pub(super) fn decode(path: &Path, bytes: &[u8]) -> Result<Self, String> {
        let mut doc: Document =
            serde_json::from_slice(bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        if doc.format != "oddlang-application-v1" || doc.routes.is_empty() {
            return Err("expected oddlang-application-v1 with at least one route".into());
        }
        doc.unmatched.validate()?;
        if doc.unmatched.error_prefix.is_some() {
            return Err("unmatched arguments have no provider error".into());
        }
        let imported = super::library::load(path, doc.imports)?;
        let inline = doc
            .operations
            .iter()
            .map(|op| op.id.clone())
            .collect::<BTreeSet<_>>();
        let mut operations = BTreeMap::new();
        for op in doc.operations.into_iter().chain(imported.operations) {
            iri(&op.id)?;
            if imported.transforms.contains_key(&op.id) {
                return Err(format!("conflicting result types for {}", op.id));
            }
            op.on_error.validate()?;
            if let Some(previous) = operations.insert(op.id.clone(), op) {
                return Err(format!("duplicate application operation {}", previous.id));
            }
        }
        doc.routes.sort_by(|a, b| a.argv.cmp(&b.argv));
        if doc
            .routes
            .windows(2)
            .any(|pair| pair[0].argv == pair[1].argv)
        {
            return Err("ambiguous application argument route".into());
        }
        let mut used = BTreeSet::new();
        for route in &doc.routes {
            if !operations.contains_key(&route.operation) {
                return Err(format!("unknown route operation {}", route.operation));
            }
            if route.argv.iter().any(|arg| arg.contains('\0')) {
                return Err("an argument cannot contain a NUL byte".into());
            }
            used.insert(route.operation.clone());
        }
        if !inline.is_subset(&used) {
            return Err("unreachable application operation".into());
        }
        let mut graph = Self {
            startup: doc.startup,
            routes: doc.routes,
            operations,
            unmatched: doc.unmatched,
        };
        let mut signatures = BTreeMap::new();
        for guard in graph.guards() {
            if imported.transforms.contains_key(&guard.operation) {
                return Err(format!("transform used as guard {}", guard.operation));
            }
            if !guard.arguments.is_empty() {
                return Err(format!("unexpected arguments on guard {}", guard.operation));
            }
            signatures.insert(&guard.operation, None);
        }
        for transform in graph.transforms() {
            let arity = transform.arguments.len();
            if imported
                .transforms
                .get(&transform.operation)
                .is_some_and(|expected| *expected != arity)
            {
                return Err(format!(
                    "incorrect argument count for {}",
                    transform.operation
                ));
            }
            let signature = Some(arity);
            if signatures
                .insert(&transform.operation, signature)
                .is_some_and(|prior| prior != signature)
            {
                return Err(format!(
                    "conflicting step types for {}",
                    transform.operation
                ));
            }
        }
        for step in graph.guards().chain(graph.transforms()) {
            iri(&step.operation)?;
            step.on_error.validate()?;
            if graph.operations.contains_key(&step.operation) {
                return Err(format!("conflicting result types for {}", step.operation));
            }
        }
        graph.operations.retain(|id, _| used.contains(id));
        Ok(graph)
    }

    pub fn guards(&self) -> impl Iterator<Item = &Step> {
        self.startup
            .iter()
            .chain(self.routes.iter().flat_map(|route| &route.guards))
    }

    pub fn transforms(&self) -> impl Iterator<Item = &Step> {
        self.routes.iter().flat_map(|route| &route.transforms)
    }
}
