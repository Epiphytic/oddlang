use crate::{
    contracts::{normal, verified},
    wire_schema::{digest, iri},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

type Names<T> = BTreeMap<String, T>;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Suite {
    format: String,
    id: String,
    contract: Pin,
    roles: Vec<String>,
    complete: bool,
    cases: Vec<Template>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pin {
    path: String,
    sha256: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Contract {
    format: String,
    roles: Names<Vec<String>>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Template {
    id: String,
    role: String,
    covers: Vec<String>,
    #[serde(default)]
    axes: Names<Vec<String>>,
    steps: Vec<Value>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    pub role: String,
    pub covers: Vec<String>,
    pub steps: Vec<Step>,
}
#[derive(Deserialize, Serialize)]
pub struct Step {
    pub id: String,
    #[serde(flatten)]
    pub action: Action,
}
#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Action {
    Start {
        artifact: String,
        #[serde(default)]
        argv: Vec<String>,
        #[serde(default)]
        env: Names<String>,
        #[serde(default)]
        cwd: Option<String>,
    },
    Ready {
        process: String,
        channel: Channel,
        prefix: Bytes,
        #[serde(rename = "timeoutMs")]
        timeout_ms: u64,
    },
    Stream {
        from: String,
        to: String,
    },
    Finish {
        process: String,
    },
    Cancel {
        process: String,
    },
    ReplaceArgument {
        path: String,
        operation: String,
        index: usize,
        value: String,
        matches: usize,
    },
    Append {
        path: String,
        bytes: Bytes,
    },
    Build {
        provider: String,
        graph: String,
    },
    InvokeBuilt {
        build: String,
        argv: Vec<String>,
    },
    Observe {
        provider: String,
        input: Bytes,
        expected: Bytes,
    },
    Copy {
        artifact: String,
        to: String,
    },
    Omit {
        path: String,
    },
    Invoke {
        artifact: String,
        #[serde(default)]
        at: Option<String>,
        #[serde(default)]
        cwd: Option<String>,
        #[serde(default)]
        argv: Vec<String>,
        #[serde(default)]
        env: Names<String>,
        #[serde(default)]
        stdin: Bytes,
    },
    Expect {
        actual: String,
        status: ExpectedStatus,
        stdout: Bytes,
        stderr: Bytes,
    },
    Compare {
        actual: String,
        reference: String,
    },
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Stdout,
    Stderr,
}

#[derive(Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum ExpectedStatus {
    Exit(i32),
    Signal { signal: i32 },
}
#[derive(Default, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Bytes {
    Text(String),
    Fixture {
        fixture: String,
    },
    #[serde(skip)]
    #[default]
    Empty,
}
#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Candidate,
    Reference,
    Fixture,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub path: PathBuf,
    pub sha256: String,
    pub role: Role,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Build {
    pub manifest: String,
    pub lock: String,
    pub overlay: String,
    pub cargo: String,
    pub source_dir: String,
    pub binary: String,
    pub target: Option<String>,
    #[serde(default)]
    pub env: Names<String>,
    pub timeout_ms: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observer {
    pub capability: String,
    pub version: String,
    pub registry: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Bindings {
    format: String,
    pub artifacts: Names<Artifact>,
    #[serde(default)]
    pub builds: Names<Build>,
    #[serde(default)]
    pub observers: Names<Observer>,
    #[serde(default = "deadline")]
    pub timeout_ms: u64,
    #[serde(default = "capture")]
    pub capture_limit: usize,
}
fn deadline() -> u64 {
    10000
}
fn capture() -> usize {
    1024 * 1024
}
pub struct Checked {
    pub inventory: Value,
    pub cases: Vec<Case>,
    pub bindings: Bindings,
    pub root: PathBuf,
}
pub fn parent(p: &Path) -> &Path {
    p.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}
fn load<T: serde::de::DeserializeOwned>(p: &Path) -> Result<(T, String), String> {
    let bytes = fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok((
        serde_json::from_value(crate::providers::document(&bytes)?)
            .map_err(|e| format!("{}: {e}", p.display()))?,
        digest(&bytes),
    ))
}
fn distinct(items: &[String]) -> bool {
    items.iter().collect::<BTreeSet<_>>().len() == items.len()
}
fn substitute(value: &mut Value, axes: &Names<String>) -> Result<(), String> {
    match value {
        Value::String(s) => {
            let mut rest = s.as_str();
            let mut out = String::new();
            while let Some((literal, tail)) = rest.split_once("${") {
                let (key, after) = tail.split_once('}').ok_or("unclosed matrix variable")?;
                out.push_str(literal);
                out.push_str(
                    axes.get(key)
                        .ok_or_else(|| format!("unknown matrix variable {key}"))?,
                );
                rest = after;
            }
            out.push_str(rest);
            *s = out;
        }
        Value::Array(a) => {
            for v in a {
                substitute(v, axes)?
            }
        }
        Value::Object(o) => {
            for v in o.values_mut() {
                substitute(v, axes)?
            }
        }
        _ => (),
    }
    Ok(())
}
fn matrix(axes: Names<Vec<String>>) -> Result<Vec<Names<String>>, String> {
    let mut rows = vec![Names::new()];
    for (axis, mut values) in axes {
        if axis.is_empty()
            || !axis.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || values.is_empty()
            || !distinct(&values)
        {
            return Err(format!("invalid matrix axis {axis}"));
        }
        if rows.len().saturating_mul(values.len()) > 65536 {
            return Err("case matrix exceeds expansion limit".into());
        }
        values.sort();
        rows = rows
            .iter()
            .flat_map(|row| {
                values.iter().map(|v| {
                    let mut r = row.clone();
                    r.insert(axis.clone(), v.clone());
                    r
                })
            })
            .collect();
    }
    Ok(rows)
}
impl Bindings {
    fn artifact(&self, name: &str) -> Result<&Artifact, String> {
        self.artifacts
            .get(name)
            .ok_or_else(|| format!("unknown artifact {name}"))
    }
    fn bytes(&self, b: &Bytes) -> Result<(), String> {
        if let Bytes::Fixture { fixture } = b
            && self.artifact(fixture)?.role != Role::Fixture
        {
            return Err("expected pinned byte fixture".into());
        }
        Ok(())
    }
}
fn validate_steps(steps: &[Step], b: &Bindings) -> Result<(), String> {
    let mut ids = BTreeSet::new();
    let mut outputs = Names::new();
    let mut checked_candidate = false;
    let mut live = Names::new();
    let mut piped = BTreeSet::new();
    let mut builds = BTreeSet::new();
    for step in steps {
        if step.id.is_empty() || !ids.insert(&step.id) {
            return Err(format!("duplicate or empty step {}", step.id));
        }
        if !live.is_empty()
            && matches!(
                &step.action,
                Action::Copy { .. }
                    | Action::Omit { .. }
                    | Action::Append { .. }
                    | Action::ReplaceArgument { .. }
                    | Action::Build { .. }
            )
        {
            return Err("fixture changes and builds require stopped processes".into());
        }
        match &step.action {
            Action::Start { artifact, cwd, .. } => {
                let a = b.artifact(artifact)?;
                if a.role == Role::Fixture {
                    return Err("cannot start a byte fixture".into());
                }
                if let Some(path) = cwd {
                    safe(path)?;
                }
                live.insert(step.id.clone(), &a.role);
            }
            Action::Ready {
                process,
                prefix,
                timeout_ms,
                ..
            } => {
                if !live.contains_key(process) {
                    return Err("readiness requires a running process".into());
                }
                if *timeout_ms == 0 || *timeout_ms > b.timeout_ms {
                    return Err("readiness deadline outside binding limits".into());
                }
                b.bytes(prefix)?;
                if matches!(prefix,Bytes::Text(t) if t.is_empty()||t.len()>b.capture_limit) {
                    return Err("invalid readiness prefix length".into());
                }
            }
            Action::Stream { from, to } => {
                if from == to
                    || !live.contains_key(from)
                    || !live.contains_key(to)
                    || !piped.insert(to)
                {
                    return Err("stream requires distinct running processes and open stdin".into());
                }
            }
            Action::Finish { process } | Action::Cancel { process } => {
                let role = live
                    .remove(process)
                    .ok_or("process already finished or unknown")?;
                outputs.insert(step.id.clone(), role);
            }
            Action::ReplaceArgument {
                path,
                operation,
                matches,
                ..
            } => {
                safe(path)?;
                iri(operation)?;
                if *matches == 0 {
                    return Err("invalid mutation count".into());
                }
            }
            Action::Append { path, bytes } => {
                safe(path)?;
                b.bytes(bytes)?;
            }
            Action::Build { provider, graph } => {
                safe(graph)?;
                let config = b.builds.get(provider).ok_or("unknown build provider")?;
                for artifact in [
                    &config.manifest,
                    &config.lock,
                    &config.overlay,
                    &config.cargo,
                ] {
                    b.artifact(artifact)?;
                }
                safe(&config.source_dir)?;
                if config.timeout_ms == 0 || config.timeout_ms > 3_600_000 {
                    return Err("invalid build deadline".into());
                }
                builds.insert(&step.id);
            }
            Action::InvokeBuilt { build, .. } => {
                if !builds.contains(build) {
                    return Err("unknown build result".into());
                }
                outputs.insert(step.id.clone(), &Role::Candidate);
            }
            Action::Observe {
                provider,
                input,
                expected,
            } => {
                let o = b
                    .observers
                    .get(provider)
                    .ok_or("unknown observation provider")?;
                if o.capability != "urn:oddlang:test:decode-base64" || o.version != "1" {
                    return Err("unknown observation signature".into());
                }
                if let Some(pin) = &o.registry {
                    b.artifact(pin)?;
                }
                b.bytes(input)?;
                b.bytes(expected)?;
            }
            Action::Copy { artifact, to } => {
                b.artifact(artifact)?;
                safe(to)?;
            }
            Action::Omit { path } => safe(path)?,
            Action::Invoke {
                artifact,
                stdin,
                at,
                cwd,
                ..
            } => {
                let input = b.artifact(artifact)?;
                if input.role == Role::Fixture {
                    return Err("cannot execute a byte fixture".into());
                }
                for path in at.iter().chain(cwd) {
                    safe(path)?;
                }
                b.bytes(stdin)?;
                outputs.insert(step.id.clone(), &input.role);
            }
            Action::Expect {
                actual,
                stdout,
                stderr,
                ..
            } => {
                if !outputs.contains_key(actual) {
                    return Err(format!("unknown process observation {actual}"));
                }
                b.bytes(stdout)?;
                b.bytes(stderr)?;
                checked_candidate |= outputs[actual] == &Role::Candidate;
            }
            Action::Compare { actual, reference } => {
                if outputs.get(actual) != Some(&&Role::Candidate)
                    || outputs.get(reference) != Some(&&Role::Reference)
                {
                    return Err(
                        "comparison requires earlier candidate and reference observations".into(),
                    );
                }
                checked_candidate = true;
            }
        }
    }
    if !live.is_empty() {
        return Err("case must finish or cancel every process".into());
    }
    if !checked_candidate {
        return Err("case lacks an assertion on a candidate observation".into());
    }
    Ok(())
}
fn safe(p: &str) -> Result<(), String> {
    if normal(p) {
        Ok(())
    } else {
        Err(format!("invalid scenario path {p}"))
    }
}
pub fn check(path: &Path, binding: &Path) -> Result<Checked, String> {
    let (s, sp): (Suite, _) = load(path)?;
    let (b, bp): (Bindings, _) = load(binding)?;
    if s.format != "oddlang-test-v1" || b.format != "oddlang-test-bindings-v1" {
        return Err("unsupported suite or binding format".into());
    }
    iri(&s.id)?;
    if b.timeout_ms == 0
        || b.timeout_ms > 3_600_000
        || b.capture_limit == 0
        || b.capture_limit > 64 * 1024 * 1024
    {
        return Err("invalid process bounds".into());
    }
    let root = parent(binding).canonicalize().map_err(|e| e.to_string())?;
    for (name, a) in &b.artifacts {
        if name.is_empty()
            || a.path.as_os_str().is_empty()
            || a.sha256.len() != 64
            || !a
                .sha256
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        {
            return Err(format!("invalid artifact pin {name}"));
        }
        if a.role == Role::Reference
            && b.artifacts
                .values()
                .any(|c| c.role == Role::Candidate && (c.sha256 == a.sha256 || c.path == a.path))
        {
            return Err("reference aliases candidate".into());
        }
    }
    let contract: Contract = serde_json::from_value(crate::providers::document(&verified(
        parent(path),
        &s.contract.path,
        &s.contract.sha256,
    )?)?)
    .map_err(|e| e.to_string())?;
    if contract.format != "oddlang-test-contract-v1" || s.roles.is_empty() || !distinct(&s.roles) {
        return Err("invalid contract or role selection".into());
    }
    let mut required = BTreeSet::new();
    for role in &s.roles {
        iri(role)?;
        let obligations = contract
            .roles
            .get(role)
            .ok_or_else(|| format!("unknown role {role}"))?;
        if obligations.is_empty() || !distinct(obligations) {
            return Err(format!("invalid obligations for {role}"));
        }
        for ob in obligations {
            iri(ob)?;
            required.insert((role.clone(), ob.clone()));
        }
    }
    let mut covered = BTreeSet::new();
    let mut cases = BTreeMap::new();
    let mut ids = BTreeSet::new();
    for t in s.cases {
        iri(&t.id)?;
        if !ids.insert(t.id.clone()) || t.covers.is_empty() || !distinct(&t.covers) {
            return Err(format!(
                "duplicate case or invalid obligation list {}",
                t.id
            ));
        }
        for ob in &t.covers {
            let key = (t.role.clone(), ob.clone());
            if !required.contains(&key) {
                return Err(format!("unknown role obligation {key:?}"));
            }
            covered.insert(key);
        }
        for axes in matrix(t.axes)? {
            let id = if axes.is_empty() {
                t.id.clone()
            } else {
                format!("{}@{}", t.id, json!(axes))
            };
            let mut raw = json!(t.steps);
            substitute(&mut raw, &axes)?;
            let steps =
                serde_json::from_value::<Vec<Step>>(raw).map_err(|e| format!("{id}: {e}"))?;
            validate_steps(&steps, &b)?;
            if cases
                .insert(
                    id.clone(),
                    Case {
                        id,
                        role: t.role.clone(),
                        covers: t.covers.clone(),
                        steps,
                    },
                )
                .is_some()
            {
                return Err("duplicate expanded case".into());
            }
        }
    }
    let missing: Vec<_> = required.difference(&covered).collect();
    if s.complete && !missing.is_empty() {
        return Err(format!("uncovered obligations: {}", json!(missing)));
    }
    let inventory = json!({"suite":s.id,"suiteSha256":sp,"bindingsSha256":bp,"contractSha256":s.contract.sha256,"artifacts":b.artifacts,"cases":cases.keys().collect::<Vec<_>>(),"uncovered":missing});
    Ok(Checked {
        inventory,
        cases: cases.into_values().collect(),
        bindings: b,
        root,
    })
}
