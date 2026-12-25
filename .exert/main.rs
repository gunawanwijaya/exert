//! Unified modular dev/CI automation tool for exert.

mod actions;
mod checks;
mod cmd;
mod cov;
mod docs;
mod size;
mod util;

use crate::actions::cmd_actions;
use crate::checks::cmd_hooks;
use crate::cmd::{cmd_build, cmd_check, cmd_clean, cmd_purge, cmd_test};
use crate::cov::cmd_cov;
use crate::docs::cmd_sync;
use crate::size::{build_ui_bundle, cmd_size, pack_public_demos_archive};
use crate::util::{DEFAULT_BUNDLE_DIR, exit_from, flag_val};
use std::env;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let write = args.iter().any(|a| a == "--write");

    let res = match args.first().map(String::as_str) {
        Some("build") => cmd_build(),
        Some("test") => cmd_test(),
        Some("check") => cmd_check(),
        Some("clean") => cmd_clean(),
        Some("purge") => cmd_purge(),
        Some("ui") => {
            let dir = flag_val(&args[1..], "--bundle-dir").unwrap_or(DEFAULT_BUNDLE_DIR);
            let demos_archive = flag_val(&args[1..], "--demos-archive");
            let mut rows = Vec::new();
            let mut failures = Vec::new();
            build_ui_bundle(Path::new(dir), &mut rows, &mut failures);
            if failures.is_empty()
                && let Some(archive_path) = demos_archive
                && let Err(e) = pack_public_demos_archive(Path::new(dir), Path::new(archive_path))
            {
                failures.push(e);
            }
            if failures.is_empty() {
                println!("{{\"data\":{{\"bundle_dir\":\"{dir}\",\"ok\":true}}}}");
                Ok(())
            } else {
                Err(failures.join("\n"))
            }
        }
        Some("size") => cmd_size(&args[1..]),
        Some("actions") => cmd_actions(write),
        Some("cov") => cmd_cov(&args[1..]),
        Some("sync") => cmd_sync(&args[1..], write),
        Some("x08") => cmd_sync(&args[1..], false),
        Some("x01" | "x02" | "x05" | "x07" | "install") => cmd_hooks(&args[0]),
        Some("hooks") => cmd_hooks(args.get(1).map(String::as_str).unwrap_or("all")),
        _ => {
            eprintln!(
                "Usage: tool <build|test|check|clean|purge|ui|size|actions|cov|sync|x01|x02|x05|x07|x08|install|hooks> [options]"
            );
            return ExitCode::from(2);
        }
    };
    exit_from(res)
}
