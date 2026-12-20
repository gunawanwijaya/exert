//! Shared constants, CLI flag helpers, subprocess wrappers, and file walkers for `exert_tool`.

use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

pub(crate) const DEFAULT_BUNDLE_DIR: &str = "target/.cache/exert/bundle";

pub(crate) const DEFAULT_FRAG_DIR: &str = "target/.cache/exert/fragments";

pub(crate) const DEFAULT_MIN_CORE_LINES: f64 = 90.0;

pub(crate) const DEFAULT_MIN_TOTAL_LINES: f64 = 85.0;

pub(crate) const DEFAULT_MIN_TOTAL_FUNCS: f64 = 85.0;

pub(crate) const DEFAULT_ADMIN_BUDGET: u64 = 262_144;

pub(crate) const DEFAULT_BUDGETS: &[&str] = &[
    "exert-cli|`exert` (release CLI)|target/release/exert|exert|2000000",
    "exert-wasm|`exert.wasm` (`wasm32` `ffi`)|target/wasm32-unknown-unknown/release/exert.wasm|exert.wasm|450000",
];

pub(crate) const DEFAULT_DEF_SOURCES: &[&str] = &["src/**/*.rs"];

pub(crate) fn flag_val<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let idx = args.iter().position(|a| a == flag)?;
    args.get(idx + 1)
        .filter(|v| !v.starts_with("--"))
        .map(String::as_str)
}

pub(crate) fn flag_list(args: &[String], flag: &str) -> Vec<String> {
    let Some(idx) = args.iter().position(|a| a == flag) else {
        return Vec::new();
    };
    args[idx + 1..]
        .iter()
        .take_while(|v| !v.starts_with("--"))
        .cloned()
        .collect()
}

pub(crate) fn flag_f64(args: &[String], flag: &str, default: f64) -> Result<f64, String> {
    match flag_val(args, flag) {
        Some(raw) => raw
            .parse::<f64>()
            .map_err(|e| format!("[tool] invalid float for {flag} ('{raw}'): {e}")),
        None => Ok(default),
    }
}

pub(crate) fn exec_status(bin: &str, args: &[&str]) -> Result<(), String> {
    let st = Command::new(bin)
        .args(args)
        .status()
        .map_err(|e| format!("{bin}: {e}"))?;
    if st.success() {
        Ok(())
    } else {
        Err(format!("{bin} {} exited {st}", args.join(" ")))
    }
}

pub(crate) fn exec_output(bin: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(bin)
        .args(args)
        .output()
        .map_err(|e| format!("failed to run {bin}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        Err(format!(
            "{bin} {} failed:\n{stderr}{stdout}",
            args.join(" ")
        ))
    }
}

pub(crate) fn exit_from(res: Result<(), String>) -> ExitCode {
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::FAILURE
        }
    }
}

pub(crate) fn walk_rs(dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            walk_rs(&p, out);
        } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
            out.push(p.to_string_lossy().into_owned());
        }
    }
}
