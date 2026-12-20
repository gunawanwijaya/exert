//! `cargo llvm-cov` execution and coverage-floor enforcement (`X04`).

use crate::docs::write_frag;
use crate::util::{
    DEFAULT_FRAG_DIR, DEFAULT_MIN_CORE_LINES, DEFAULT_MIN_TOTAL_FUNCS, DEFAULT_MIN_TOTAL_LINES,
    exec_output, flag_f64, flag_val,
};

pub(crate) fn is_sans_io_core(file: &str) -> bool {
    matches!(
        file,
        "model.rs"
            | "bitset.rs"
            | "canon.rs"
            | "dag.rs"
            | "fsa.rs"
            | "rbac.rs"
            | "query.rs"
            | "otel/ring.rs"
    ) || file.starts_with("conv/")
}

pub(crate) fn parse_pct(tok: &str) -> Option<f64> {
    tok.strip_suffix('%')?.parse::<f64>().ok()
}

pub(crate) fn cmd_cov(args: &[String]) -> Result<(), String> {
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
        failures.push(format!(
            "core_lines={core_lines_pct:.2}% (min {min_core:.1}%)"
        ));
    }
    if lines_pct < min_lines {
        failures.push(format!("lines={lines_pct:.2}% (min {min_lines:.1}%)"));
    }
    if funcs_pct < min_funcs {
        failures.push(format!("funcs={funcs_pct:.2}% (min {min_funcs:.1}%)"));
    }
    if !failures.is_empty() {
        return Err(format!(
            "[X04] coverage below floor: {}",
            failures.join(", ")
        ));
    }

    println!(
        "{{\"data\":{{\"core_lines_pct\":{core_lines_pct:.2},\"lines_pct\":{lines_pct:.2},\"funcs_pct\":{funcs_pct:.2},\"ok\":true}}}}"
    );
    Ok(())
}
