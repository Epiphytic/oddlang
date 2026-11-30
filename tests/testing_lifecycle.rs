#![cfg(any(target_os = "linux", target_os = "macos"))]
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};

fn run(steps: Value, limit: usize) -> (bool, Value) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let raw: Vec<u8> = (0..=255).cycle().take(300_000).collect();
    fs::write(root.join("raw"), raw).unwrap();
    fs::write(
        root.join("contract"),
        r#"{"format":"oddlang-test-contract-v1","roles":{"urn:fixture:role":["urn:fixture:io"]}}"#,
    )
    .unwrap();
    let pin = |p: &Path| {
        Sha256::digest(fs::read(p).unwrap())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    let suite = json!({"format":"oddlang-test-v1","id":"urn:fixture:suite","roles":["urn:fixture:role"],"complete":true,
        "contract":{"path":"contract","sha256":pin(&root.join("contract"))},"cases":[{"id":"urn:fixture:case","role":"urn:fixture:role","covers":["urn:fixture:io"],"steps":steps}]});
    let shell = Path::new("/bin/sh");
    let bindings = json!({"format":"oddlang-test-bindings-v1","timeoutMs":2000,"captureLimit":limit,"artifacts":{"shell":{"path":shell,"role":"candidate","sha256":pin(shell)},"raw":{"role":"fixture","path":"raw","sha256":pin(&root.join("raw"))}}});
    for (name, graph) in [("suite", suite), ("bindings", bindings)] {
        fs::write(root.join(name), graph.to_string()).unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_oddlang"))
        .current_dir(root)
        .args(["test", "run", "suite", "bindings", "--report", "result"])
        .output()
        .unwrap();
    assert!(
        root.join("result").exists(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    (
        out.status.success(),
        serde_json::from_slice(&fs::read(root.join("result")).unwrap()).unwrap(),
    )
}
fn start(id: &str, script: &str) -> Value {
    json!({"id":id,"kind":"start","artifact":"shell","argv":["-c",script]})
}
fn in_directory(mut step: Value, cwd: &str) -> Value {
    step["cwd"] = json!(cwd);
    step
}
fn ready(id: &str, process: &str, marker: &str) -> Value {
    json!({"id":id,"kind":"ready","process":process,"channel":"stderr","prefix":marker,"timeoutMs":400})
}
#[test]
fn readiness_stream_eof_and_distinct_terminal_observations() {
    let steps = json!([
        {"id":"fixture","kind":"copy","artifact":"raw","to":"producer/payload"},
        in_directory(start("sink","test ! -e payload || exit 99; printf READY >&2; /bin/cat; printf EOF >&2; exit 3"), "consumer"),
        ready("consumer-ready","sink","READY"),
        in_directory(start("source","/bin/cat payload"), "producer"),
        {"id":"forward","kind":"stream","from":"source","to":"sink"},
        {"id":"sent","kind":"finish","process":"source"},
        {"id":"received","kind":"finish","process":"sink"},
        {"id":"sender-check","kind":"expect","actual":"sent","status":0,"stdout":{"fixture":"raw"},"stderr":""},
        {"id":"receiver-check","kind":"expect","actual":"received","status":3,"stdout":{"fixture":"raw"},"stderr":"READYEOF"}
    ]);
    let (ok, report) = run(steps, 310_000);
    assert!(
        ok,
        "{}",
        report["cases"][0]["steps"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|s| s.get("diagnostic"))
            .map(Value::to_string)
            .collect::<String>()
    );
    assert_eq!(report["cases"][0]["steps"][4]["bytesForwarded"], 300_000);
}
#[test]
fn explicit_cancellation_and_deadline_cleanup() {
    let dir = tempfile::tempdir().unwrap();
    let pid = dir.path().join("pid");
    let script = format!(
        "echo $$ > '{}'; printf READY >&2; exec sleep 30",
        pid.display()
    );
    let (ok, report) = run(
        json!([start("child",&script),ready("wait","child","READY"),{"id":"cancelled","kind":"cancel","process":"child"},{"id":"expect","kind":"expect","actual":"cancelled","status":{"signal":9},"stdout":"","stderr":"READY"}]),
        128,
    );
    assert!(ok, "{report}");
    let alive = || {
        Command::new("kill")
            .args(["-0", fs::read_to_string(&pid).unwrap().trim()])
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(!alive());
    let never_ready = format!(
        "echo $$ > '{}'; printf test; printf RE >&2; exec sleep 30",
        pid.display()
    );
    let (ok, report) = run(
        json!([start("child",&never_ready),ready("wait","child","READY"),{"id":"cancelled","kind":"cancel","process":"child"},{"id":"expect","kind":"expect","actual":"cancelled","status":0,"stdout":"","stderr":""}]),
        128,
    );
    assert!(
        !ok && report["cases"][0]["steps"][1]["diagnostic"]
            .as_str()
            .unwrap()
            .contains("timeout")
    );
    let timed_out = &report["cases"][0]["steps"][1]["failureObservations"]["child"];
    assert_eq!(timed_out["status"], "timeout");
    assert_eq!(timed_out["stdout"]["base64"], "dGVzdA==");
    assert_eq!(timed_out["stderr"]["base64"], "UkU=");
    assert!(!alive());
}
#[test]
fn streaming_over_capture_budget_fails_and_cleans_both_process_groups() {
    let dir = tempfile::tempdir().unwrap();
    let sink = dir.path().join("sink");
    let source = dir.path().join("source");
    let steps = json!([
        start("sink",&format!("echo $$ > '{}'; printf READY >&2; exec /bin/cat",sink.display())),ready("ready","sink","READY"),
        start("src",&format!("echo $$ > '{}'; while true; do printf 1234567890; done",source.display())),
        {"id":"transfer","kind":"stream","from":"src","to":"sink"},
        {"id":"sent","kind":"finish","process":"src"},{"id":"received","kind":"finish","process":"sink"},
        {"id":"check","kind":"expect","actual":"sent","status":0,"stdout":"","stderr":""}
    ]);
    let (ok, report) = run(steps, 64);
    assert!(!ok);
    assert!(
        report["cases"][0]["steps"][3]["diagnostic"]
            .as_str()
            .unwrap()
            .contains("capture limit")
    );
    let observations = &report["cases"][0]["steps"][3]["failureObservations"];
    for process in ["src", "sink"] {
        assert_eq!(observations[process]["status"], "capture-limit");
    }
    assert_eq!(observations["src"]["stdout"]["bytes"], 64);
    let expected: Vec<u8> = b"1234567890".iter().copied().cycle().take(64).collect();
    assert_eq!(
        observations["src"]["stdout"]["sha256"],
        Sha256::digest(&expected)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    assert_eq!(observations["sink"]["stderr"]["base64"], "UkVBRFk=");
    for p in [sink, source] {
        assert!(
            !Command::new("kill")
                .args(["-0", fs::read_to_string(p).unwrap().trim()])
                .output()
                .unwrap()
                .status
                .success()
        );
    }
}

#[test]
fn finish_retains_both_channel_prefixes_after_overflow() {
    let (ok, report) = run(
        json!([
            start("child","printf HELL >&2; printf 123456789"),
            {"id":"end","kind":"finish","process":"child"},
            {"id":"verify","kind":"expect","actual":"end","stdout":"","stderr":"","status":0}
        ]),
        4,
    );
    assert!(!ok);
    let p = &report["cases"][0]["steps"][1]["failureObservations"]["child"];
    assert_eq!(p["status"], "capture-limit");
    assert_eq!(p["stdout"]["base64"], "MTIzNA==");
    assert_eq!(p["stderr"]["base64"], "SEVMTA==");
}

#[test]
fn finish_deadline_preserves_partial_binary_output() {
    let (ok, report) = run(
        json!([
            start("worker","printf '\\377\\000'; printf busy >&2; exec sleep 30"),
            {"id":"wait","kind":"finish","process":"worker"},
            {"id":"verify","kind":"expect","actual":"wait","stdout":"","stderr":"","status":0}
        ]),
        8,
    );
    let seen = &report["cases"][0]["steps"][1]["failureObservations"]["worker"];
    assert!(!ok);
    assert_eq!(seen["status"], "timeout");
    assert_eq!(seen["stdout"]["base64"], "/wA=");
    assert_eq!(seen["stderr"]["base64"], "YnVzeQ==");
}

#[test]
fn stream_deadline_preserves_bytes_from_both_running_endpoints() {
    let (ok, report) = run(
        json!([
            start("source","printf '\\377\\000'; exec sleep 30"),
            start("sink","exec /bin/cat"),
            {"id":"pipe","kind":"stream","from":"source","to":"sink"},
            {"id":"sent","kind":"finish","process":"source"},
            {"id":"received","kind":"finish","process":"sink"},
            {"id":"verify","kind":"expect","actual":"received","stdout":"","stderr":"","status":0}
        ]),
        8,
    );
    assert!(!ok);
    let seen = &report["cases"][0]["steps"][2]["failureObservations"];
    for id in ["source", "sink"] {
        assert_eq!(seen[id]["status"], "timeout");
        assert_eq!(seen[id]["stdout"]["base64"], "/wA=");
    }
}
