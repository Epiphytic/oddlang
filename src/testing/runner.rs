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
fn scenario(s: &Checked, case: &Case) -> Result<Value, String> {
    let layout = tempfile::tempdir().map_err(|e| e.to_string())?;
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
                    row["observation"] = json!({"status":o.status,"stdout":encoded(&o.stdout),"stderr":encoded(&o.stderr)});
                    if matches!(o.status, Status::Timeout | Status::CaptureLimit) {
                        return Err(format!("incomplete process observation: {:?}", o.status));
                    }
                    observations.insert(step.id.clone(), o);
                }
                Action::Expect {
                    actual,
                    status,
                    stdout,
                    stderr,
                } => {
                    let obs = &observations[actual];
                    if obs.status != Status::Exit(*status) {
                        return Err(format!("exit status mismatch: expected {status}"));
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
