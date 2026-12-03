use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_oddlang"))
        .current_dir(dir)
        .arg("application")
        .args(args)
        .output()
        .unwrap()
}
fn success(output: Output) -> Vec<u8> {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}
fn write(dir: &Path, file: &str, data: &Value) {
    fs::write(dir.join(file), serde_json::to_vec_pretty(data).unwrap()).unwrap()
}
fn nodes() -> Value {
    json!({"format":"oddlang-control-library-v1","nodes":[
        {"id":"urn:node:choose","kind":"branch","operation":"urn:op:choose","reads":["urn:data:mode"],"yes":"urn:node:warm","no":"urn:node:cold"},
        {"id":"urn:node:warm","kind":"effect","operation":"urn:op:warm","writes":["urn:data:reading"],"next":"urn:node:report"},
        {"id":"urn:node:cold","kind":"effect","operation":"urn:op:cold","writes":["urn:data:reading"],"next":"urn:node:report"},
        {"id":"urn:node:report","kind":"return","operation":"urn:op:report","reads":["urn:data:reading"]},
        {"id":"urn:node:clock","kind":"return","operation":"urn:op:clock"}
    ]})
}
fn graph(dir: &Path, nodes: &Value) -> Value {
    write(dir, "library.json", nodes);
    let digest: String = Sha256::digest(fs::read(dir.join("library.json")).unwrap())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    json!({"format":"oddlang-control-application-v1","entries":[
        {"id":"urn:entry:temperature","factory":"urn:factory:temperature","entry":"urn:node:choose","provides":["urn:data:mode"]},
        {"id":"urn:entry:clock","factory":"urn:factory:clock","entry":"urn:node:clock","provides":[]}
    ],"imports":[{"path":"library.json","sha256":digest}]})
}
fn overlay() -> Value {
    let mut ops = vec![
        ("urn:factory:temperature", "temperature"),
        ("urn:factory:clock", "clock_context"),
    ];
    for (id, name) in [
        ("urn:op:choose", "choose"),
        ("urn:op:cold", "cold"),
        ("urn:op:warm", "warm"),
        ("urn:op:report", "report"),
        ("urn:op:clock", "clock"),
    ] {
        ops.push((id, name));
    }
    json!({"format":"oddlang-control-rust-v1","entries":[{"id":"urn:entry:temperature","binary":"sensor-read"},{"id":"urn:entry:clock","binary":"clock"}],"functions":ops.iter().map(|(id,name)|json!({"operation":id,"path":["instrument",name]})).collect::<Vec<_>>()})
}
#[test]
fn compiles_two_typed_entries_and_returns_library_statuses() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let app = graph(dir, &nodes());
    write(dir, "app", &app);
    write(dir, "rust", &overlay());
    success(run(dir, &["check", "app"]));
    let report: Value = serde_json::from_slice(&success(run(dir, &["inspect", "app"]))).unwrap();
    assert_eq!(report["format"], "oddlang-control-report-v1");
    assert_eq!(report["entries"].as_array().unwrap().len(), 2);
    assert!(
        report["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["id"] == "urn:node:warm"
                && n["next"] == "urn:node:report"
                && n["writes"][0] == "urn:data:reading")
    );
    success(run(dir, &["build", "rust", "app", "rust", "generated"]));
    let mut reordered = nodes();
    reordered["nodes"].as_array_mut().unwrap().reverse();
    let mut app = graph(dir, &reordered);
    app["entries"].as_array_mut().unwrap().reverse();
    write(dir, "app", &app);
    let mut reverse_overlay = overlay();
    reverse_overlay["functions"]
        .as_array_mut()
        .unwrap()
        .reverse();
    write(dir, "rust", &reverse_overlay);
    success(run(dir, &["build", "rust", "app", "rust", "second"]));
    for bin in ["sensor-read", "clock"] {
        let path = format!("bin/{bin}.rs");
        assert_eq!(
            fs::read(dir.join("generated").join(&path)).unwrap(),
            fs::read(dir.join("second").join(path)).unwrap()
        );
    }
    fs::create_dir_all(dir.join("instrument/src")).unwrap();
    fs::write(
        dir.join("instrument/Cargo.toml"),
        "[package]\nname='instrument'\nversion='1.0.0'\nedition='2024'",
    )
    .unwrap();
    fs::write(
        dir.join("instrument/src/lib.rs"),
        r#"
use std::process::ExitCode;
pub struct Temperature {mode:String, reading:i32}
pub struct Clock;
pub fn temperature()->Temperature{Temperature{mode:std::env::args().nth(1).unwrap(),reading:0}}
pub fn clock_context()->Clock{Clock}
pub fn choose(t:&mut Temperature)->bool{t.mode!="cold"}
pub fn warm(t:&mut Temperature)->Result<(),ExitCode>{
    if t.mode=="broken"{eprintln!("unavailable");return Err(ExitCode::from(23))}
    t.reading=41; Ok(())
}
pub fn cold(t:&mut Temperature)->Result<(),ExitCode>{t.reading=-5; Ok(())}
pub fn report(t:&mut Temperature)->ExitCode{println!("{}",t.reading);ExitCode::from(7)}
pub fn clock(_:&mut Clock)->ExitCode{println!("tick");ExitCode::SUCCESS}
"#,
    )
    .unwrap();
    fs::write(dir.join("Cargo.toml"),"[workspace]\n[package]\nname='sensors'\nversion='0.1.0'\nedition='2024'\n[dependencies]\ninstrument={path='instrument'}\n[[bin]]\nname='sensor-read'\npath='generated/bin/sensor-read.rs'\n[[bin]]\nname='clock'\npath='generated/bin/clock.rs'").unwrap();
    success(
        Command::new(env!("CARGO"))
            .args(["build", "--offline", "--bins"])
            .env("RUSTFLAGS", "-D warnings")
            .env("CARGO_TARGET_DIR", dir.join("target"))
            .current_dir(dir)
            .output()
            .unwrap(),
    );
    for (bin, mode, code, out, err) in [
        ("sensor-read", "cold", 7, "-5\n", ""),
        ("sensor-read", "warm", 7, "41\n", ""),
        ("sensor-read", "broken", 23, "", "unavailable\n"),
        ("clock", "", 0, "tick\n", ""),
    ] {
        let result = Command::new(
            dir.join("target/debug")
                .join(format!("{bin}{}", std::env::consts::EXE_SUFFIX)),
        )
        .arg(mode)
        .output()
        .unwrap();
        assert_eq!(result.status.code(), Some(code));
        assert_eq!(result.stdout, out.as_bytes());
        assert_eq!(result.stderr, err.as_bytes());
    }
}
#[test]
fn rejects_invalid_edges_signatures_and_reads_before_any_output() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let invalid = |lib: Value, expected: &str| {
        write(dir, "app", &graph(dir, &lib));
        let out = run(dir, &["check", "app"]);
        assert!(!out.status.success());
        let diagnostic = String::from_utf8(out.stderr).unwrap();
        assert!(diagnostic.contains(expected), "{diagnostic}");
    };
    let mut lib = nodes();
    lib["nodes"][2]["writes"] = json!([]);
    invalid(lib, "urn:data:reading");
    let mut lib = nodes();
    lib["nodes"][1]["next"] = json!("urn:node:choose");
    invalid(lib, "cycle");
    let mut lib = nodes();
    lib["nodes"][2]["next"] = json!("urn:node:unknown");
    invalid(lib, "urn:node:unknown");
    let mut lib = nodes();
    lib["nodes"][4]["operation"] = json!("urn:factory:temperature");
    invalid(lib, "signature");
    let mut lib = nodes();
    lib["nodes"][1]["operation"] = json!("urn:op:choose");
    invalid(lib, "signature");
    let mut lib = nodes();
    let old = lib["nodes"][1].clone();
    lib["nodes"].as_array_mut().unwrap().push(old);
    invalid(lib, "duplicate");
    let mut lib = nodes();
    lib["nodes"][4]["next"] = json!("urn:node:report");
    invalid(lib, "next");
    let mut lib = nodes();
    lib["nodes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"urn:node:unused","kind":"return","operation":"urn:op:unused"}));
    invalid(lib, "unreachable");
    write(dir, "app", &graph(dir, &nodes()));
    let mut binding = overlay();
    binding["entries"][0]["binary"] = json!("../escape");
    write(dir, "rust", &binding);
    assert!(
        !run(dir, &["build", "rust", "app", "rust", "out"])
            .status
            .success()
    );
    assert!(!dir.join("out").exists());
    let mut app = graph(dir, &nodes());
    app["entries"][0]["provides"] = json!([]);
    write(dir, "app", &app);
    assert!(!run(dir, &["check", "app"]).status.success());
    write(dir, "app", &graph(dir, &nodes()));
    fs::write(dir.join("library.json"), b"{}").unwrap();
    assert!(!run(dir, &["check", "app"]).status.success());
}

#[test]
fn rust_overlay_verifies_modular_function_imports() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    write(dir, "app", &graph(dir, &nodes()));
    let mut binding = overlay();
    let functions = binding
        .as_object_mut()
        .unwrap()
        .remove("functions")
        .unwrap();
    write(dir, "functions.json", &functions);
    let sha: String = Sha256::digest(fs::read(dir.join("functions.json")).unwrap())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    binding["imports"] = json!([{"path":"functions.json","sha256":sha}]);
    write(dir, "rust", &binding);
    success(run(dir, &["build", "rust", "app", "rust", "generated"]));
    for (path, pin, duplicate) in [
        ("../escape", sha.as_str(), false),
        ("functions.json", "bad", false),
        ("functions.json", sha.as_str(), true),
    ] {
        binding["imports"] = json!([{"path":path,"sha256":pin}]);
        binding["functions"] = if duplicate {
            json!([functions[0]])
        } else {
            json!([])
        };
        write(dir, "rust", &binding);
        assert!(
            !run(dir, &["build", "rust", "app", "rust", "out"])
                .status
                .success()
        );
        assert!(!dir.join("out").exists());
    }
}
