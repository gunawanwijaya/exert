//! Dogfooding policy hooks (`X01`, `X02`, `X05`, `X07`) and git hook installation.

use crate::util::{exec_output, walk_rs};
use std::fs;
use std::path::Path;
use std::process::Command;

fn strip_comments_and_strings(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    while i < n {
        let c = chars[i];
        let nxt = if i + 1 < n { chars[i + 1] } else { '\0' };
        if c == '/' && nxt == '/' {
            while i < n && chars[i] != '\n' {
                out.push(' ');
                i += 1;
            }
        } else if c == '/' && nxt == '*' {
            let mut depth = 1usize;
            out.push_str("  ");
            i += 2;
            while i < n && depth > 0 {
                if chars[i] == '/' && i + 1 < n && chars[i + 1] == '*' {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if chars[i] == '*' && i + 1 < n && chars[i + 1] == '/' {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                } else {
                    out.push(if chars[i] == '\n' { '\n' } else { ' ' });
                    i += 1;
                }
            }
        } else if (c == 'r' || (c == 'b' && nxt == 'r'))
            && (i == 0 || !(chars[i - 1].is_ascii_alphanumeric() || chars[i - 1] == '_'))
        {
            let mut j = i + if c == 'b' { 2 } else { 1 };
            let mut hashes = 0usize;
            while j < n && chars[j] == '#' {
                hashes += 1;
                j += 1;
            }
            if j < n && chars[j] == '"' {
                for _ in i..=j {
                    out.push(' ');
                }
                i = j + 1;
                while i < n {
                    if chars[i] == '"'
                        && i + hashes < n
                        && chars[i + 1..=i + hashes].iter().all(|&ch| ch == '#')
                    {
                        for _ in 0..=hashes {
                            out.push(' ');
                        }
                        i += 1 + hashes;
                        break;
                    }
                    out.push(if chars[i] == '\n' { '\n' } else { ' ' });
                    i += 1;
                }
            } else {
                out.push(c);
                i += 1;
            }
        } else if c == '"' {
            out.push(' ');
            i += 1;
            while i < n {
                if chars[i] == '\\' {
                    out.push(' ');
                    if i + 1 < n {
                        out.push(if chars[i + 1] == '\n' { '\n' } else { ' ' });
                    }
                    i += 2;
                } else if chars[i] == '"' {
                    out.push(' ');
                    i += 1;
                    break;
                } else {
                    out.push(if chars[i] == '\n' { '\n' } else { ' ' });
                    i += 1;
                }
            }
        } else if c == '\'' {
            if i + 2 < n && chars[i + 1] == '\\' {
                out.push(' ');
                i += 1;
                while i < n {
                    if chars[i] == '\\' {
                        out.push_str("  ");
                        i += 2;
                    } else if chars[i] == '\'' {
                        out.push(' ');
                        i += 1;
                        break;
                    } else {
                        out.push(' ');
                        i += 1;
                    }
                }
            } else if i + 2 < n && chars[i + 2] == '\'' {
                out.push_str("   ");
                i += 3;
            } else {
                out.push(c);
                i += 1;
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

fn has_unsafe_item(src: &str) -> bool {
    let cleaned = strip_comments_and_strings(src);
    let bytes = cleaned.as_bytes();
    let kw = b"unsafe";
    let mut i = 0;
    while i + kw.len() <= bytes.len() {
        if &bytes[i..i + kw.len()] == kw {
            let prev_ok = i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            let next_ok = i + kw.len() == bytes.len()
                || !(bytes[i + kw.len()].is_ascii_alphanumeric() || bytes[i + kw.len()] == b'_');
            if prev_ok && next_ok {
                let rest = cleaned[i + kw.len()..].trim_start();
                if rest.starts_with('{')
                    || ["fn", "extern", "impl", "trait"].iter().any(|tok| {
                        rest.strip_prefix(tok).is_some_and(|r| {
                            r.is_empty()
                                || !r.as_bytes()[0].is_ascii_alphanumeric()
                                    && r.as_bytes()[0] != b'_'
                        })
                    })
                {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

pub(crate) fn check_x01() -> Result<(), String> {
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
        if has_unsafe_item(&text) {
            return Err(format!(
                "[X01] unsafe code forbidden outside src/unsafe_*.rs (found in {file})"
            ));
        }
    }

    let mut exert_files = Vec::new();
    walk_rs(Path::new(".exert"), &mut exert_files);
    for file in exert_files {
        let text = fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
        if has_unsafe_item(&text) {
            return Err(format!(
                "[X01] unsafe code forbidden in .exert/ runner tool (found in {file})"
            ));
        }
    }

    exec_output(
        "cargo",
        &["check", "--no-default-features", "--features", "otel-core"],
    )?;
    exec_output(
        "cargo",
        &[
            "check",
            "--no-default-features",
            "--features",
            "lite,rbac,query",
        ],
    )?;
    Ok(())
}

pub(crate) fn check_x02() -> Result<(), String> {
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
                return Err(format!(
                    "[X02] Sans-I/O violation: '{banned}' found in {file}"
                ));
            }
        }
    }
    Ok(())
}

pub(crate) fn check_x05() -> Result<(), String> {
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
    let mut exert_files = Vec::new();
    walk_rs(Path::new(".exert"), &mut exert_files);
    if !exert_files.is_empty() {
        let mut fmt_args = vec!["--edition", "2024", "--check"];
        for f in &exert_files {
            fmt_args.push(f.as_str());
        }
        exec_output("rustfmt", &fmt_args)?;
    }
    fs::create_dir_all("target/.cache/exert/tmp").map_err(|e| e.to_string())?;
    let meta_out = "target/.cache/exert/tmp/exert_tool.rmeta";
    let check_res = exec_output(
        "rustc",
        &[
            "--edition",
            "2024",
            "--emit=metadata",
            "-D",
            "warnings",
            "--crate-name",
            "exert_tool",
            ".exert/main.rs",
            "-o",
            meta_out,
        ],
    );
    let _ = fs::remove_file(meta_out);
    check_res?;
    exec_output(
        "cargo",
        &[
            "clippy",
            "--all-targets",
            "--all-features",
            "--",
            "-D",
            "warnings",
        ],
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

pub(crate) fn check_x07() -> Result<(), String> {
    for banned in [
        ".cache",
        "coverage",
        ".exert.rs",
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

pub(crate) fn install_hooks() -> Result<(), String> {
    let dir = Path::new(".git/hooks");
    if !dir.exists() {
        return Ok(());
    }
    for (stage, body) in [
        ("pre-commit", "#!/bin/sh\nset -e\nmake check\n"),
        (
            "pre-push",
            "#!/bin/sh\nset -e\nmake actions && make size && make check\n",
        ),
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

pub(crate) fn cmd_hooks(cmd: &str) -> Result<(), String> {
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
