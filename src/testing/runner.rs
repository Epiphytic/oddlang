use super::{
    model::{self, Action, Bytes, Case, Checked},
    process::{self, Observation, Status},
};
use crate::wire_schema::digest;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};

fn bytes(b: &Bytes, s: &Checked) -> Result<Vec<u8>, String> {
    match b {
        Bytes::Text(t) => Ok(t.as_bytes().to_vec()),
        Bytes::Fixture { fixture } => fs::read(artifact(s, fixture)?).map_err(|e| e.to_string()),
        Bytes::Empty => Ok(vec![]),
    }
}
fn hash(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    let mut f = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut buf = [0; 65536];
    loop {
        let n = io::Read::read(&mut f, &mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}
fn artifact(s: &Checked, name: &str) -> Result<PathBuf, String> {
    let a = s
        .bindings
        .artifacts
        .get(name)
        .ok_or("unknown bound artifact")?;
    let p = s.root.join(&a.path);
    if hash(&p)? != a.sha256 {
        return Err(format!("artifact digest mismatch: {name}"));
    }
    Ok(p)
}
// Refuse even a final symlink for writes, including broken links.
fn local(root: &Path, name: &str) -> Result<PathBuf, String> {
    if !crate::contracts::normal(name) {
        return Err(format!("invalid scenario path {name}"));
    }
    let mut p = root.to_owned();
    for part in name.split('/') {
        p.push(part);
        match p.symlink_metadata() {
            Ok(m) if m.is_symlink() => {
                return Err(format!("scenario path contains symlink: {name}"));
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.to_string()),
            _ => (),
        }
    }
    Ok(p)
}
fn encoded(bytes: &[u8]) -> Value {
    json!({"bytes":bytes.len(),"sha256":digest(bytes),"base64":STANDARD.encode(bytes)})
}
fn encoded_observation(o: &Observation) -> Value {
    json!({"status":o.status,"stdout":encoded(&o.stdout),"stderr":encoded(&o.stderr)})
}

fn lifecycle_failure(
    error: io::Error,
    jobs: &mut super::lifecycle::Processes,
    row: &mut Value,
) -> String {
    let interrupted = jobs.interrupt(error.kind());
    if !interrupted.is_empty() {
        row["failureObservations"] = Value::Object(
            interrupted
                .into_iter()
                .map(|(id, o)| (id, encoded_observation(&o)))
                .collect(),
        );
    }
    error.to_string()
}
fn record(
    row: &mut Value,
    o: Observation,
    id: &str,
    observations: &mut BTreeMap<String, Observation>,
) -> Result<(), String> {
    row["observation"] = encoded_observation(&o);
    if matches!(o.status, Status::Timeout | Status::CaptureLimit) {
        return Err(format!("incomplete process observation: {:?}", o.status));
    }
    observations.insert(id.to_owned(), o);
    Ok(())
}
fn derived(path: &Path, data: &[u8]) -> Result<String, String> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or("missing fixture parent")?)
        .map_err(|e| e.to_string())?;
    file.write_all(data).map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(digest(data))
}
fn scenario(s: &Checked, case: &Case) -> Result<Value, String> {
    let layout = tempfile::tempdir().map_err(|e| e.to_string())?;
    let binaries = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut built = BTreeMap::new();
    let mut jobs =
        super::lifecycle::Processes::new(s.bindings.capture_limit, s.bindings.timeout_ms);
    let mut observations = BTreeMap::<String, Observation>::new();
    let mut steps = Vec::new();
    let mut failed = false;
    for step in &case.steps {
        if failed {
            steps.push(json!({"id":step.id,"outcome":"unexecuted"}));
            continue;
        }
        let mut row = json!({"id":step.id,"outcome":"passed"});
        let result = (|| -> Result<(), String> {
            match &step.action {
                Action::Start {
                    artifact: name,
                    cwd,
                    env,
                    argv,
                } => {
                    let working = if let Some(path) = cwd {
                        let path = local(layout.path(), path)?;
                        fs::create_dir_all(&path).map_err(|e| e.to_string())?;
                        path
                    } else {
                        layout.path().to_owned()
                    };
                    let mut cmd = Command::new(artifact(s, name)?);
                    cmd.env_clear().envs(env).args(argv).current_dir(working);
                    jobs.start(&step.id, cmd).map_err(|e| e.to_string())?;
                }
                Action::Ready {
                    process,
                    channel,
                    prefix,
                    timeout_ms,
                } => {
                    jobs.ready(process, channel, &bytes(prefix, s)?, *timeout_ms)
                        .map_err(|e| lifecycle_failure(e, &mut jobs, &mut row))?;
                }
                Action::Stream { from, to } => {
                    row["bytesForwarded"] = json!(
                        jobs.stream(from, to)
                            .map_err(|e| lifecycle_failure(e, &mut jobs, &mut row))?
                    );
                }
                Action::Finish { process } | Action::Cancel { process } => {
                    let obs = jobs
                        .finish(process, matches!(step.action, Action::Cancel { .. }))
                        .map_err(|e| lifecycle_failure(e, &mut jobs, &mut row))?;
                    record(&mut row, obs, &step.id, &mut observations)?;
                }
                Action::ReplaceArgument {
                    path,
                    operation,
                    index,
                    value,
                    matches,
                } => {
                    let p = local(layout.path(), path)?;
                    let graph = crate::providers::document(&crate::providers::read_input(&p)?)?;
                    let changed = super::mutation::replace_argument(
                        &graph, operation, *index, value, *matches,
                    )?;
                    row["derivedSha256"] = json!(derived(
                        &p,
                        &serde_json::to_vec(&changed).map_err(|e| e.to_string())?
                    )?);
                }
                Action::Append {
                    path,
                    bytes: payload,
                } => {
                    let p = local(layout.path(), path)?;
                    let mut data = crate::providers::read_input(&p)?;
                    data.extend(bytes(payload, s)?);
                    row["derivedSha256"] = json!(derived(&p, &data)?);
                }
                Action::Build { provider, graph } => {
                    let config = &s.bindings.builds[provider];
                    let exe = binaries.path().join(format!("build-{}", built.len()));
                    super::providers::cargo::build(
                        config,
                        &artifact(s, &config.manifest)?,
                        &artifact(s, &config.lock)?,
                        &local(layout.path(), graph)?,
                        &artifact(s, &config.overlay)?,
                        &exe,
                        &artifact(s, &config.cargo)?,
                    )?;
                    row["binarySha256"] = json!(hash(&exe)?);
                    built.insert(step.id.clone(), exe);
                }
                Action::InvokeBuilt { build, argv } => {
                    let mut cmd = Command::new(&built[build]);
                    cmd.env_clear().args(argv).current_dir(layout.path());
                    let o =
                        process::invoke(cmd, &[], s.bindings.timeout_ms, s.bindings.capture_limit)
                            .map_err(|e| e.to_string())?;
                    record(&mut row, o, &step.id, &mut observations)?;
                }
                Action::Observe {
                    provider,
                    input,
                    expected,
                } => {
                    let o = &s.bindings.observers[provider];
                    let registry = if let Some(pin) = &o.registry {
                        crate::providers::Registry::load_pinned(
                            &artifact(s, pin)?,
                            &s.bindings.artifacts[pin].sha256,
                        )?
                    } else {
                        Default::default()
                    };
                    let (result, receipt) = super::providers::observe(
                        &registry,
                        &o.capability,
                        &o.version,
                        &bytes(input, s)?,
                    )?;
                    row["provider"] = receipt;
                    row["bytes"] = encoded(&result);
                    if result != bytes(expected, s)? {
                        return Err("provider observation mismatch".into());
                    }
                }
                Action::Copy { artifact: name, to } => {
                    let src = artifact(s, name)?;
                    let dst = local(layout.path(), to)?;
                    fs::create_dir_all(dst.parent().unwrap()).map_err(|e| e.to_string())?;
                    // A new destination prevents writes through links placed by earlier processes.
                    let mut out = fs::OpenOptions::new()
                        .create_new(true)
                        .write(true)
                        .open(&dst)
                        .map_err(|e| e.to_string())?;
                    let mut input = fs::File::open(src).map_err(|e| e.to_string())?;
                    io::copy(&mut input, &mut out).map_err(|e| e.to_string())?;
                    out.set_permissions(input.metadata().map_err(|e| e.to_string())?.permissions())
                        .map_err(|e| e.to_string())?;
                }
                Action::Omit { path } => {
                    let p = local(layout.path(), path)?;
                    match fs::remove_file(p) {
                        Ok(()) => (),
                        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                        Err(e) => return Err(e.to_string()),
                    }
                }
                Action::Invoke {
                    artifact: name,
                    at,
                    cwd,
                    argv,
                    env,
                    stdin,
                } => {
                    let exe = match at {
                        Some(p) => {
                            let p = local(layout.path(), p)?;
                            if hash(&p)? != s.bindings.artifacts[name].sha256 {
                                return Err("installed executable digest mismatch".into());
                            }
                            p
                        }
                        None => artifact(s, name)?,
                    };
                    let cwd = match cwd {
                        Some(p) => local(layout.path(), p)?,
                        None => layout.path().to_owned(),
                    };
                    let mut cmd = Command::new(exe);
                    cmd.env_clear().envs(env).args(argv).current_dir(cwd);
                    let o = process::invoke(
                        cmd,
                        &bytes(stdin, s)?,
                        s.bindings.timeout_ms,
                        s.bindings.capture_limit,
                    )
                    .map_err(|e| e.to_string())?;
                    record(&mut row, o, &step.id, &mut observations)?;
                }
                Action::Expect {
                    actual,
                    status,
                    stdout,
                    stderr,
                } => {
                    let obs = &observations[actual];
                    let expected = match status {
                        model::ExpectedStatus::Exit(n) => Status::Exit(*n),
                        model::ExpectedStatus::Signal { signal } => Status::Signal(*signal),
                    };
                    if obs.status != expected {
                        return Err(format!("exit status mismatch: expected {expected:?}"));
                    }
                    for (name, observed, expected) in [
                        ("stdout", &obs.stdout, stdout),
                        ("stderr", &obs.stderr, stderr),
                    ] {
                        if *observed != bytes(expected, s)? {
                            return Err(format!("{name} byte mismatch"));
                        }
                    }
                }
                Action::Compare { actual, reference } => {
                    let a = &observations[actual];
                    let r = &observations[reference];
                    if a.status != r.status || a.stdout != r.stdout || a.stderr != r.stderr {
                        return Err("observations differ".into());
                    }
                }
            }
            Ok(())
        })();
        if let Err(e) = result {
            failed = true;
            row["outcome"] = json!("failed");
            row["diagnostic"] = json!(e)
        }
        steps.push(row);
    }
    drop(jobs);
    layout
        .close()
        .map_err(|e| format!("case cleanup failed: {e}"))?;
    Ok(
        json!({"id":case.id,"role":case.role,"covers":case.covers,"outcome":if failed{"failed"}else{"passed"},"steps":steps}),
    )
}
pub fn run(suite: &Path, bindings: &Path, report: &Path) -> Result<(), String> {
    let checked = model::check(suite, bindings)?;
    let mut result = checked.inventory.clone();
    let mut cases = Vec::new();
    let mut passed = true;
    for case in &checked.cases {
        let row=scenario(&checked,case).unwrap_or_else(|e|json!({"id":case.id,"role":case.role,"covers":case.covers,"outcome":"failed","diagnostic":e}));
        passed &= row["outcome"] == "passed";
        cases.push(row)
    }
    result["format"] = json!("oddlang-test-report-v1");
    result["platform"] = json!({"os":std::env::consts::OS,"arch":std::env::consts::ARCH});
    result["cases"] = json!(cases);
    let mut tmp =
        tempfile::NamedTempFile::new_in(model::parent(report)).map_err(|e| e.to_string())?;
    serde_json::to_writer_pretty(&mut tmp, &result).map_err(|e| e.to_string())?;
    tmp.flush().map_err(|e| e.to_string())?;
    tmp.persist_noclobber(report).map_err(|e| e.to_string())?;
    if passed {
        Ok(())
    } else {
        Err("suite failed; see evidence report".into())
    }
}
