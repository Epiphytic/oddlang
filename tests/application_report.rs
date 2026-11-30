use serde_json::{Value, json};
use std::{fs, process::Command};

fn inspect(graph: &Value) -> std::process::Output {
    let workspace = tempfile::tempdir().unwrap();
    let file = workspace.path().join("graph.json");
    fs::write(&file, serde_json::to_vec(graph).unwrap()).unwrap();
    Command::new(env!("CARGO_BIN_EXE_oddlang"))
        .args(["application", "inspect"])
        .arg(file)
        .output()
        .unwrap()
}

#[test]
fn reports_typed_edges_and_terminal_errors_in_route_scope() {
    let guard =
        json!({"operation":"urn:example:ready","onError":{"errorPrefix":"unavailable: ","exit":4}});
    let transform = json!({"operation":"urn:example:clean","arguments":["/temp","reading: "],"onError":{"exit":3}});
    let mut graph = json!({
        "format":"oddlang-application-v1", "startup":[guard.clone(),guard.clone()],
        "routes":[
            {"argv":["raw"],"operation":"urn:example:read"},
            {"argv":["clean"],"guards":[guard],"operation":"urn:example:read","transforms":[transform.clone(), transform]}
        ],
        "operations":[{"id":"urn:example:read","result":"text","onSuccess":{"stdout":"result-line","exit":0},"onError":{"stderr":"no value","exit":2}}],
        "unmatched":{"stderr":"no route","exit":64}
    });
    let output = inspect(&graph);
    assert!(output.status.success(), "{:?}", output.stderr);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["startup"][0]["onSuccess"], json!({"step":1}));
    assert_eq!(report["startup"][1]["onSuccess"], json!({"dispatch":true}));
    let routes = &report["dispatch"]["routes"];
    assert_eq!(routes[0]["argv"], json!(["clean"]));
    let steps = &routes[0]["steps"];
    assert_eq!(steps[0]["result"], "unit");
    assert_eq!(
        steps[0]["onError"]["stderr"],
        json!({"kind":"provider-error-line","prefix":"unavailable: "})
    );
    assert_eq!(steps[0]["onSuccess"], json!({"step":1}));
    assert_eq!(
        steps[1]["onError"]["stderr"],
        json!({"kind":"literal-line","text":"no value"})
    );
    for index in [2usize, 3] {
        assert_eq!(
            steps[index]["input"],
            json!({"type":"text","fromStep":index-1,"ownership":"move"})
        );
        assert_eq!(steps[index]["onError"], json!({"stderr":null,"exit":3}));
    }
    assert_eq!(steps[1]["arguments"], json!([]));
    assert_eq!(
        steps[2]["arguments"],
        json!([{"type":"text","literal":"/temp"},{"type":"text","literal":"reading: "}])
    );
    assert_eq!(steps[3]["onSuccess"], json!({"terminal":"success"}));
    assert_eq!(routes[0]["success"]["stdout"]["fromStep"], 3);
    assert_eq!(routes[1]["steps"][0]["operation"], steps[1]["operation"]);
    assert_eq!(routes[1]["success"]["stdout"]["fromStep"], 0);
    assert_eq!(report["dispatch"]["unmatched"]["exit"], 64);

    graph["routes"].as_array_mut().unwrap().reverse();
    assert_eq!(inspect(&graph).stdout, output.stdout);
    graph["routes"][0]["argv"] = json!(["raw"]);
    let invalid = inspect(&graph);
    assert!(!invalid.status.success());
    assert!(invalid.stdout.is_empty());
    assert!(
        String::from_utf8(invalid.stderr)
            .unwrap()
            .contains("ambiguous")
    );
}
