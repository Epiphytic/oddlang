//! Build a disposable sibling package so relative Cargo path dependencies retain their meaning.
use super::super::{
    model::Build,
    process::{self, Status},
};
use serde_json::Value;
use std::{fs, path::Path, process::Command};

pub fn build(
    config: &Build,
    manifest: &Path,
    lock: &Path,
    graph: &Path,
    overlay: &Path,
    executable: &Path,
    cargo: &Path,
) -> Result<(), String> {
    let canonical_manifest = manifest.canonicalize().map_err(|e| e.to_string())?;
    let package = canonical_manifest
        .parent()
        .and_then(Path::parent)
        .ok_or("missing package parent")?;
    let stage = tempfile::Builder::new()
        .prefix(".oddlang-build-")
        .tempdir_in(package)
        .map_err(|e| e.to_string())?;
    let root = stage.path();
    fs::copy(manifest, root.join("Cargo.toml")).map_err(|e| e.to_string())?;
    fs::copy(lock, root.join("Cargo.lock")).map_err(|e| e.to_string())?;
    crate::application::build_rust(graph, overlay, &root.join(&config.source_dir))?;
    let mut cmd = Command::new(cargo);
    cmd.env_clear();
    for key in [
        "PATH",
        "HOME",
        "CARGO_HOME",
        "RUSTUP_HOME",
        "RUSTUP_TOOLCHAIN",
        "TMPDIR",
        "DEVELOPER_DIR",
        "SDKROOT",
        "MACOSX_DEPLOYMENT_TARGET",
        "EPIPHYTIC_EXECUTION_ID",
    ] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd.current_dir(root).envs(&config.env).args([
        "build",
        "--offline",
        "--locked",
        "--release",
        "--message-format=json",
        "--bin",
        &config.binary,
    ]);
    if let Some(target) = &config.target {
        cmd.args(["--target", target]);
    }
    // Each concurrent mutation owns its final binaries, even if the caller sets CARGO_TARGET_DIR.
    cmd.arg("--target-dir").arg(root.join("target"));
    let output = process::invoke(cmd, &[], config.timeout_ms, 16 * 1024 * 1024)
        .map_err(|e| e.to_string())?;
    if output.status != Status::Exit(0) {
        return Err(format!(
            "Cargo build {:?}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let mut found = Vec::new();
    for line in output
        .stdout
        .split(|b| *b == b'\n')
        .filter(|s| !s.is_empty())
    {
        let msg: Value = serde_json::from_slice(line).map_err(|e| e.to_string())?;
        if msg["reason"] == "compiler-artifact"
            && msg["target"]["name"] == config.binary
            && let Some(path) = msg["executable"].as_str()
        {
            found.push(path.to_owned())
        }
    }
    let [built] = found.as_slice() else {
        return Err("expected exactly one Cargo binary artifact".into());
    };
    fs::copy(built, executable).map_err(|e| e.to_string())?;
    Ok(())
}
