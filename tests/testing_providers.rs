use oddlang::testing::mutation::replace_argument;
use serde_json::json;
#[test]
fn field_mutation_requires_exact_selector_cardinality() {
    let op = "urn:std:select";
    let step = json!({"operation":op,"arguments":["/old"]});
    let graph =
        json!({"routes":[{"transforms":[step]},{"transforms":[step]},{"operation":"urn:source"}]});
    for count in [0, 1, 3] {
        assert!(replace_argument(&graph, op, 0, "/new", count).is_err())
    }
    let changed = replace_argument(&graph, op, 0, "/new", 2).unwrap();
    for route in &changed["routes"].as_array().unwrap()[..2] {
        assert_eq!(route["transforms"][0]["arguments"][0], "/new")
    }
    assert!(replace_argument(&graph, op, 1, "/new", 2).is_err());
}

#[test]
fn pinned_wasm_and_native_observer_agree_and_reject_undeclared_imports() {
    use oddlang::{providers::Registry, testing::providers::observe};
    use sha2::{Digest, Sha256};
    use std::fs;
    let root = tempfile::tempdir().unwrap();
    let fixture=br#"{"artifacts":[{"path":"observation.bin","base64":"/wA="}],"format":"oddlang-provider-output-v1","exports":[],"dependencies":[],"evidence":[],"gaps":[]}"#;
    let encoded: String = fixture.iter().map(|b| format!("\\{b:02x}")).collect();
    let source = format!(
        r#"(component
        (core module $m (memory (export "memory") 1)
        (data (i32.const 8192) "{encoded}")
        (func (export "alloc") (param i32 i32 i32 i32) (result i32) i32.const 32)
        (func (export "call") (param i32 i32) (result i32)
        i32.const 0 i32.const 8192 i32.store i32.const 4 i32.const {} i32.store i32.const 0))
        (core instance $i (instantiate $m))
        (func (export "observe") (param "request" (list u8)) (result (list u8))
        (canon lift (core func $i "call") (memory $i "memory") (realloc (func $i "alloc")))))"#,
        fixture.len()
    );
    let write = |name: &str, bytes: &[u8]| {
        fs::write(root.path().join(name), bytes).unwrap();
        json!({"path":name,"sha256":Sha256::digest(bytes).iter().map(|b|format!("{b:02x}")).collect::<String>()})
    };
    let schema=write("schema.json",br#"{"type":"object","properties":{"bytes":{"type":"string"}},"required":["bytes"],"additionalProperties":false}"#);
    let cap = "urn:oddlang:test:decode-base64";
    let register = |src: &str| {
        let pin = write("observer.wasm", &wat::parse_str(src).unwrap());
        let registry = json!({"format":"oddlang-provider-registry-v1","providers":[{"role":"observe","capability":cap,"version":"1","world":"oddlang:provider/observe@1.0.0","schema":schema,"component":pin,"configuration":{}}]});
        write("registry.json", registry.to_string().as_bytes());
        Registry::load(&root.path().join("registry.json")).unwrap()
    };
    let external = register(&source);
    for r in [&Registry::default(), &external] {
        assert_eq!(observe(r, cap, "1", b"/wA=").unwrap().0, [255, 0])
    }
    write("observer.wasm", b"changed");
    assert!(Registry::load(&root.path().join("registry.json")).is_err());
    let with_import =
        register(&source.replacen("(component", "(component (import \"disk\" (func))", 1));
    assert!(
        observe(&with_import, cap, "1", b"/wA=")
            .unwrap_err()
            .contains("unexpected provider import")
    );
}

#[test]
fn derives_sensor_build_and_rejects_tampered_import() {
    use sha2::{Digest, Sha256};
    use std::{fs, path::Path, process::Command};
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let package = dir.join("assembly");
    fs::create_dir(&package).unwrap();
    let meter = dir.join("meter");
    fs::create_dir_all(meter.join("src")).unwrap();
    fs::write(
        meter.join("Cargo.toml"),
        "[package]\nname='meter'\nversion='0.1.0'\nedition='2024'",
    )
    .unwrap();
    fs::write(meter.join("src/lib.rs"),"pub fn source()->Result<String,()>{Ok(String::new())} pub fn select(_:String,key:&str)->Result<String,()>{Ok(key.into())}").unwrap();
    fs::write(package.join("Cargo.toml"),"[workspace]\n[package]\nname='sensor'\nversion='0.1.0'\nedition='2024'\n[dependencies]\nmeter={path='../meter'}\n[[bin]]\nname='sensor'\npath='generated/main.rs'").unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .current_dir(&package)
            .args(["generate-lockfile", "--offline"])
            .status()
            .unwrap()
            .success()
    );
    let write = |file: &str, v: serde_json::Value| {
        fs::write(dir.join(file), serde_json::to_vec(&v).unwrap()).unwrap()
    };
    let pin = |p: &Path| {
        Sha256::digest(fs::read(p).unwrap())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    write(
        "lib.json",
        json!({"format":"oddlang-application-library-v1","transforms":[{"id":"urn:sensor:select","parameters":["key"],"errors":[]}]}),
    );
    write(
        "graph",
        json!({"format":"oddlang-application-v1","operations":[{"id":"urn:sensor:source","result":"text","onSuccess":{"stdout":"result-line","exit":0},"onError":{"exit":1}}],"routes":[{"argv":[],"operation":"urn:sensor:source","transforms":[{"operation":"urn:sensor:select","arguments":["old"],"onError":{"exit":2}}]}],"imports":[{"path":"lib.json","sha256":pin(&dir.join("lib.json"))}],"unmatched":{"exit":2}}),
    );
    write(
        "overlay",
        json!({"format":"oddlang-application-rust-v1","functions":[{"operation":"urn:sensor:source","path":["meter","source"]},{"operation":"urn:sensor:select","path":["meter","select"]}]}),
    );
    write(
        "contract",
        json!({"format":"oddlang-test-contract-v1","roles":{"urn:role:observer":["urn:sensor:control"]}}),
    );
    let mut artifacts = serde_json::Map::new();
    for (name, p, role) in [
        ("manifest", package.join("Cargo.toml"), "fixture"),
        ("lock", package.join("Cargo.lock"), "fixture"),
        ("overlay", dir.join("overlay"), "fixture"),
        ("graph", dir.join("graph"), "fixture"),
        ("lib", dir.join("lib.json"), "fixture"),
        ("cargo", Path::new(env!("CARGO")).into(), "fixture"),
        (
            "compiler",
            env!("CARGO_BIN_EXE_oddlang").into(),
            "candidate",
        ),
    ] {
        artifacts.insert(name.into(), json!({"path":p,"sha256":pin(&p),"role":role}));
    }
    write(
        "bindings",
        json!({"format":"oddlang-test-bindings-v1","artifacts":artifacts,"builds":{"rust":{"manifest":"manifest","lock":"lock","overlay":"overlay","cargo":"cargo","sourceDir":"generated","binary":"sensor","timeoutMs":30000}}}),
    );
    let steps = json!([
        {"kind":"copy","id":"graph","artifact":"graph","to":"flow"},
        {"kind":"copy","id":"library","artifact":"lib","to":"lib.json"},
        {"kind":"replace-argument","id":"edit","path":"flow","operation":"urn:sensor:select","index":0,"value":"new","matches":1},
        {"kind":"build","id":"build","graph":"flow","provider":"rust"},
        {"kind":"invoke-built","id":"run","build":"build","argv":[]},
        {"kind":"expect","id":"expect","actual":"run","status":0,"stdout":"new\n","stderr":""},
        {"kind":"append","id":"tamper","path":"lib.json","bytes":"\n"},
        {"kind":"invoke","id":"check","artifact":"compiler","argv":["application","check","flow"]},
        {"kind":"expect","id":"reject","actual":"check","status":1,"stdout":"","stderr":"application library digest mismatch for lib.json\n"}
    ]);
    write(
        "suite",
        json!({"format":"oddlang-test-v1","id":"urn:sensor:controls","contract":{"path":"contract","sha256":pin(&dir.join("contract"))},"roles":["urn:role:observer"],"complete":true,"cases":[{"role":"urn:role:observer","id":"urn:test:controls","covers":["urn:sensor:control"],"steps":steps}]}),
    );
    let run = Command::new(env!("CARGO_BIN_EXE_oddlang"))
        .env("RUSTC_WRAPPER", dir.join("unwanted-wrapper"))
        .current_dir(dir)
        .args(["test", "run", "suite", "bindings", "--report", "report"])
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{} {:?}",
        String::from_utf8_lossy(&run.stderr),
        fs::read_to_string(dir.join("report"))
    );
}
