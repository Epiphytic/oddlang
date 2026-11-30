use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, process::Command};

fn check(suite: &Value, bindings: &Value) -> (bool, String) {
    let dir = tempfile::tempdir().unwrap();
    let contract=br#"{"format":"oddlang-test-contract-v1","roles":{"urn:role:display":["urn:display:text","urn:display:status"]}}"#;
    fs::write(dir.path().join("contract.json"), contract).unwrap();
    let mut suite = suite.clone();
    suite["contract"] = json!({"path":"contract.json","sha256":Sha256::digest(contract).iter().map(|b|format!("{b:02x}")).collect::<String>()});
    fs::write(dir.path().join("suite"), suite.to_string()).unwrap();
    fs::write(dir.path().join("bindings"), bindings.to_string()).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_oddlang"))
        .current_dir(dir.path())
        .args(["test", "check", "suite", "bindings"])
        .output()
        .unwrap();
    (
        o.status.success(),
        String::from_utf8(if o.status.success() {
            o.stdout
        } else {
            o.stderr
        })
        .unwrap(),
    )
}

#[test]
fn expands_and_validates_role_obligations_and_oracles() {
    let mut spec = json!({"format":"oddlang-test-v1","id":"urn:suite:sensor","roles":["urn:role:display"],"complete":true,
    "cases":[{"id":"urn:test:display","role":"urn:role:display","covers":["urn:display:text","urn:display:status"],"axes":{"word":["b","a"]},
    "steps":[{"id":"read","kind":"invoke","artifact":"candidate","argv":["${word}"]},{"id":"assert","kind":"expect","actual":"read","status":0,"stdout":"","stderr":""}]}]});
    let binding = json!({"format":"oddlang-test-bindings-v1","artifacts":{"candidate":{"path":"sensor","sha256":"a".repeat(64),"role":"candidate"}}});
    let (ok, first) = check(&spec, &binding);
    assert!(ok, "{first}");
    spec["cases"][0]["axes"]["word"] = json!(["a", "b"]);
    let (ok, reordered) = check(&spec, &binding);
    assert!(ok, "{reordered}");
    let ids = |report: &str| serde_json::from_str::<Value>(report).unwrap()["cases"].clone();
    assert_eq!(ids(&reordered), ids(&first));
    let mut changed = spec.clone();
    changed["cases"][0]["covers"] = json!(["urn:display:text"]);
    let (ok, msg) = check(&changed, &binding);
    assert!(!ok && msg.contains("urn:display:status"), "{msg}");
    let mut changed = spec.clone();
    let duplicate = changed["cases"][0].clone();
    changed["cases"].as_array_mut().unwrap().push(duplicate);
    assert!(!check(&changed, &binding).0);
    let mut changed = spec.clone();
    changed["cases"][0]["steps"][1]["actual"] = json!("missing");
    assert!(!check(&changed, &binding).0);
    let mut aliases = binding.clone();
    aliases["artifacts"]["oracle"] = aliases["artifacts"]["candidate"].clone();
    aliases["artifacts"]["oracle"]["role"] = json!("reference");
    assert!(!check(&spec, &aliases).0);
}
