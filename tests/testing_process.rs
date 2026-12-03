#![cfg(unix)]
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};
fn pin(path: &Path) -> String {
    Sha256::digest(fs::read(path).unwrap())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn execute(script: &str, assertion: Value, timeout: u64, limit: usize) -> (bool, Value) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let shell = Path::new("/bin/sh");
    let contract =
        json!({"format":"oddlang-test-contract-v1","roles":{"urn:role:probe":["urn:probe:io"]}});
    fs::write(dir.join("contract"), contract.to_string()).unwrap();
    fs::write(dir.join("raw"), [255, 0, 10]).unwrap();
    let mut suite = json!({"format":"oddlang-test-v1","id":"urn:test:probe","roles":["urn:role:probe"],"complete":true,"contract":{"path":"contract","sha256":pin(&dir.join("contract"))},"cases":[{"id":"urn:test:raw","role":"urn:role:probe","covers":["urn:probe:io"],"steps":[{"kind":"invoke","id":"out","artifact":"probe","argv":["-c",script],"stdin":{"fixture":"raw"}},assertion]}]});
    if let Some(extra) = assertion.get("steps") {
        let steps = suite["cases"][0]["steps"].as_array_mut().unwrap();
        steps.pop();
        steps.extend(extra.as_array().unwrap().iter().cloned());
    }
    let binds = json!({"format":"oddlang-test-bindings-v1","timeoutMs":timeout,"captureLimit":limit,"artifacts":{"probe":{"role":"candidate","path":shell,"sha256":pin(shell)},"raw":{"role":"fixture","path":"raw","sha256":pin(&dir.join("raw"))}}});
    for (file, value) in [("suite", suite), ("bindings", binds)] {
        fs::write(dir.join(file), value.to_string()).unwrap()
    }
    let result = Command::new(env!("CARGO_BIN_EXE_oddlang"))
        .args(["test", "run", "suite", "bindings", "--report", "report"])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        dir.join("report").exists(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    (
        result.status.success(),
        serde_json::from_slice(&fs::read(dir.join("report")).unwrap()).unwrap(),
    )
}
#[test]
fn process_checks_binary_channels_and_status_and_bounds() {
    let exact = json!({"kind":"expect","id":"assert","actual":"out","status":7,"stdout":{"fixture":"raw"},"stderr":"E"});
    let script = "/bin/cat; printf E >&2; exit 7";
    assert!(execute(script, exact.clone(), 1500, 64).0);
    for (field, wrong) in [
        ("stderr", json!("F")),
        ("stdout", json!("")),
        ("status", json!(8)),
    ] {
        let mut bad = exact.clone();
        bad[field] = wrong;
        assert!(!execute(script, bad, 1500, 64).0)
    }
    let (ok, r) = execute("(sleep 20) & wait", exact.clone(), 100, 64);
    assert!(!ok && r.to_string().contains("timeout"));
    let (ok, r) = execute("printf 123456789", exact, 1500, 4);
    assert!(!ok && r.to_string().contains("capture-limit"));
}

#[test]
fn layout_rejects_escape_and_preserves_unexecuted_checks() {
    let outside = tempfile::tempdir().unwrap();
    let script = format!("ln -s '{}' escape", outside.path().display());
    let assertion = json!({"steps":[{"id":"copy","kind":"copy","artifact":"raw","to":"escape/file"},{"id":"verify","kind":"expect","actual":"out","status":0,"stdout":"","stderr":""}]});
    let (ok, r) = execute(&script, assertion, 1500, 64);
    assert!(!ok && !outside.path().join("file").exists());
    assert_eq!(r["cases"][0]["steps"][2]["outcome"], "unexecuted");
    assert!(
        r["cases"][0]["steps"][1]["diagnostic"]
            .as_str()
            .unwrap()
            .contains("symlink")
    );
}
