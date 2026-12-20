//! Living documentation fragment generation, marker sync, and OpenAPI parity (`X08`).

use crate::util::{DEFAULT_DEF_SOURCES, DEFAULT_FRAG_DIR, flag_list, flag_val, walk_rs};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub(crate) fn write_frag(frag_dir: &str, name: &str, body: &str) -> Result<(), String> {
    fs::create_dir_all(frag_dir).map_err(|e| e.to_string())?;
    fs::write(Path::new(frag_dir).join(name), format!("{}\n", body.trim()))
        .map_err(|e| e.to_string())
}

pub(crate) fn parse_pub_decl(trimmed: &str) -> Option<(&'static str, String)> {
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
    if name.is_empty() {
        None
    } else {
        Some((kind, name))
    }
}

pub(crate) fn expand_rs_sources(specs: &[String]) -> Vec<String> {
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

pub(crate) fn generate_definitions_table(sources: &[String]) -> Result<String, String> {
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

pub(crate) fn generate_doc_badges(frag_dir: &str) -> Result<(), String> {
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
        format!("[![Release](https://img.shields.io/badge/release-v{}-orange)](https://github.com/gunawanwijaya/exert/releases)", ver.replace('-', "--")),
        format!("[![Coverage](https://img.shields.io/badge/exert%20cov-{cov_enc}-brightgreen)](./QUALITY.md)"),
        "[![no_std](https://img.shields.io/badge/lite%20%2B%20otel--core-no__std%20%2B%20wasm32-blue)](./docs/exert.md)".to_string(),
        "[![Unsafe](https://img.shields.io/badge/unsafe-quarantined-success)](./.exert.jsonl)".to_string(),
        "[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](./LICENSE)".to_string(),
    ]
    .join("\n");
    write_frag(frag_dir, "doc-badges.md", &badges)
}

pub(crate) fn generate_doc_features(frag_dir: &str) -> Result<(), String> {
    let cargo = fs::read_to_string("Cargo.toml").map_err(|e| e.to_string())?;
    let mut rows = vec![
        String::from("| Feature | Implies | Description |"),
        String::from("| :--- | :--- | :--- |"),
    ];
    if let Some(sec) = cargo
        .split("[features]")
        .nth(1)
        .and_then(|s| s.split("\n[").next())
    {
        for line in sec.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let name = k.trim();
                let desc = match name {
                    "default" => "Full native CLI, MCP gateway, OTel tee, and workflow transducers",
                    "otel-core" => {
                        "Zero-dependency `#![no_std]` + `alloc` OTel ring & OTLP/HTTP JSON encoders"
                    }
                    "lite" => {
                        "`#![no_std]` + `alloc` Sans-I/O DAG/FSA engine (`serde` + `serde_json` only)"
                    }
                    "rbac" => "`#![no_std]` compiled `SmallBitSet` ACL evaluator (`src/rbac.rs`)",
                    "query" => {
                        "`#![no_std]` tag/kind/1-hop DAG & FSA graph query engine (`src/query.rs`)"
                    }
                    "std" => "Standard library support",
                    "otel" => {
                        "Thread-safe `OtelHub` tee, bounded local NDJSON persistence & OTLP/HTTP exporter"
                    }
                    "ffi" => {
                        "Quarantined C ABI & `wasm32` `exert_call` coroutine exports (`src/unsafe_ffi.rs`)"
                    }
                    "cmd" => {
                        "Continuous work-conserving subprocess runner with `-j`, `--limit` & live observer (`src/runner.rs`)"
                    }
                    "cli" => "`exert` CLI binary (`src/main.rs`)",
                    "mcp" => {
                        "Bounded MCP 2025-11-25 server (`--stdio`/`--http`), auth/ACL & Admin Workbench (`src/serve/`)"
                    }
                    "conv" => {
                        "Workflow transducers for BPMN, DMN, CMMN, ASL, and GitHub Actions (`src/conv/`)"
                    }
                    _ => "Optional feature",
                };
                rows.push(format!("| `{name}` | `{}` | {desc} |", v.trim()));
            }
        }
    }
    write_frag(frag_dir, "doc-features.md", &rows.join("\n"))
}

pub(crate) fn generate_unit_matrix(frag_dir: &str) -> Result<(), String> {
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

pub(crate) fn find_markers(doc: &str) -> Vec<String> {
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

pub(crate) fn sync_doc(
    frag_dir: &str,
    path: &str,
    write: bool,
    seen: &mut BTreeSet<String>,
) -> Result<usize, String> {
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
        let is_deterministic =
            m.starts_with("doc-") || (m.starts_with("unit-") && m != "unit-cover-rust.md");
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

pub(crate) fn check_openapi_truth() -> Result<(), String> {
    let raw = fs::read_to_string("schemas/openapi.admin.json")
        .map_err(|e| format!("[X08] missing schemas/openapi.admin.json: {e}"))?;
    if !raw.contains("\"openapi\": \"3.1.0\"")
        || !raw.contains("\"/admin/check\"")
        || !raw.contains("\"/admin/otel/buffer\"")
    {
        return Err(String::from(
            "[X08] schemas/openapi.admin.json missing required v0.6.0 OpenAPI 3.1.0 endpoints",
        ));
    }
    Ok(())
}

pub(crate) fn cmd_sync(args: &[String], write: bool) -> Result<(), String> {
    check_openapi_truth()?;
    let frag_dir = flag_val(args, "--frag-dir").unwrap_or(DEFAULT_FRAG_DIR);
    let raw_sources = flag_list(args, "--sources");
    let sources: Vec<String> = if raw_sources.is_empty() {
        DEFAULT_DEF_SOURCES
            .iter()
            .map(|s| (*s).to_string())
            .collect()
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
