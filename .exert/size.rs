//! Release artifact builds, byte budgets, and `admin.min.html` bundling.

use crate::util::{
    DEFAULT_ADMIN_BUDGET, DEFAULT_BUDGETS, DEFAULT_BUNDLE_DIR, DEFAULT_FRAG_DIR, exec_output,
    exec_status, flag_list, flag_val,
};
use std::fs;
use std::path::Path;
use std::process::Command;

const FAVICON_DATA_URI: &str = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64' fill='none'%3E%3Crect x='7.8' y='7.8' width='48.4' height='10.4' rx='5.2' stroke='%232274E0' stroke-width='4'/%3E%3Ccircle cx='13' cy='13' r='7' fill='%232274E0'/%3E%3Crect x='7.8' y='26.8' width='34.4' height='10.4' rx='5.2' stroke='%23E86A17' stroke-width='4'/%3E%3Ccircle cx='13' cy='32' r='7' fill='%23E86A17'/%3E%3Crect x='7.8' y='45.8' width='48.4' height='10.4' rx='5.2' stroke='%23009E73' stroke-width='4'/%3E%3Ccircle cx='13' cy='51' r='7' fill='%23009E73'/%3E%3C/svg%3E";

struct PublicDemoSpec {
    slug: &'static str,
    rel_example: &'static str,
}

/// Authoritative allowlist of public browser showcases packaged into exert-demos.tar.gz.
/// Local-only examples (such as std52/blackjack) stay in bundle/examples/ for local verification.
const PUBLIC_DEMOS: &[PublicDemoSpec] = &[
    PublicDemoSpec {
        slug: "crm",
        rel_example: "crm",
    },
    PublicDemoSpec {
        slug: "rummy",
        rel_example: "std52/rummy",
    },
];

fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() + 8) % 64 != 0 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (acc, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *acc = acc.wrapping_add(v);
        }
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn base64_encode(bytes: &[u8]) -> String {
    const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let mut i = 0;
    while i < bytes.len() {
        let b0 = bytes[i] as u32;
        let b1 = if i + 1 < bytes.len() {
            bytes[i + 1] as u32
        } else {
            0
        };
        let b2 = if i + 2 < bytes.len() {
            bytes[i + 2] as u32
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TBL[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TBL[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if i + 1 < bytes.len() {
            TBL[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if i + 2 < bytes.len() {
            TBL[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
        i += 3;
    }
    out
}

fn escape_inline_css(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let bytes = css.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if i + 7 <= bytes.len() && bytes[i..i + 7].eq_ignore_ascii_case(b"</style") {
            out.push_str("\\3c /style");
            i += 7;
            continue;
        }
        let ch = css[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn escape_inline_js(js: &str) -> String {
    let mut out = String::with_capacity(js.len());
    let bytes = js.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if i + 8 <= bytes.len() && bytes[i..i + 8].eq_ignore_ascii_case(b"</script") {
            out.push_str("<\\/");
            out.push_str(&js[i + 2..i + 8]);
            i += 8;
            continue;
        }
        if i + 4 <= bytes.len() && &bytes[i..i + 4] == b"<!--" {
            out.push_str("\\x3c!--");
            i += 4;
            continue;
        }
        let ch = js[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn resolve_wasm_sha(bundle_dir: &Path) -> Option<String> {
    for candidate in [
        bundle_dir.join("exert.wasm"),
        Path::new("dist/exert.wasm").to_path_buf(),
        Path::new("target/wasm32-unknown-unknown/release/exert.wasm").to_path_buf(),
    ] {
        if let Ok(bytes) = fs::read(&candidate) {
            return Some(hex_encode(&sha256_bytes(&bytes)));
        }
    }
    None
}

fn example_title(name: &str) -> String {
    match name {
        "crm" => String::from("Exert · CRM Deal-Desk"),
        "std52/blackjack" | "blackjack" => String::from("Exert · Blackjack"),
        "std52/rummy" | "rummy" => String::from("Exert · Rummy"),
        _ => format!("Exert · {name}"),
    }
}

fn render_example_html(title: &str, raw_css: &str, raw_js: &str, wasm_url: &str) -> String {
    debug_assert_eq!(
        hex_encode(&sha256_bytes(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let safe_css = escape_inline_css(raw_css);
    let safe_js = escape_inline_js(raw_js);
    let script_sha256 = base64_encode(&sha256_bytes(safe_js.as_bytes()));
    let csp = format!(
        "default-src 'none'; script-src 'self' 'sha256-{script_sha256}' 'wasm-unsafe-eval'; worker-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none';"
    );
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"{csp}\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><link rel=\"icon\" type=\"image/svg+xml\" href=\"{FAVICON_DATA_URI}\"><title>{title}</title><style>{safe_css}</style></head><body><div id=\"app\" data-wasm-url=\"{wasm_url}\"></div><script type=\"module\">{safe_js}</script></body></html>\n"
    )
}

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
        let title = example_title(&name);
        let depth = rel.components().count() + 1;
        let up_prefix = "../".repeat(depth);
        let wasm_url = match resolve_wasm_sha(bundle_dir) {
            Some(sha) => format!("{up_prefix}exert.wasm?v={}", &sha[..8]),
            None => format!("{up_prefix}exert.wasm"),
        };
        let html = render_example_html(&title, &css, &js, &wasm_url);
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

    let safe_css = escape_inline_css(&css);
    let safe_js = escape_inline_js(&js);
    let html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><link rel=\"icon\" type=\"image/svg+xml\" href=\"{FAVICON_DATA_URI}\"><title>exert workbench</title><style>{safe_css}</style></head><body><div id=\"app\"></div><script type=\"module\">{safe_js}</script></body></html>\n"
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

pub(crate) fn pack_public_demos_archive(
    bundle_dir: &Path,
    archive_path: &Path,
) -> Result<(), String> {
    let esbuild = Path::new("web/node_modules/.bin/esbuild");
    let node_modules = fs::canonicalize("web/node_modules")
        .map_err(|e| format!("[X03] missing web/node_modules: {e}"))?;
    let wasm_sha = resolve_wasm_sha(bundle_dir)
        .ok_or_else(|| String::from("[X03] exert.wasm must exist before packing demos archive"))?;
    let wasm_url = format!("../exert.wasm?v={}", &wasm_sha[..8]);

    let stage_root = bundle_dir.join("public-demos");
    let _ = fs::remove_dir_all(&stage_root);
    fs::create_dir_all(&stage_root).map_err(|e| format!("[X03] mkdir public-demos: {e}"))?;

    let esbuild_str = esbuild.to_string_lossy();
    let mut demo_entries_json = Vec::new();
    let mut tar_args: Vec<String> = vec![
        String::from("-C"),
        stage_root.to_string_lossy().into_owned(),
        String::from("-czf"),
        archive_path.to_string_lossy().into_owned(),
        String::from("demos.json"),
    ];

    for spec in PUBLIC_DEMOS {
        let src_dir = Path::new("examples").join(spec.rel_example);
        let dst_dir = stage_root.join(spec.slug);
        fs::create_dir_all(&dst_dir).map_err(|e| format!("[X03] mkdir {}: {e}", spec.slug))?;

        let entry_js = src_dir.join("src/main.js").to_string_lossy().into_owned();
        let entry_css = src_dir
            .join("src/styles.css")
            .to_string_lossy()
            .into_owned();
        let js = exec_output_with_env(
            &esbuild_str,
            &[
                &entry_js,
                "--bundle",
                "--minify",
                "--format=esm",
                "--target=esnext",
            ],
            "NODE_PATH",
            &node_modules,
        )?;
        let css = exec_output_with_env(
            &esbuild_str,
            &[&entry_css, "--bundle", "--minify"],
            "NODE_PATH",
            &node_modules,
        )?;

        let title = example_title(spec.rel_example);
        let html = render_example_html(&title, &css, &js, &wasm_url);
        let mut files_json = Vec::new();

        let write_tracked =
            |rel_file: &str, bytes: &[u8], out_vec: &mut Vec<String>| -> Result<(), String> {
                let full = stage_root.join(rel_file);
                if let Some(parent) = full.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::write(&full, bytes).map_err(|e| format!("[X03] write {rel_file}: {e}"))?;
                let digest = hex_encode(&sha256_bytes(bytes));
                out_vec.push(format!(
                    "{{\"path\":\"{rel_file}\",\"bytes\":{},\"sha256\":\"{digest}\"}}",
                    bytes.len()
                ));
                Ok(())
            };

        write_tracked(
            &format!("{}/index.html", spec.slug),
            html.as_bytes(),
            &mut files_json,
        )?;

        let worker_src = src_dir.join("src/worker.js");
        let has_worker = worker_src.is_file();
        if has_worker {
            let worker_arg = worker_src.to_string_lossy().into_owned();
            let worker_js = exec_output_with_env(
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
            )?;
            write_tracked(
                &format!("{}/dealer.worker.js", spec.slug),
                worker_js.as_bytes(),
                &mut files_json,
            )?;
        }

        let rules_src = src_dir.join("rules");
        if rules_src.is_dir() {
            let mut rule_files: Vec<_> = fs::read_dir(&rules_src)
                .map_err(|e| e.to_string())?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .collect();
            rule_files.sort();
            for rf in rule_files {
                let fname = rf
                    .file_name()
                    .ok_or_else(|| String::from("invalid rule filename"))?
                    .to_string_lossy();
                let data = fs::read(&rf).map_err(|e| e.to_string())?;
                write_tracked(
                    &format!("{}/rules/{fname}", spec.slug),
                    &data,
                    &mut files_json,
                )?;
            }
        }

        demo_entries_json.push(format!(
            "{{\"slug\":\"{}\",\"title\":\"{}\",\"has_worker\":{has_worker},\"files\":[{}]}}",
            spec.slug,
            title,
            files_json.join(",")
        ));
        tar_args.push(spec.slug.to_string());
    }

    let manifest = format!(
        "{{\"schema\":1,\"wasm_sha256\":\"{wasm_sha}\",\"demos\":[{}]}}\n",
        demo_entries_json.join(",")
    );
    fs::write(stage_root.join("demos.json"), manifest.as_bytes())
        .map_err(|e| format!("[X03] write demos.json: {e}"))?;

    if let Some(parent) = archive_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tar_refs: Vec<&str> = tar_args.iter().map(String::as_str).collect();
    exec_status("tar", &tar_refs)
}
