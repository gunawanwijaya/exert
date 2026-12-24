//! Release artifact builds, byte budgets, and `admin.min.html` bundling.

use crate::util::{
    DEFAULT_ADMIN_BUDGET, DEFAULT_BUDGETS, DEFAULT_BUNDLE_DIR, DEFAULT_FRAG_DIR, exec_output,
    exec_status, flag_list, flag_val,
};
use std::fs;
use std::path::Path;
use std::process::Command;

const FAVICON_DATA_URI: &str = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64' fill='none'%3E%3Crect x='7.8' y='7.8' width='48.4' height='10.4' rx='5.2' stroke='%232274E0' stroke-width='4'/%3E%3Ccircle cx='13' cy='13' r='7' fill='%232274E0'/%3E%3Crect x='7.8' y='26.8' width='34.4' height='10.4' rx='5.2' stroke='%23E86A17' stroke-width='4'/%3E%3Ccircle cx='13' cy='32' r='7' fill='%23E86A17'/%3E%3Crect x='7.8' y='45.8' width='48.4' height='10.4' rx='5.2' stroke='%23009E73' stroke-width='4'/%3E%3Ccircle cx='13' cy='51' r='7' fill='%23009E73'/%3E%3C/svg%3E";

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

fn exec_output_with_env(
    bin: &str,
    args: &[&str],
    env_key: &str,
    env_val: &Path,
) -> Result<String, String> {
    let out = Command::new(bin)
        .args(args)
        .env(env_key, env_val)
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

pub(crate) fn build_example_bundles(bundle_dir: &Path, failures: &mut Vec<String>) {
    let esbuild = Path::new("web/node_modules/.bin/esbuild");
    let Ok(node_modules) = fs::canonicalize("web/node_modules") else {
        return;
    };
    if !esbuild.is_file() {
        return;
    }
    let Ok(entries) = fs::read_dir("examples") else {
        return;
    };
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        if p.join("src/main.js").is_file() && p.join("src/styles.css").is_file() {
            dirs.push(p);
        } else if let Ok(sub_entries) = fs::read_dir(&p) {
            for sub in sub_entries.flatten() {
                let sp = sub.path();
                if sp.is_dir()
                    && sp.join("src/main.js").is_file()
                    && sp.join("src/styles.css").is_file()
                {
                    dirs.push(sp);
                }
            }
        }
    }
    dirs.sort();
    let esbuild_str = esbuild.to_string_lossy();

    for dir in dirs {
        let entry_js = dir.join("src/main.js");
        let entry_css = dir.join("src/styles.css");
        let Ok(rel) = dir.strip_prefix("examples") else {
            continue;
        };
        let name = rel.to_string_lossy().replace('\\', "/");
        let js_arg = entry_js.to_string_lossy().into_owned();
        let css_arg = entry_css.to_string_lossy().into_owned();
        let Ok(js) = exec_output_with_env(
            &esbuild_str,
            &[
                &js_arg,
                "--bundle",
                "--minify",
                "--format=esm",
                "--target=esnext",
            ],
            "NODE_PATH",
            &node_modules,
        ) else {
            failures.push(format!("[X03] esbuild failed while bundling {js_arg}"));
            continue;
        };
        let Ok(css) = exec_output_with_env(
            &esbuild_str,
            &[&css_arg, "--bundle", "--minify"],
            "NODE_PATH",
            &node_modules,
        ) else {
            failures.push(format!("[X03] esbuild failed while bundling {css_arg}"));
            continue;
        };
        let out_dir = bundle_dir.join("examples").join(rel);
        if let Err(e) = fs::create_dir_all(&out_dir) {
            failures.push(format!("[X03] mkdir {}: {e}", out_dir.display()));
            continue;
        }
        let title = match name.as_str() {
            "crm" => String::from("Exert · CRM Deal-Desk"),
            "std52/blackjack" | "blackjack" => String::from("Exert · Blackjack"),
            "std52/rummy" | "rummy" => String::from("Exert · Rummy"),
            _ => format!("Exert · {name}"),
        };
        let html = format!(
            "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><link rel=\"icon\" type=\"image/svg+xml\" href=\"{FAVICON_DATA_URI}\"><title>{title}</title><style>{css}</style></head><body><div id=\"app\"></div><script type=\"module\">{js}</script></body></html>\n"
        );
        if let Err(e) = fs::write(out_dir.join("index.html"), html) {
            failures.push(format!("[X03] write examples/{name}/index.html: {e}"));
            continue;
        }
        let entry_worker = dir.join("src/worker.js");
        if entry_worker.is_file() {
            let worker_arg = entry_worker.to_string_lossy().into_owned();
            let Ok(worker_js) = exec_output_with_env(
                &esbuild_str,
                &[
                    &worker_arg,
                    "--bundle",
                    "--minify",
                    "--format=esm",
                    "--target=esnext",
                ],
                "NODE_PATH",
                &node_modules,
            ) else {
                failures.push(format!("[X03] esbuild failed while bundling {worker_arg}"));
                continue;
            };
            if let Err(e) = fs::write(out_dir.join("dealer.worker.js"), worker_js) {
                failures.push(format!("[X03] write examples/{name}/dealer.worker.js: {e}"));
                continue;
            }
        }
        let rules_src = dir.join("rules");
        if rules_src.is_dir() {
            let rules_dst = out_dir.join("rules");
            let _ = fs::create_dir_all(&rules_dst);
            if let Ok(rule_entries) = fs::read_dir(&rules_src) {
                for entry in rule_entries.flatten() {
                    let p = entry.path();
                    if p.is_file() {
                        if let Some(fname) = p.file_name() {
                            if let Err(e) = fs::copy(&p, rules_dst.join(fname)) {
                                failures.push(format!(
                                    "[X03] copy examples/{name}/rules/{}: {e}",
                                    fname.to_string_lossy()
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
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
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><link rel=\"icon\" type=\"image/svg+xml\" href=\"{FAVICON_DATA_URI}\"><title>exert workbench</title><style>{css}</style></head><body><div id=\"app\"></div><script type=\"module\">{js}</script></body></html>\n"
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
    build_example_bundles(bundle_dir, failures);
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
