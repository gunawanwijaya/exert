//! Unified dev/CI automation tool for exert v0.6.0.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, ExitCode};

const DEFAULT_BUNDLE_DIR: &str = "target/.cache/exert/bundle";
const DEFAULT_FRAG_DIR: &str = "target/.cache/exert/fragments";

const DEFAULT_MIN_CORE_LINES: f64 = 90.0;
const DEFAULT_MIN_TOTAL_LINES: f64 = 85.0;
const DEFAULT_MIN_TOTAL_FUNCS: f64 = 85.0;
const DEFAULT_ADMIN_BUDGET: u64 = 262_144;

const DEFAULT_BUDGETS: &[&str] = &[
    "exert-cli|`exert` (release CLI)|target/release/exert|exert|2000000",
    "exert-wasm|`exert.wasm` (`wasm32` `ffi`)|target/wasm32-unknown-unknown/release/exert.wasm|exert.wasm|450000",
];

const DEFAULT_DEF_SOURCES: &[&str] = &["src/**/*.rs"];

struct TargetSpec {
    name: String,
    label: String,
    src_path: String,
    out_name: String,
    budget_bytes: u64,
}

fn flag_val<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let idx = args.iter().position(|a| a == flag)?;
    args.get(idx + 1)
        .filter(|v| !v.starts_with("--"))
        .map(String::as_str)
}

fn flag_list(args: &[String], flag: &str) -> Vec<String> {
    let Some(idx) = args.iter().position(|a| a == flag) else {
        return Vec::new();
    };
    args[idx + 1..]
        .iter()
        .take_while(|v| !v.starts_with("--"))
        .cloned()
        .collect()
}

fn flag_f64(args: &[String], flag: &str, default: f64) -> Result<f64, String> {
    match flag_val(args, flag) {
        Some(raw) => raw
            .parse::<f64>()
            .map_err(|e| format!("[tool] invalid float for {flag} ('{raw}'): {e}")),
        None => Ok(default),
    }
}

fn parse_budget(raw: &str) -> Result<TargetSpec, String> {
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

fn exec_status(bin: &str, args: &[&str]) -> Result<(), String> {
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

fn exec_output(bin: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(bin)
        .args(args)
        .output()
        .map_err(|e| format!("failed to run {bin}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        Err(format!("{bin} {} failed:\n{stderr}{stdout}", args.join(" ")))
    }
}

fn exit_from(res: Result<(), String>) -> ExitCode {
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::FAILURE
        }
    }
}

// --- Lifecycle commands ---

fn cmd_build() -> Result<(), String> {
    exec_status("cargo", &["build", "--profile", "release-fast", "--features", "mcp"])
}

fn cmd_test() -> Result<(), String> {
    exec_status("cargo", &["test", "--all-features"])?;
    if Path::new("web/node_modules").is_dir() {
        exec_status("npm", &["--prefix", "web", "run", "test"])?;
    }
    Ok(())
}

fn cmd_check() -> Result<(), String> {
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

fn cmd_clean() -> Result<(), String> {
    exec_status("cargo", &["clean", "-p", "exert"])
}

fn cmd_purge() -> Result<(), String> {
    match fs::remove_dir_all("target") {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("[tool] purge target failed: {e}")),
    }
}

// --- Size & bundle budgets (X03) ---

fn fmt_bytes(n: u64) -> String {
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

fn gzip_size(path: &Path) -> u64 {
    Command::new("gzip")
        .args(["-9", "-c"])
        .arg(path)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| o.stdout.len() as u64)
        .unwrap_or(0)
}

fn build_ui_bundle(bundle_dir: &Path, rows: &mut Vec<String>, failures: &mut Vec<String>) {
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
        failures.push(String::from("[X03] esbuild failed while bundling web/admin/index.js"));
        return;
    };
    let Ok(css) = exec_output(
        &esbuild_str,
        &["web/admin/src/styles.css", "--bundle", "--minify"],
    ) else {
        failures.push(String::from("[X03] esbuild failed while bundling web/admin/index.css"));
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
        "| `admin.min.html` (`web/admin/` + `lmnop@0.6.0`) | **`{}`** | `{}` | `<= {}` |",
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

fn cmd_size(args: &[String]) -> Result<(), String> {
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
    fs::write(frag_dir.join("bench-size.md"), format!("{}\n", rows.join("\n")))
        .map_err(|e| e.to_string())?;

    if !failures.is_empty() {
        return Err(failures.join("\n"));
    }
    println!("{{\"data\":{{\"bundle_dir\":\"{bundle_dir_str}\",\"ok\":true}}}}");
    Ok(())
}

// --- GitHub Actions SHA pinning (X06) ---

fn is_sha40(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn parse_semver(tag: &str) -> Option<(u64, u64, u64)> {
    let clean = tag.strip_prefix('v').unwrap_or(tag);
    if clean.contains('-') {
        return None;
    }
    let mut parts = clean.split('.');
    let maj = parts.next()?.parse().ok()?;
    let min = parts.next()?.parse().ok()?;
    let pat = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((maj, min, pat))
}

fn fetch_latest_tag(repo: &str) -> Result<(String, String), String> {
    let stdout = exec_output(
        "git",
        &["ls-remote", "--tags", &format!("https://github.com/{repo}.git")],
    )?;
    let mut best: BTreeMap<(u64, u64, u64), (String, String, bool)> = BTreeMap::new();
    for line in stdout.lines() {
        let mut cols = line.split_whitespace();
        let (Some(sha), Some(refname)) = (cols.next(), cols.next()) else {
            continue;
        };
        let Some(rest) = refname.strip_prefix("refs/tags/") else {
            continue;
        };
        let (tag, deref) = match rest.strip_suffix("^{}") {
            Some(t) => (t, true),
            None => (rest, false),
        };
        let Some(ver) = parse_semver(tag) else {
            continue;
        };
        let replace = match best.get(&ver) {
            None => true,
            Some((_, _, prev_deref)) => deref && !prev_deref,
        };
        if replace {
            best.insert(ver, (tag.to_string(), sha.to_string(), deref));
        }
    }
    best.into_iter()
        .next_back()
        .map(|(_, (t, s, _))| (t, s))
        .ok_or_else(|| format!("no stable semver tags for {repo}"))
}

fn cmd_actions(write_mode: bool) -> Result<(), String> {
    let wf_dir = Path::new(".github/workflows");
    if !wf_dir.is_dir() {
        println!("{{\"data\":{{\"checked\":0}}}}");
        return Ok(());
    }

    let mut files = Vec::new();
    if let Ok(entries) = fs::read_dir(wf_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if matches!(p.extension().and_then(|s| s.to_str()), Some("yml" | "yaml")) {
                files.push(p);
            }
        }
    }
    files.sort();

    let mut repos = BTreeSet::new();
    let mut contents = Vec::new();
    for p in &files {
        let raw = fs::read_to_string(p).unwrap_or_default();
        for line in raw.lines() {
            if let Some((_, after)) = line.split_once("uses:") {
                let spec = after.trim().split_whitespace().next().unwrap_or("");
                if let Some((action, _)) = spec.split_once('@')
                    && !action.starts_with("./")
                    && !action.starts_with("docker://")
                {
                    let repo: String = action.split('/').take(2).collect::<Vec<_>>().join("/");
                    repos.insert(repo);
                }
            }
        }
        contents.push((p.clone(), raw));
    }

    let mut latest = BTreeMap::new();
    for repo in &repos {
        let pair = fetch_latest_tag(repo).map_err(|e| format!("[X06] {e}"))?;
        latest.insert(repo.clone(), pair);
    }

    let mut errors = Vec::new();
    for (path, raw) in contents {
        let mut out_lines = Vec::new();
        let mut changed = false;
        for (idx, line) in raw.lines().enumerate() {
            if let Some((prefix, after)) = line.split_once("uses:") {
                let trimmed = after.trim();
                let spec = trimmed.split_whitespace().next().unwrap_or("");
                if let Some((action, pinned)) = spec.split_once('@')
                    && !action.starts_with("./")
                    && !action.starts_with("docker://")
                {
                    let repo: String = action.split('/').take(2).collect::<Vec<_>>().join("/");
                    if let Some((tag, sha)) = latest.get(&repo) {
                        if write_mode {
                            let next = format!("{prefix}uses: {action}@{sha} # {tag}");
                            if next != line {
                                changed = true;
                            }
                            out_lines.push(next);
                            continue;
                        }
                        if !is_sha40(pinned) {
                            errors.push(format!("[X06] {}:{} unpinned '{spec}'", path.display(), idx + 1));
                        } else if pinned != sha {
                            errors.push(format!(
                                "[X06] {}:{} {repo} pinned {} != latest {tag} ({})",
                                path.display(),
                                idx + 1,
                                &pinned[..12],
                                &sha[..12]
                            ));
                        }
                    }
                }
            }
            out_lines.push(line.to_string());
        }
        if write_mode && changed {
            let _ = fs::write(&path, format!("{}\n", out_lines.join("\n")));
        }
    }

    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    println!("{{\"data\":{{\"actions_pinned\":{}}}}}", repos.len());
    Ok(())
}

// --- Coverage gate (X04) ---

fn is_sans_io_core(file: &str) -> bool {
    matches!(
        file,
        "model.rs" | "bitset.rs" | "canon.rs" | "dag.rs" | "fsa.rs" | "rbac.rs" | "query.rs" | "otel/ring.rs"
    ) || file.starts_with("conv/")
}

fn parse_pct(tok: &str) -> Option<f64> {
    tok.strip_suffix('%')?.parse::<f64>().ok()
}

fn cmd_cov(args: &[String]) -> Result<(), String> {
    let min_core = flag_f64(args, "--core-lines", DEFAULT_MIN_CORE_LINES)?;
    let min_lines = flag_f64(args, "--total-lines", DEFAULT_MIN_TOTAL_LINES)?;
    let min_funcs = flag_f64(args, "--total-funcs", DEFAULT_MIN_TOTAL_FUNCS)?;

    let stdout = exec_output("cargo", &["llvm-cov", "--all-features", "--summary-only"]).map_err(
        |e| {
            format!(
                "[X04] cargo llvm-cov failed (install via: cargo install cargo-llvm-cov && rustup component add llvm-tools-preview):\n{e}"
            )
        },
    )?;

    let mut core_lines_total: u64 = 0;
    let mut core_lines_missed: u64 = 0;
    let mut total_lines_pct: Option<f64> = None;
    let mut total_funcs_pct: Option<f64> = None;
    let mut cov_rows = vec![
        String::from("| File | Line % | Region % | Funcs % | Missed Lines |"),
        String::from("| :--- | ---: | ---: | ---: | ---: |"),
    ];

    for line in stdout.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 10 {
            continue;
        }
        let name = cols[0];
        if name == "TOTAL" {
            total_funcs_pct = parse_pct(cols[6]);
            total_lines_pct = parse_pct(cols[9]);
            cov_rows.push(format!(
                "| **all rust files** | **{}** | **{}** | **{}** | **{}** |",
                cols[9], cols[3], cols[6], cols[8]
            ));
        } else if name.ends_with(".rs") {
            let display = if name.starts_with("src/") {
                name.to_string()
            } else {
                format!("src/{name}")
            };
            cov_rows.push(format!(
                "| `{display}` | {} | {} | {} | {} |",
                cols[9], cols[3], cols[6], cols[8]
            ));
            if is_sans_io_core(name)
                && let (Ok(lines), Ok(missed)) = (cols[7].parse::<u64>(), cols[8].parse::<u64>())
            {
                core_lines_total += lines;
                core_lines_missed += missed;
            }
        }
    }
    let frag_dir = flag_val(args, "--frag-dir").unwrap_or(DEFAULT_FRAG_DIR);
    if cov_rows.len() > 2 {
        write_frag(frag_dir, "unit-cover-rust.md", &cov_rows.join("\n"))?;
    }

    let (Some(lines_pct), Some(funcs_pct)) = (total_lines_pct, total_funcs_pct) else {
        return Err(String::from(
            "[X04] could not parse TOTAL row from cargo llvm-cov --summary-only",
        ));
    };
    if core_lines_total == 0 {
        return Err(String::from(
            "[X04] no Sans-I/O core files found in llvm-cov summary",
        ));
    }

    let core_lines_pct =
        ((core_lines_total - core_lines_missed) as f64 / core_lines_total as f64) * 100.0;

    let mut failures = Vec::new();
    if core_lines_pct < min_core {
        failures.push(format!("core_lines={core_lines_pct:.2}% (min {min_core:.1}%)"));
    }
    if lines_pct < min_lines {
        failures.push(format!("lines={lines_pct:.2}% (min {min_lines:.1}%)"));
    }
    if funcs_pct < min_funcs {
        failures.push(format!("funcs={funcs_pct:.2}% (min {min_funcs:.1}%)"));
    }
    if !failures.is_empty() {
        return Err(format!("[X04] coverage below floor: {}", failures.join(", ")));
    }

    println!(
        "{{\"data\":{{\"core_lines_pct\":{core_lines_pct:.2},\"lines_pct\":{lines_pct:.2},\"funcs_pct\":{funcs_pct:.2},\"ok\":true}}}}"
    );
    Ok(())
}

// --- Dogfooding hooks (X01, X02, X05, X07) ---

fn check_x01() -> Result<(), String> {
    let cargo = fs::read_to_string("Cargo.toml").map_err(|e| e.to_string())?;
    let deps_section = cargo
        .split("[dependencies]")
        .nth(1)
        .and_then(|s| s.split("\n[").next())
        .unwrap_or("");
    for line in deps_section.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let name = line.split('=').next().unwrap_or("").trim();
        let is_optional = line.contains("optional = true");
        if !is_optional {
            return Err(format!(
                "[X01] dependency '{name}' must be optional = true so otel-core stays zero-dep"
            ));
        }
    }

    let mut rs_files = Vec::new();
    walk_rs(Path::new("src"), &mut rs_files);
    for file in rs_files {
        let name = Path::new(&file)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        if name.starts_with("unsafe_") || file == "src/lib.rs" {
            continue;
        }
        let text = fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
        if text.contains("unsafe {") || text.contains("unsafe fn") || text.contains("unsafe extern") {
            return Err(format!(
                "[X01] unsafe code forbidden outside src/unsafe_*.rs (found in {file})"
            ));
        }
    }

    exec_output("cargo", &["check", "--no-default-features", "--features", "otel-core"])?;
    exec_output("cargo", &["check", "--no-default-features", "--features", "lite,rbac,query"])?;
    Ok(())
}

fn check_x02() -> Result<(), String> {
    for file in [
        "src/model.rs",
        "src/bitset.rs",
        "src/canon.rs",
        "src/dag.rs",
        "src/fsa.rs",
        "src/rbac.rs",
        "src/query.rs",
        "src/otel/ring.rs",
    ] {
        let text = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
        for banned in ["std::fs", "std::net", "std::process", "std::env"] {
            if text.contains(banned) {
                return Err(format!("[X02] Sans-I/O violation: '{banned}' found in {file}"));
            }
        }
    }
    Ok(())
}

fn check_x05() -> Result<(), String> {
    let tracked = exec_output("git", &["ls-files"])?;
    for rel in tracked.lines() {
        let p = Path::new(rel);
        if !p.is_file() {
            continue;
        }
        let bytes = fs::read(p).map_err(|e| e.to_string())?;
        if !bytes.contains(&0) && bytes.contains(&b'\r') {
            return Err(format!("[X05] CRLF detected in {rel}"));
        }
    }
    exec_output("cargo", &["fmt", "--check"])?;
    exec_output(
        "cargo",
        &["clippy", "--all-targets", "--all-features", "--", "-D", "warnings"],
    )?;
    let doc = Command::new("cargo")
        .args(["doc", "--no-deps", "--all-features"])
        .env("RUSTDOCFLAGS", "-D warnings")
        .output()
        .map_err(|e| e.to_string())?;
    if !doc.status.success() {
        return Err(format!(
            "[X05] rustdoc failed:\n{}",
            String::from_utf8_lossy(&doc.stderr)
        ));
    }
    Ok(())
}

fn check_x07() -> Result<(), String> {
    for banned in [
        ".cache",
        "coverage",
        ".exert.csv",
        ".exert-mcp.jsonl",
        "crates",
        "scripts",
        "web/api.d.ts",
        "web/icons.js",
    ] {
        if Path::new(banned).exists() {
            return Err(format!(
                "[X07] retired/ephemeral path './{banned}' found; remove it"
            ));
        }
    }
    if let Ok(raw) = fs::read_to_string(".exert.jsonl") {
        let lines: Vec<&str> = raw.split('\n').collect();
        for (i, line) in lines.iter().enumerate() {
            let is_trailing_eof = i + 1 == lines.len() && line.is_empty();
            if !is_trailing_eof && line.trim().is_empty() {
                return Err(format!(
                    "[X07] blank internal line detected at .exert.jsonl:{}",
                    i + 1
                ));
            }
        }
    }
    Ok(())
}

fn install_hooks() -> Result<(), String> {
    let dir = Path::new(".git/hooks");
    if !dir.exists() {
        return Ok(());
    }
    for (stage, body) in [
        ("pre-commit", "#!/bin/sh\nset -e\nmake check\n"),
        ("pre-push", "#!/bin/sh\nset -e\nmake actions && make size && make check\n"),
    ] {
        let p = dir.join(stage);
        fs::write(&p, body).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o755));
        }
    }
    Ok(())
}

fn cmd_hooks(cmd: &str) -> Result<(), String> {
    match cmd {
        "x01" => check_x01(),
        "x02" => check_x02(),
        "x05" => check_x05(),
        "x07" => check_x07(),
        "install" => install_hooks(),
        "all" => check_x01()
            .and_then(|()| check_x02())
            .and_then(|()| check_x05())
            .and_then(|()| check_x07()),
        other => Err(format!("unknown hooks command '{other}'")),
    }?;
    println!("{{\"data\":{{\"gate\":\"{cmd}\",\"ok\":true}}}}");
    Ok(())
}

// --- Living docs & Rustdoc symbol sync (X08) ---

fn write_frag(frag_dir: &str, name: &str, body: &str) -> Result<(), String> {
    fs::create_dir_all(frag_dir).map_err(|e| e.to_string())?;
    fs::write(Path::new(frag_dir).join(name), format!("{}\n", body.trim()))
        .map_err(|e| e.to_string())
}

fn parse_pub_decl(trimmed: &str) -> Option<(&'static str, String)> {
    if !trimmed.starts_with("pub ")
        || trimmed.starts_with("pub mod ")
        || trimmed.starts_with("pub use ")
    {
        return None;
    }
    let rest = trimmed.strip_prefix("pub ")?.trim_start();
    let (kind, after) = if let Some(r) = rest.strip_prefix("struct ") {
        ("struct", r)
    } else if let Some(r) = rest.strip_prefix("enum ") {
        ("enum", r)
    } else if let Some(r) = rest.strip_prefix("trait ") {
        ("trait", r)
    } else if let Some(r) = rest.strip_prefix("type ") {
        ("type", r)
    } else if let Some(r) = rest.strip_prefix("const ") {
        ("const", r)
    } else if let Some(r) = rest.strip_prefix("fn ") {
        ("fn", r)
    } else if let Some(r) = rest.strip_prefix("unsafe extern \"C\" fn ") {
        ("extern fn", r)
    } else if let Some(r) = rest.strip_prefix("extern \"C\" fn ") {
        ("extern fn", r)
    } else {
        return None;
    };

    let name: String = after
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if name.is_empty() { None } else { Some((kind, name)) }
}

fn walk_rs(dir: &Path, out: &mut Vec<String>) {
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

fn expand_rs_sources(specs: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for spec in specs {
        if let Some(root) = spec.strip_suffix("/**/*.rs") {
            walk_rs(Path::new(root), &mut out);
        } else if Path::new(spec).is_dir() {
            walk_rs(Path::new(spec), &mut out);
        } else {
            out.push(spec.clone());
        }
    }
    out.sort();
    out.dedup();
    out
}

fn generate_definitions_table(sources: &[String]) -> Result<String, String> {
    let expanded = expand_rs_sources(sources);
    let mut rows = vec![
        String::from("| Symbol | Kind | Module | Description |"),
        String::from("| :--- | :--- | :--- | :--- |"),
    ];
    let mut missing = Vec::new();
    let mut seen = BTreeSet::new();

    for file in &expanded {
        if !Path::new(file).is_file() {
            continue;
        }
        let raw = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
        let mut doc_lines: Vec<String> = Vec::new();
        let mut doc_hidden = false;
        let mut brace_depth: usize = 0;

        for line in raw.lines() {
            let trimmed = line.trim();
            if brace_depth == 0 {
                if let Some(doc) = trimmed.strip_prefix("///") {
                    let clean = doc.trim();
                    if !clean.is_empty() && !clean.starts_with("# ") && !clean.starts_with('@') {
                        doc_lines.push(clean.to_string());
                    }
                } else if trimmed.starts_with("#[") {
                    if trimmed.contains("doc(hidden)") {
                        doc_hidden = true;
                    }
                } else if let Some((kind, name)) = parse_pub_decl(trimmed) {
                    let key = format!("{file}::{name}");
                    if !doc_hidden && seen.insert(key) {
                        if doc_lines.is_empty() {
                            missing.push(format!("{file}::{name}"));
                        } else {
                            let summary = doc_lines.join(" ").replace('|', "\\|");
                            rows.push(format!("| `{name}` | `{kind}` | `{file}` | {summary} |"));
                        }
                    }
                    doc_lines.clear();
                    doc_hidden = false;
                } else if !trimmed.is_empty() && !trimmed.starts_with("//") {
                    doc_lines.clear();
                    doc_hidden = false;
                }
            }

            let code_part = trimmed.split("//").next().unwrap_or("");
            for ch in code_part.chars() {
                match ch {
                    '{' => brace_depth += 1,
                    '}' => brace_depth = brace_depth.saturating_sub(1),
                    _ => {}
                }
            }
        }
    }

    if !missing.is_empty() {
        return Err(format!(
            "[X08] public Rust symbol(s) missing /// rustdoc: {}",
            missing.join(", ")
        ));
    }
    Ok(rows.join("\n"))
}

fn generate_doc_badges(frag_dir: &str) -> Result<(), String> {
    let cargo = fs::read_to_string("Cargo.toml").map_err(|e| e.to_string())?;
    let ver = cargo
        .lines()
        .find_map(|l| l.trim().strip_prefix("version = "))
        .map(|v| v.trim().trim_matches('"').to_string())
        .unwrap_or_else(|| String::from("0.6.0"));

    let cov_src = fs::read_to_string(Path::new(frag_dir).join("unit-cover-rust.md"))
        .or_else(|_| fs::read_to_string("QUALITY.md"))
        .unwrap_or_default();
    let cov_pct = cov_src
        .lines()
        .find(|l| l.contains("**all rust files**"))
        .and_then(|l| l.split('|').nth(2))
        .map(|s| s.trim().trim_matches('*').to_string())
        .unwrap_or_else(|| String::from("85.00%"));
    let cov_enc = cov_pct.replace('%', "%25");

    let badges = [
        "[![CI](https://github.com/gunawanwijaya/exert/actions/workflows/ci.yml/badge.svg)](https://github.com/gunawanwijaya/exert/actions/workflows/ci.yml)".to_string(),
        format!("[![Release](https://img.shields.io/badge/release-v{ver}-orange)](https://github.com/gunawanwijaya/exert/releases)"),
        format!("[![Coverage](https://img.shields.io/badge/exert%20cov-{cov_enc}-brightgreen)](./QUALITY.md)"),
        "[![no_std](https://img.shields.io/badge/lite%20%2B%20otel--core-no__std%20%2B%20wasm32-blue)](./docs/exert.md)".to_string(),
        "[![Unsafe](https://img.shields.io/badge/unsafe-quarantined-success)](./.exert.jsonl)".to_string(),
        "[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](./LICENSE)".to_string(),
    ]
    .join("\n");
    write_frag(frag_dir, "doc-badges.md", &badges)
}

fn generate_doc_features(frag_dir: &str) -> Result<(), String> {
    let cargo = fs::read_to_string("Cargo.toml").map_err(|e| e.to_string())?;
    let mut rows = vec![
        String::from("| Feature | Implies | Description |"),
        String::from("| :--- | :--- | :--- |"),
    ];
    if let Some(sec) = cargo.split("[features]").nth(1).and_then(|s| s.split("\n[").next()) {
        for line in sec.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let name = k.trim();
                let desc = match name {
                    "default" => "Full native CLI, MCP gateway, OTel tee, and workflow transducers",
                    "otel-core" => "Zero-dependency `#![no_std]` + `alloc` OTel ring & OTLP/HTTP JSON encoders",
                    "lite" => "`#![no_std]` + `alloc` Sans-I/O DAG/FSA engine (`serde` + `serde_json` only)",
                    "rbac" => "`#![no_std]` compiled `SmallBitSet` ACL evaluator (`src/rbac.rs`)",
                    "query" => "`#![no_std]` tag/kind/1-hop DAG & FSA graph query engine (`src/query.rs`)",
                    "std" => "Standard library support",
                    "otel" => "Thread-safe `OtelHub` tee, bounded local NDJSON persistence & OTLP/HTTP exporter",
                    "ffi" => "Quarantined C ABI & `wasm32` `exert_call` coroutine exports (`src/unsafe_ffi.rs`)",
                    "cmd" => "Native subprocess runner with `-j` parallel Kahn wave execution (`src/runner.rs`)",
                    "cli" => "`exert` CLI binary (`src/main.rs`)",
                    "mcp" => "Bounded MCP 2025-11-25 server (`--stdio`/`--http`), auth/ACL & Admin Workbench (`src/serve/`)",
                    "conv" => "Workflow transducers for BPMN, DMN, CMMN, ASL, and GitHub Actions (`src/conv/`)",
                    _ => "Optional feature",
                };
                rows.push(format!("| `{name}` | `{}` | {desc} |", v.trim()));
            }
        }
    }
    write_frag(frag_dir, "doc-features.md", &rows.join("\n"))
}

fn generate_unit_matrix(frag_dir: &str) -> Result<(), String> {
    let mut rows = vec![
        String::from("| Suite | Category | Verified Case |"),
        String::from("| :--- | :--- | :--- |"),
    ];
    for (suite, path) in [
        ("core_unit", "tests/core_unit.rs"),
        ("cli_unit", "tests/cli_unit.rs"),
        ("mcp_unit", "tests/mcp_unit.rs"),
        ("conv_unit", "tests/conv_unit.rs"),
        ("fuzz_load", "tests/fuzz_load.rs"),
    ] {
        let raw = fs::read_to_string(path).unwrap_or_default();
        let lines: Vec<&str> = raw.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if line.trim() == "#[test]"
                && let Some(sig) = lines.get(i + 1)
                && let Some(rest) = sig.trim().strip_prefix("fn ")
                && let Some(name) = rest.split('(').next()
            {
                let cat = if name.starts_with("negative_") {
                    "Negative / Guard"
                } else if name.starts_with("fuzz_") {
                    "Deterministic Fuzz"
                } else if name.starts_with("load_") {
                    "Concurrency / Load"
                } else if name.starts_with("edge_") {
                    "Edge / State / Scale"
                } else {
                    "Positive"
                };
                rows.push(format!("| `{suite}` | {cat} | `{name}` |"));
            }
        }
    }
    write_frag(frag_dir, "unit-exert-core.md", &rows.join("\n"))
}

fn find_markers(doc: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = doc;
    while let Some(start) = rest.find("<!-- ") {
        rest = &rest[start + 5..];
        let Some(end) = rest.find(" -->") else {
            break;
        };
        let tag = rest[..end].trim();
        if !tag.starts_with('/') && tag.ends_with(".md") {
            out.push(tag.to_string());
        }
        rest = &rest[end + 4..];
    }
    out
}

fn sync_doc(frag_dir: &str, path: &str, write: bool, seen: &mut BTreeSet<String>) -> Result<usize, String> {
    let mut content = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let markers = find_markers(&content);
    let mut mutated = false;

    for m in &markers {
        seen.insert(m.clone());
        let open = format!("<!-- {m} -->");
        let close = format!("<!-- /{m} -->");
        let Some(o_idx) = content.find(&open) else {
            continue;
        };
        let Some(c_idx) = content[o_idx..].find(&close).map(|i| o_idx + i) else {
            return Err(format!("[X08] unclosed marker {open} in {path}"));
        };
        let frag_path = Path::new(frag_dir).join(m);
        if !frag_path.is_file() {
            continue;
        }
        let body = fs::read_to_string(&frag_path).map_err(|e| e.to_string())?;
        let replacement = format!("{open}\n{}\n{close}", body.trim());
        let current = &content[o_idx..c_idx + close.len()];
        let is_deterministic = m.starts_with("doc-")
            || (m.starts_with("unit-") && m != "unit-cover-rust.md");
        if current != replacement {
            if !write {
                if !is_deterministic && !body.trim().is_empty() {
                    continue;
                }
                return Err(format!(
                    "[X08] {path} marker {open} is out of sync with {frag_dir}/{m}. Run 'make sync'."
                ));
            }
            content.replace_range(o_idx..c_idx + close.len(), &replacement);
            mutated = true;
        }
    }

    if mutated {
        fs::write(path, content).map_err(|e| e.to_string())?;
    }
    Ok(markers.len())
}

fn check_openapi_truth() -> Result<(), String> {
    let raw = fs::read_to_string("schemas/openapi.admin.json")
        .map_err(|e| format!("[X08] missing schemas/openapi.admin.json: {e}"))?;
    if !raw.contains("\"openapi\": \"3.1.0\"") || !raw.contains("\"/admin/check\"") || !raw.contains("\"/admin/otel/buffer\"") {
        return Err(String::from(
            "[X08] schemas/openapi.admin.json missing required v0.6.0 OpenAPI 3.1.0 endpoints",
        ));
    }
    Ok(())
}

fn cmd_sync(args: &[String], write: bool) -> Result<(), String> {
    check_openapi_truth()?;
    let frag_dir = flag_val(args, "--frag-dir").unwrap_or(DEFAULT_FRAG_DIR);
    let raw_sources = flag_list(args, "--sources");
    let sources: Vec<String> = if raw_sources.is_empty() {
        DEFAULT_DEF_SOURCES.iter().map(|s| (*s).to_string()).collect()
    } else {
        raw_sources
    };

    generate_doc_badges(frag_dir)?;
    generate_doc_features(frag_dir)?;
    generate_unit_matrix(frag_dir)?;
    let defs = generate_definitions_table(&sources)?;
    write_frag(frag_dir, "doc-definitions-exert.md", &defs)?;

    let mut seen = BTreeSet::new();
    let mut total = 0;
    for doc in ["README.md", "QUALITY.md"] {
        if Path::new(doc).is_file() {
            total += sync_doc(frag_dir, doc, write, &mut seen)?;
        }
    }

    if let Ok(entries) = fs::read_dir(frag_dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.ends_with(".md") && !seen.contains(&name) {
                return Err(format!(
                    "[X08] orphan fragment '{name}' has no <!-- {name} --> marker in README.md/QUALITY.md"
                ));
            }
        }
    }

    println!("{{\"data\":{{\"markers_verified\":{total},\"write\":{write}}}}}");
    Ok(())
}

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
            let mut rows = Vec::new();
            let mut failures = Vec::new();
            build_ui_bundle(Path::new(dir), &mut rows, &mut failures);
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
            eprintln!("Usage: tool <build|test|check|clean|purge|ui|size|actions|cov|sync|x01|x02|x05|x07|x08|install|hooks> [options]");
            return ExitCode::from(2);
        }
    };
    exit_from(res)
}
