//! Portable, pinned conformance suites.
mod model;

pub fn check(suite: &std::path::Path, bindings: &std::path::Path) -> Result<String, String> {
    Ok(model::check(suite, bindings)?.inventory.to_string())
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod process;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod runner;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub use runner::run;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn run(_: &std::path::Path, _: &std::path::Path, _: &std::path::Path) -> Result<(), String> {
    Err("process runner requires Linux or macOS".into())
}

pub mod mutation;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub mod providers;

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod lifecycle;
