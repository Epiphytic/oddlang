//! Versioned, side-effect-free observation providers share the component host.
pub mod cargo;
use crate::providers::{ProviderOutput, Registry};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
pub fn observe(
    registry: &Registry,
    capability: &str,
    version: &str,
    input: &[u8],
) -> Result<(Vec<u8>, Value), String> {
    if capability != "urn:oddlang:test:decode-base64" || version != "1" {
        return Err("unknown test observation signature".into());
    }
    let (mut out, receipt) = registry.run(
        "observe",
        capability,
        version,
        json!({"bytes":STANDARD.encode(input)}),
        &[],
        || {
            let decoded = STANDARD.decode(input).map_err(|e| e.to_string())?;
            Ok(ProviderOutput {
                artifacts: [("observation.bin".into(), decoded)].into(),
                ..Default::default()
            })
        },
    )?;
    if out.artifacts.len() != 1 {
        return Err("expected one observation".into());
    }
    Ok((
        out.artifacts
            .remove("observation.bin")
            .ok_or("missing observation.bin")?,
        receipt,
    ))
}
