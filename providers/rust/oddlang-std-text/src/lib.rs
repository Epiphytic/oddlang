//! Rust bindings for the Oddlang standard text operation contracts.
use serde_json::Value;

pub fn pointer_string(document: String, pointer: &str) -> Result<String, &'static str> {
    let parsed: Value = serde_json::from_str(&document).map_err(|_| "invalid JSON document")?;
    parsed
        .pointer(pointer)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or("expected a string at the selected pointer")
}

pub fn prepend(value: String, prefix: &str) -> Result<String, std::convert::Infallible> {
    Ok(format!("{prefix}{value}"))
}
