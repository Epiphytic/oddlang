//! Inspect the validated application without resolving language-specific bindings.
use super::graph::{Graph, Rejection, Step};
use serde_json::{Value, json};

fn rejection(outcome: &Rejection) -> Value {
    let stderr = if let Some(text) = &outcome.stderr {
        json!({"kind": "literal-line", "text": text})
    } else if let Some(prefix) = &outcome.error_prefix {
        json!({"kind": "provider-error-line", "prefix": prefix})
    } else {
        Value::Null
    };
    json!({"stderr": stderr, "exit": outcome.exit})
}

// Step indices belong to one startup or route sequence. A provider can occur
// multiple times, including at different positions in the very same route.
fn guards(steps: &[Step], next_after_last: Value) -> Vec<Value> {
    steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let next = if index + 1 == steps.len() {
                next_after_last.clone()
            } else {
                json!({"step": index + 1})
            };
            json!({
                "kind": "guard", "operation": step.operation, "result": "unit",
                "onSuccess": next, "onError": rejection(&step.on_error),
            })
        })
        .collect()
}

pub(super) fn inspect(graph: &Graph) -> Result<String, String> {
    let routes: Vec<_> = graph
        .routes
        .iter()
        .map(|route| {
            let op = &graph.operations[&route.operation];
            let source = route.guards.len();
            let mut steps = guards(&route.guards, json!({"step": source}));
            for (index, (name, error, arguments)) in
                std::iter::once((&route.operation, &op.on_error, &[][..]))
                    .chain(
                        route.transforms.iter().map(|step| {
                            (&step.operation, &step.on_error, step.arguments.as_slice())
                        }),
                    )
                    .enumerate()
            {
                let position = source + index;
                let next = if index == route.transforms.len() {
                    json!({"terminal": "success"})
                } else {
                    json!({"step": position + 1})
                };
                let input = if index == 0 {
                    Value::Null
                } else {
                    json!({"fromStep": position - 1, "type": "text", "ownership": "move"})
                };
                let literals: Vec<_> = arguments
                    .iter()
                    .map(|value| json!({"type": "text", "literal": value}))
                    .collect();
                steps.push(json!({
                    "kind": if index == 0 { "source" } else { "transform" },
                    "operation": name, "input": input, "arguments": literals, "result": "text",
                    "onSuccess": next, "onError": rejection(error),
                }));
            }
            json!({
                "argv": route.argv, "steps": steps, "success": {
                    "stdout": {"kind": "result-line", "fromStep": source + route.transforms.len()},
                    "exit": op.on_success.exit
                }
            })
        })
        .collect();
    let report = json!({
        "format": "oddlang-application-report-v1",
        "startup": guards(&graph.startup, json!({"dispatch": true})),
        "dispatch": {"match": "exact-argv", "routes": routes, "unmatched": rejection(&graph.unmatched)}
    });
    serde_json::to_string_pretty(&report).map_err(|error| error.to_string())
}
