use std::path::Path;

/// Stage files on the destination filesystem so publication can rename them.
pub(crate) fn stage_for(path: &Path) -> Result<tempfile::TempDir, String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    tempfile::tempdir_in(parent).map_err(|error| error.to_string())
}
