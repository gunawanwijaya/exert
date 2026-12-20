//! Release artifact builds, byte budgets, and `admin.min.html` bundling.

use crate::util::{
    DEFAULT_ADMIN_BUDGET, DEFAULT_BUDGETS, DEFAULT_BUNDLE_DIR, DEFAULT_FRAG_DIR, exec_output,
    exec_status, flag_list, flag_val,
};
use std::fs;
use std::path::Path;
use std::process::Command;

pub(crate) struct TargetSpec {
    name: String,
    label: String,
    src_path: String,
    out_name: String,
    budget_bytes: u64,
}

pub(crate) fn parse_budget(raw: &str) -> Result<TargetSpec, String> {
    let parts: Vec<&str> = raw.split('|').collect();
    if parts.len() != 5 {
        return Err(format!(
            "[X03] invalid budget spec '{raw}' (expected 5 '|'-separated fields)"
        ));
    }
    let budget_bytes = parts[4]
        .parse::<u64>()
        .map_err(|e| format!("[X03] invalid budget bytes '{}': {e}", parts[4]))?;
    Ok(TargetSpec {
        name: parts[0].to_string(),
        label: parts[1].to_string(),
        src_path: parts[2].to_string(),
        out_name: parts[3].to_string(),
        budget_bytes,
    })
}

pub(crate) fn fmt_bytes(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    format!("{} B", out.chars().rev().collect::<String>())
}

pub(crate) fn gzip_size(path: &Path) -> u64 {
    Command::new("gzip")
        .args(["-9", "-c"])
        .arg(path)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| o.stdout.len() as u64)
        .unwrap_or(0)
}

pub(crate) fn build_ui_bundle(
    bundle_dir: &Path,
    rows: &mut Vec<String>,
    failures: &mut Vec<String>,
) {
    let esbuild = Path::new("web/node_modules/.bin/esbuild");
    let entry_js = Path::new("web/admin/src/main.js");
    let entry_css = Path::new("web/admin/src/styles.css");
    if !esbuild.is_file() || !entry_js.is_file() || !entry_css.is_file() {
        return;
    }
    let _ = fs::create_dir_all(bundle_dir);
    let _ = fs::remove_dir_all("web/node_modules/.cache/exert");
    let esbuild_str = esbuild.to_string_lossy();

    let Ok(js) = exec_output(
        &esbuild_str,
        &[
            "web/admin/src/main.js",
            "--bundle",
            "--minify",
            "--format=esm",
            "--target=esnext",
        ],
    ) else {
        failures.push(String::from(
            "[X03] esbuild failed while bundling web/admin/index.js",
        ));
        return;
    };
    let Ok(css) = exec_output(
        &esbuild_str,
        &["web/admin/src/styles.css", "--bundle", "--minify"],
    ) else {
        failures.push(String::from(
            "[X03] esbuild failed while bundling web/admin/index.css",
        ));
        return;
    };

    let html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>exert workbench</title><style>{css}</style></head><body><div id=\"app\"></div><script type=\"module\">{js}</script></body></html>\n"
    );
    let ui_path = bundle_dir.join("admin.min.html");
    if let Err(e) = fs::write(&ui_path, html) {
        failures.push(format!("[X03] write admin.min.html: {e}"));
        return;
    }
    let raw = fs::metadata(&ui_path).map(|m| m.len()).unwrap_or(0);
    let gz = gzip_size(&ui_path);
    rows.push(format!(
        "| `admin.min.html` (`web/admin/` + `lmnop@0.6.1`) | **`{}`** | `{}` | `<= {}` |",
        fmt_bytes(raw),
        fmt_bytes(gz),
        fmt_bytes(DEFAULT_ADMIN_BUDGET)
    ));
    if raw > DEFAULT_ADMIN_BUDGET {
        failures.push(format!(
            "[X03] admin.min.html ({raw} B) exceeds budget ({DEFAULT_ADMIN_BUDGET} B)"
        ));
    }
}

pub(crate) fn cmd_size(args: &[String]) -> Result<(), String> {
    let bundle_dir_str = flag_val(args, "--bundle-dir").unwrap_or(DEFAULT_BUNDLE_DIR);
    let frag_dir_str = flag_val(args, "--frag-dir").unwrap_or(DEFAULT_FRAG_DIR);
    let raw_budgets = flag_list(args, "--budgets");
    let budgets: Vec<TargetSpec> = if raw_budgets.is_empty() {
        DEFAULT_BUDGETS
            .iter()
            .map(|s| parse_budget(s))
            .collect::<Result<_, _>>()?
    } else {
        raw_budgets
            .iter()
            .map(|s| parse_budget(s))
            .collect::<Result<_, _>>()?
    };

    let bundle_dir = Path::new(bundle_dir_str);
    let frag_dir = Path::new(frag_dir_str);
    fs::create_dir_all(bundle_dir)
        .and_then(|()| fs::create_dir_all(frag_dir))
        .map_err(|e| e.to_string())?;

    exec_status("cargo", &["build", "--release"])?;
    let has_wasm = exec_status(
        "cargo",
        &[
            "rustc",
            "--lib",
            "--release",
            "--no-default-features",
            "--features",
            "ffi",
            "--target",
            "wasm32-unknown-unknown",
            "--crate-type",
            "cdylib",
        ],
    )
    .is_ok();

    let mut rows = vec![
        String::from("| Artifact | Raw Size | Gzip (L9) | Budget |"),
        String::from("| :--- | ---: | ---: | ---: |"),
    ];
    let mut failures = Vec::new();

    for spec in &budgets {
        if spec.name == "exert-wasm" && !has_wasm {
            continue;
        }
        let src = Path::new(&spec.src_path);
        if !src.is_file() {
            failures.push(format!("missing artifact {}", spec.src_path));
            continue;
        }
        let dst = bundle_dir.join(&spec.out_name);
        if let Err(e) = fs::copy(src, &dst) {
            failures.push(format!("copy {}: {e}", spec.out_name));
            continue;
        }
        let raw = fs::metadata(&dst).map(|m| m.len()).unwrap_or(0);
        let gz = gzip_size(&dst);
        rows.push(format!(
            "| {} | **`{}`** | `{}` | `<= {}` |",
            spec.label,
            fmt_bytes(raw),
            fmt_bytes(gz),
            fmt_bytes(spec.budget_bytes)
        ));
        if raw > spec.budget_bytes {
            failures.push(format!(
                "[X03] {} ({} B) exceeds budget ({} B)",
                spec.name, raw, spec.budget_bytes
            ));
        }
    }

    build_ui_bundle(bundle_dir, &mut rows, &mut failures);
    fs::write(
        frag_dir.join("bench-size.md"),
        format!("{}\n", rows.join("\n")),
    )
    .map_err(|e| e.to_string())?;

    if !failures.is_empty() {
        return Err(failures.join("\n"));
    }
    println!("{{\"data\":{{\"bundle_dir\":\"{bundle_dir_str}\",\"ok\":true}}}}");
    Ok(())
}
