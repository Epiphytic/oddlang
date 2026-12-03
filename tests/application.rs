use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn graph() -> Value {
    json!({
        "format": "oddlang-application-v1",
        "startup": [{"operation": "urn:sensor:open", "onError": {"stderr":"unavailable", "exit":9}}],
        "routes": [
            {"argv":["describe", "temperature"], "operation":"urn:sensor:label",
             "guards":[{"operation":"urn:sensor:permit", "onError":{"errorPrefix":"sensor: ", "exit":4}}],
             "transforms":[{"operation":"urn:report:format","arguments":["Reading {°}", ": "],"onError":{"errorPrefix":"format: ","exit":7}}]},
            {"argv":[], "operation":"urn:sensor:label"}
        ],
        "operations": [{"id":"urn:sensor:label","result":"text",
            "onSuccess":{"stdout":"result-line","exit":3}, "onError":{"stderr":"no label","exit":5}}],
        "unmatched":{"stderr":"unknown sensor command","exit":2}
    })
}

fn binding() -> Value {
    json!({
        "format":"oddlang-application-rust-v1", "functions":[
          {"operation":"urn:sensor:label","path":["meter","label"]},
          {"operation":"urn:sensor:open","path":["meter","open"]},
          {"operation":"urn:sensor:permit","path":["meter","permit"]},
          {"operation":"urn:report:format","path":["report","format"]}
        ]
    })
}

fn write(path: &Path, value: &Value) {
    fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
}

fn cli(args: &[&str], dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_oddlang"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn verify(output: Output, status: i32, stdout: &[u8], stderr: &[u8]) {
    assert_eq!(
        output.status.code(),
        Some(status),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, stdout);
    assert_eq!(output.stderr, stderr);
}

#[test]
fn imported_package_obeys_argument_routes_guard_order_and_terminal_outcomes() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    write(&dir.join("graph.json"), &graph());
    write(&dir.join("rust.json"), &binding());
    verify(
        cli(&["application", "check", "graph.json"], dir),
        0,
        b"",
        b"",
    );
    verify(
        cli(
            &[
                "application",
                "build",
                "rust",
                "graph.json",
                "rust.json",
                "src",
            ],
            dir,
        ),
        0,
        b"",
        b"",
    );

    fs::create_dir_all(dir.join("meter/src")).unwrap();
    fs::write(dir.join("Cargo.toml"), "[workspace]\n[package]\nname='thermostat'\nversion='0.1.0'\nedition='2024'\n[dependencies]\nmeter={path='meter'}\nreport={path='report'}\n").unwrap();
    fs::write(
        dir.join("meter/Cargo.toml"),
        "[package]\nname='meter'\nversion='1.0.0'\nedition='2024'\n",
    )
    .unwrap();
    fs::write(dir.join("meter/src/lib.rs"), r#"
pub fn open() -> Result<(), ()> { if std::env::var_os("SENSOR_OPEN_FAIL").is_some() {Err(())} else {Ok(())} }
pub fn permit() -> Result<(), &'static str> { if std::env::var_os("SENSOR_DENIED").is_some() {Err("offline")} else {Ok(())} }
pub fn label() -> Result<String, ()> { if std::env::var_os("SENSOR_UNLABELED").is_some() {Err(())} else {Ok("21°C".into())} }
"#).unwrap();
    fs::create_dir_all(dir.join("report/src")).unwrap();
    fs::write(
        dir.join("report/Cargo.toml"),
        "[package]\nname='report'\nversion='1.0.0'\nedition='2024'\n",
    )
    .unwrap();
    fs::write(
        dir.join("report/src/lib.rs"),
        r#"
pub fn format(value: String, label: &str, delimiter: &str) -> Result<String, &'static str> {
    if std::env::var_os("REPORT_UNAVAILABLE").is_some() { return Err("busy"); }
    Ok(format!("{label}{delimiter}{value}"))
}
"#,
    )
    .unwrap();
    let target = dir.join("target");
    let build = Command::new(env!("CARGO"))
        .args(["build", "--offline", "--target-dir"])
        .arg(&target)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let binary = target
        .join("debug")
        .join(format!("thermostat{}", std::env::consts::EXE_SUFFIX));
    let run = |args: &[&str], envs: &[&str]| {
        let mut cmd = Command::new(&binary);
        cmd.args(args);
        for var in [
            "SENSOR_OPEN_FAIL",
            "SENSOR_DENIED",
            "SENSOR_UNLABELED",
            "REPORT_UNAVAILABLE",
        ] {
            cmd.env_remove(var);
        }
        for var in envs {
            cmd.env(var, "1");
        }
        cmd.output().unwrap()
    };
    verify(
        run(&["describe", "temperature"], &[]),
        3,
        "Reading {°}: 21°C\n".as_bytes(),
        b"",
    );
    verify(
        run(&["describe", "temperature"], &["REPORT_UNAVAILABLE"]),
        7,
        b"",
        b"format: busy\n",
    );
    verify(run(&[], &["SENSOR_DENIED"]), 3, "21°C\n".as_bytes(), b"");
    verify(
        run(
            &["describe", "temperature"],
            &["SENSOR_DENIED", "SENSOR_UNLABELED"],
        ),
        4,
        b"",
        b"sensor: offline\n",
    );
    verify(run(&[], &["SENSOR_UNLABELED"]), 5, b"", b"no label\n");
    verify(run(&["describe"], &[]), 2, b"", b"unknown sensor command\n");
    verify(
        run(&["describe"], &["SENSOR_OPEN_FAIL"]),
        9,
        b"",
        b"unavailable\n",
    );
}

#[test]
fn rejects_ambiguous_graphs_bad_bindings_and_existing_output() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let check = |graph: &Value| {
        write(&dir.join("graph"), graph);
        let result = cli(&["application", "check", "graph"], dir);
        assert!(!result.status.success());
        String::from_utf8(result.stderr).unwrap()
    };
    let mut g = graph();
    g["routes"][0]["argv"] = json!([]);
    assert!(check(&g).contains("ambiguous"));
    let mut g = graph();
    g["routes"][0]["operation"] = json!("urn:sensor:missing");
    assert!(check(&g).contains("unknown route"));
    let mut g = graph();
    g["unmatched"]["errorPrefix"] = json!("unavailable");
    assert!(check(&g).contains("two stderr sources"));
    let mut g = graph();
    g["startup"][0]["operation"] = json!("urn:sensor:label");
    assert!(check(&g).contains("conflicting result types"));
    let mut g = graph();
    g["routes"][1]["transforms"] = g["routes"][0]["transforms"].clone();
    g["routes"][1]["transforms"][0]["arguments"] = json!([]);
    assert!(check(&g).contains("conflicting step types"));
    let mut g = graph();
    g["startup"][0]["arguments"] = json!(["invalid"]);
    assert!(check(&g).contains("unexpected arguments on guard"));
    write(&dir.join("graph"), &graph());
    let build = || {
        cli(
            &["application", "build", "rust", "graph", "rust", "out"],
            dir,
        )
    };
    for path in [
        json!(["meter", "f(); //"]),
        json!(["self", "label"]),
        json!(["meter"]),
    ] {
        let mut b = binding();
        b["functions"][0]["path"] = path;
        write(&dir.join("rust"), &b);
        assert!(!build().status.success());
        assert!(!dir.join("out").exists());
    }
    let mut b = binding();
    b["functions"].as_array_mut().unwrap().pop();
    write(&dir.join("rust"), &b);
    assert!(!build().status.success());
    write(&dir.join("rust"), &binding());
    fs::create_dir(dir.join("out")).unwrap();
    fs::write(dir.join("out/main.rs"), "existing").unwrap();
    assert!(!build().status.success());
    assert_eq!(fs::read(dir.join("out/main.rs")).unwrap(), b"existing");
}

#[test]
fn portable_library_serves_multiple_graphs_and_checks_its_pin() {
    use sha2::{Digest, Sha256};

    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let library = dir.join("library.json");
    let operation = graph()["operations"][0].clone();
    let mut other = operation.clone();
    other["id"] = json!("urn:sensor:height");
    write(
        &library,
        &json!({"format": "oddlang-application-library-v1","operations":[operation, other]}),
    );
    let digest: String = Sha256::digest(fs::read(&library).unwrap())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let pin = json!({"path":"library.json","sha256":digest});
    let mut app = graph();
    app.as_object_mut().unwrap().remove("operations");
    app["imports"] = json!([pin]);
    for (i, id) in ["urn:sensor:label", "urn:sensor:height"].iter().enumerate() {
        for route in app["routes"].as_array_mut().unwrap() {
            route["operation"] = json!(id);
        }
        let mut b = binding();
        b["functions"][0]["operation"] = json!(id);
        write(&dir.join("binding"), &b);
        let file = format!("graph-{i}.json");
        write(&dir.join(&file), &app);
        verify(cli(&["application", "check", &file], dir), 0, b"", b"");
        let dest = format!("src-{i}");
        verify(
            cli(
                &["application", "build", "rust", &file, "binding", &dest],
                dir,
            ),
            0,
            b"",
            b"",
        );
    }
    assert_eq!(
        fs::read(dir.join("src-0/main.rs")).unwrap(),
        fs::read(dir.join("src-1/main.rs")).unwrap()
    );
    let check = |graph: &Value| {
        write(&dir.join("graph"), graph);
        let o = cli(
            &[
                "application",
                "build",
                "rust",
                "graph",
                "binding",
                "bad-output",
            ],
            dir,
        );
        assert!(!o.status.success());
        assert!(!dir.join("bad-output").exists());
        String::from_utf8(o.stderr).unwrap()
    };
    app["imports"] = json!([pin, pin]);
    assert!(check(&app).contains("duplicate application library path"));
    app["imports"] = json!([pin]);
    app["operations"] = json!([other]);
    assert!(check(&app).contains("duplicate application operation"));
    app["operations"] = json!([]);
    app["imports"][0]["path"] = json!("../escape");
    assert!(check(&app).contains("invalid cache path"));
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        let copy = outside.path().join("library.json");
        fs::copy(&library, &copy).unwrap();
        std::os::unix::fs::symlink(&copy, dir.join("linked.json")).unwrap();
        app["imports"][0]["path"] = json!("linked.json");
        assert!(check(&app).contains("escapes root"));
    }
    app["imports"] = json!([pin]);
    fs::write(&library, b"{}").unwrap();
    assert!(check(&app).contains("digest mismatch"));
}

#[test]
fn pinned_transform_library_constrains_sensor_binding() {
    use sha2::{Digest, Sha256};
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let library = fs::read("stdlib/text/library.json").unwrap();
    let digest: String = Sha256::digest(&library)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    fs::write(dir.join("library.json"), library).unwrap();
    let mut app = graph();
    app["imports"] = json!([{"path":"library.json", "sha256":digest}]);
    let pointer = "urn:oddlang:std:json:pointer-string";
    let prepend = "urn:oddlang:std:text:prepend";
    app["routes"][0]["transforms"] = json!([
        {"operation":pointer,"arguments":["/reading"],"onError":{"exit":1}},
        {"operation":prepend,"arguments":["温度 "],"onError":{"exit":2}}
    ]);
    let mut overlay = binding();
    overlay["functions"].as_array_mut().unwrap().pop();
    for (operation, name) in [(pointer, "pointer_string"), (prepend, "prepend")] {
        overlay["functions"]
            .as_array_mut()
            .unwrap()
            .push(json!({"operation":operation,"path":["sensor_text",name]}));
    }
    let provider_root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("providers/rust/oddlang-std-text");
    fs::create_dir_all(dir.join("replacement/src")).unwrap();
    fs::write(dir.join("replacement/Cargo.toml"), format!("[package]\nname='replacement'\nversion='1.0.0'\nedition='2024'\n[dependencies]\noddlang-std-text={{path={provider_root:?}}}")).unwrap();
    fs::write(dir.join("replacement/src/lib.rs"), "pub use oddlang_std_text::pointer_string; pub fn prepend(value:String,prefix:&str)->Result<String,()>{Ok([prefix,&value].concat())}").unwrap();
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/lib.rs"), r##"pub fn open()->Result<(),()>{Ok(())} pub fn permit()->Result<(),String>{Ok(())} pub fn label()->Result<String,()>{Ok(r#"{"reading":"21°C","other":"18°C"}"#.into())}"##).unwrap();
    let manifest = format!(
        "[workspace]\n[package]\nname='meter'\nversion='0.1.0'\nedition='2024'\n[dependencies]\nsensor_text={{package='oddlang-std-text',path={provider_root:?}}}\nreplacement={{path='replacement'}}\n"
    );
    write(&dir.join("rust"), &overlay);
    for (i, (path, label, provider)) in [
        ("/reading", "温度 ", "sensor_text"),
        ("/other", "温度 ", "sensor_text"),
        ("/reading", "reading ", "replacement"),
    ]
    .into_iter()
    .enumerate()
    {
        app["routes"][0]["transforms"][0]["arguments"][0] = json!(path);
        app["routes"][0]["transforms"][1]["arguments"][0] = json!(label);
        for binding in &mut overlay["functions"].as_array_mut().unwrap()[3..] {
            binding["path"][0] = json!(provider);
        }
        write(&dir.join("graph"), &app);
        write(&dir.join("rust"), &overlay);
        let dest = format!("out-{i}");
        verify(
            cli(
                &["application", "build", "rust", "graph", "rust", &dest],
                dir,
            ),
            0,
            b"",
            b"",
        );
        let source = fs::read_to_string(dir.join(&dest).join("main.rs")).unwrap();
        assert!(source.find("::pointer_string;").unwrap() < source.find("::prepend;").unwrap());
        fs::write(
            dir.join("Cargo.toml"),
            format!("{manifest}\n[[bin]]\nname='sensor'\npath='{dest}/main.rs'\n"),
        )
        .unwrap();
        let build = Command::new(env!("CARGO"))
            .args(["build", "--offline", "--bin", "sensor"])
            .env("CARGO_TARGET_DIR", dir.join("target"))
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "{}",
            String::from_utf8_lossy(&build.stderr)
        );
        let run = Command::new(
            dir.join("target/debug")
                .join(format!("sensor{}", std::env::consts::EXE_SUFFIX)),
        )
        .args(["describe", "temperature"])
        .output()
        .unwrap();
        verify(
            run,
            3,
            format!(
                "{label}{}\n",
                if path == "/reading" { "21°C" } else { "18°C" }
            )
            .as_bytes(),
            b"",
        );
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/sensor/tests");
        let suite = fixture.join("suite.json");
        if i == 0 {
            let executable = dir
                .join("target/debug")
                .join(format!("sensor{}", std::env::consts::EXE_SUFFIX));
            let sha256: String = Sha256::digest(fs::read(&executable).unwrap())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            write(
                &dir.join("test-bindings"),
                &json!({"format":"oddlang-test-bindings-v1","artifacts":{"sensor":{"role":"candidate","path":executable,"sha256":sha256}}}),
            );
            verify(
                cli(
                    &[
                        "test",
                        "run",
                        suite.to_str().unwrap(),
                        "test-bindings",
                        "--report",
                        "evidence.json",
                    ],
                    dir,
                ),
                0,
                b"",
                b"",
            );
        }
        for token in [path, label, provider] {
            assert!(source.contains(token));
        }
    }
    app["routes"][0]["transforms"][0]["arguments"] = json!([]);
    write(&dir.join("graph"), &app);
    assert!(
        !cli(&["application", "check", "graph"], dir)
            .status
            .success()
    );
}
