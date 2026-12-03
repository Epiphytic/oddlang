//! Derive a fresh graph value only after checking every selected transform.
use serde_json::Value;

pub fn replace_argument(
    graph: &Value,
    operation: &str,
    index: usize,
    value: &str,
    expected: usize,
) -> Result<Value, String> {
    if expected == 0 {
        return Err("expected mutation count must be positive".into());
    }
    let mut changed = graph.clone();
    let mut count = 0;
    for route in changed["routes"]
        .as_array_mut()
        .ok_or("expected application routes")?
    {
        if let Some(transforms) = route.get_mut("transforms") {
            for step in transforms.as_array_mut().ok_or("invalid transforms")? {
                if step["operation"] == operation {
                    let arg = step["arguments"]
                        .get_mut(index)
                        .filter(|v| v.is_string())
                        .ok_or("unknown transform argument")?;
                    *arg = Value::String(value.into());
                    count += 1;
                }
            }
        }
    }
    if count != expected {
        return Err(format!(
            "mutation expected {expected} matches, selected {count}"
        ));
    }
    Ok(changed)
}
