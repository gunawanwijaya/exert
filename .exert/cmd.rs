//! Core build/test/check/clean/purge workflow commands for `exert_tool`.

use crate::size::build_ui_bundle;
use crate::util::{DEFAULT_BUNDLE_DIR, exec_status};
use std::fs;
use std::io;
use std::path::Path;

pub(crate) fn cmd_build() -> Result<(), String> {
    exec_status(
        "cargo",
        &["build", "--profile", "release-fast", "--features", "mcp"],
    )
}

pub(crate) fn cmd_test() -> Result<(), String> {
    exec_status("cargo", &["test", "--all-features"])?;
    if Path::new("web/node_modules").is_dir() {
        exec_status("npm", &["--prefix", "web", "run", "test"])?;
    }
    Ok(())
}

pub(crate) fn cmd_check() -> Result<(), String> {
    cmd_build()?;
    let mut rows = Vec::new();
    let mut failures = Vec::new();
    build_ui_bundle(Path::new(DEFAULT_BUNDLE_DIR), &mut rows, &mut failures);
    if !failures.is_empty() {
        return Err(failures.join("\n"));
    }
    exec_status(
        "./target/release-fast/exert",
        &["-F", "speed=fast", "-j", "4"],
    )
}

pub(crate) fn cmd_clean() -> Result<(), String> {
    exec_status("cargo", &["clean", "-p", "exert"])
}

pub(crate) fn cmd_purge() -> Result<(), String> {
    match fs::remove_dir_all("target") {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("[tool] purge target failed: {e}")),
    }
}
