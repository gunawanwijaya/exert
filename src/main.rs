//! Exert v0.7.0-rc.1 CLI entrypoint (`exert`, `exert conv`, `exert serve`, `exert auth`).

use exert::bitset::FilterExpr;
use exert::canon::{Canon, SourceDoc};
use exert::fsa::Session;
use exert::model::{Envelope, ExertError};
#[cfg(feature = "otel")]
use exert::otel::OtelHub;
#[cfg(feature = "otel")]
use exert::runner::run_session_traced_with_limits;
use exert::runner::{MAX_JOBS, parse_tag_limit_arg, resolve_jobs, run_session_jobs_with_limits};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP_ROOT: &str = "\
exert — Deterministic DAG rule engine, two-phase FSA orchestrator, OTLP tee & MCP gateway

Usage:
  exert [OPTIONS] [ID...]
  exert conv [OPTIONS]
  exert serve [OPTIONS]
  exert auth <session|passwd|token> [OPTIONS]

Options:
  -f, --file <path>      Rule .jsonl file, directory, or '-' for stdin (repeatable, default: .exert.jsonl)
  -d, --data <arg>       Facts as JSON string, .json/.jsonl file path, or '-' for stdin
  -F, --filter <expr>    Filter gates/tools by tag or meta (e.g. speed=fast, stack=rust,web, @kind=gate)
  -j, --jobs <N>         Max concurrent subprocesses per wave (default: 1, 0 = CPU cores, max: 32)
  --limit <k=v:N>        Cap concurrent nodes matching tag k=v (1..=32, repeatable)
  -s, --state <name>     Current FSA state (probe outgoing edges if -e omitted)
  -e, --event <name>     Event to trigger from -s (runs Phase-1 gates + Phase-2 effects)
  --dry-run              With -s and -e, evaluate Phase-1 gates only (skip Phase-2 effects)
  -n, --validate         Static schema, tag, ACL, DAG & FSA validation only (0 execution)
  -o, --out <path>       Write output JSON envelope to file instead of stdout
  -V, --version          Print version
  -h, --help             Show this help

Exit Codes:
  0  Success / valid / passable
  1  Gate failed / transition blocked / invalid canon
  2  CLI usage or I/O error";

#[cfg(feature = "conv")]
const HELP_CONV: &str = "\
exert conv — Bidirectional workflow transducer (BPMN, DMN, CMMN, ASL, GitHub Actions <-> Exert)

Usage:
  exert conv [-f <file|->] [--from <fmt>] --to <fmt> [--sort] [-o <file>]

Formats: exert | bpmn | dmn | cmmn | asl | gha";

#[cfg(feature = "mcp")]
const HELP_SERVE: &str = "\
exert serve — MCP 2025-11-25 server (stdio / Streamable HTTP) & embedded Admin Workbench

Usage:
  exert serve [--stdio] [--http] [-p <port>] [-f <path>]... [--env-file <path>]";

#[cfg(feature = "mcp")]
const HELP_AUTH: &str = "\
exert auth — Provision credentials in gitignored 0600 .exert.env

Usage:
  exert auth session --env <ENV_KEY> [--env-file <path>]
  exert auth passwd <actor_id> --env <ENV_KEY> [--password-stdin] [--env-file <path>]
  exert auth token <actor_id> --env <ENV_KEY> [--env-file <path>]";

fn emit_out(out_path: Option<&str>, text: &str) -> Result<(), String> {
    if let Some(p) = out_path {
        fs::write(p, format!("{text}\n")).map_err(|e| format!("failed to write '{p}': {e}"))
    } else {
        println!("{text}");
        Ok(())
    }
}

fn emit_err(code: &str, msg: impl Into<String>, exit: u8) -> ExitCode {
    emit_exert_err(ExertError::new(code, None, msg), exit)
}

fn emit_exert_err(err: ExertError, exit: u8) -> ExitCode {
    let env = Envelope::err(vec![err]);
    println!("{}", serde_json::to_string(&env).unwrap_or_default());
    ExitCode::from(exit)
}

fn collect_jsonl_files(path: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if path.is_file() {
        out.push(path.to_path_buf());
        return Ok(());
    }
    if path.is_dir() {
        let mut entries: Vec<PathBuf> = fs::read_dir(path)
            .map_err(|e| format!("cannot read dir '{}': {e}", path.display()))?
            .filter_map(|e| e.ok().map(|d| d.path()))
            .collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                collect_jsonl_files(&p, out)?;
            } else if p.extension().is_some_and(|e| e == "jsonl") {
                out.push(p);
            }
        }
        return Ok(());
    }
    Err(format!("rule path '{}' not found", path.display()))
}

fn load_canon(file_args: &[String]) -> Result<Canon, Vec<ExertError>> {
    let specs: Vec<String> = if file_args.is_empty() {
        vec![String::from(".exert.jsonl")]
    } else {
        file_args.to_vec()
    };

    let mut owned: Vec<(String, String, String)> = Vec::new();
    for spec in specs {
        if spec == "-" {
            let mut buf = String::new();
            io::stdin()
                .read_to_string(&mut buf)
                .map_err(|e| vec![ExertError::new("E_IO", None, format!("stdin read: {e}"))])?;
            owned.push((String::from("stdin"), String::from("."), buf));
            continue;
        }
        let mut paths = Vec::new();
        collect_jsonl_files(Path::new(&spec), &mut paths)
            .map_err(|e| vec![ExertError::new("E_IO", Some(spec.clone()), e)])?;
        if paths.is_empty() {
            return Err(vec![ExertError::new(
                "E_IO",
                Some(spec),
                "no .jsonl files found in directory",
            )]);
        }
        for p in paths {
            let text = fs::read_to_string(&p).map_err(|e| {
                vec![ExertError::new(
                    "E_IO",
                    Some(p.display().to_string()),
                    format!("failed to read '{}': {e}", p.display()),
                )]
            })?;
            let root = p
                .parent()
                .map(|d| {
                    let s = d.to_string_lossy().to_string();
                    if s.is_empty() { String::from(".") } else { s }
                })
                .unwrap_or_else(|| String::from("."));
            owned.push((p.display().to_string(), root, text));
        }
    }

    let docs: Vec<SourceDoc<'_>> = owned
        .iter()
        .map(|(name, root, content)| SourceDoc {
            name: name.as_str(),
            root: root.as_str(),
            content: content.as_str(),
        })
        .collect();
    Canon::parse_sources(&docs)
}

fn parse_fact_obj(raw: &str) -> Result<BTreeMap<String, Value>, String> {
    let val: Value =
        serde_json::from_str(raw.trim()).map_err(|e| format!("invalid facts JSON: {e}"))?;
    let Some(obj) = val.as_object() else {
        return Err(String::from("facts payload must be a JSON object"));
    };
    Ok(obj.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
}

fn load_fact_batches(data_arg: Option<&str>) -> Result<Vec<BTreeMap<String, Value>>, String> {
    let Some(raw) = data_arg else {
        return Ok(vec![BTreeMap::new()]);
    };

    if raw == "-" {
        let mut buf = String::new();
        io::stdin()
            .read_to_string(&mut buf)
            .map_err(|e| format!("failed reading facts from stdin: {e}"))?;
        let trimmed = buf.trim();
        if trimmed.is_empty() {
            return Ok(vec![BTreeMap::new()]);
        }
        let mut rows = Vec::new();
        for line in trimmed.lines().filter(|l| !l.trim().is_empty()) {
            rows.push(parse_fact_obj(line)?);
        }
        return Ok(rows);
    }

    let path = Path::new(raw);
    if path.is_file() {
        let text =
            fs::read_to_string(path).map_err(|e| format!("cannot read data file '{raw}': {e}"))?;
        if path.extension().is_some_and(|e| e == "jsonl") {
            let mut rows = Vec::new();
            for line in text.lines().filter(|l| !l.trim().is_empty()) {
                rows.push(parse_fact_obj(line)?);
            }
            if rows.is_empty() {
                rows.push(BTreeMap::new());
            }
            return Ok(rows);
        }
        return Ok(vec![parse_fact_obj(&text)?]);
    }
    Ok(vec![parse_fact_obj(raw)?])
}

#[cfg(feature = "conv")]
fn run_conv_cli(args: &[String]) -> ExitCode {
    use exert::conv::{Format, transduce};

    let mut file: Option<String> = None;
    let mut from: Option<Format> = None;
    let mut to: Option<Format> = None;
    let mut out_path: Option<String> = None;
    let mut sort = false;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("{HELP_CONV}");
                return ExitCode::SUCCESS;
            }
            "-f" | "--file" => {
                i += 1;
                file = args.get(i).cloned();
            }
            "--from" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return emit_err("E_CLI", "--from requires a format", 2);
                };
                match Format::parse(v) {
                    Some(fmt) => from = Some(fmt),
                    None => return emit_err("E_CLI", format!("unknown --from format '{v}'"), 2),
                }
            }
            "--to" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return emit_err("E_CLI", "--to requires a format", 2);
                };
                match Format::parse(v) {
                    Some(fmt) => to = Some(fmt),
                    None => return emit_err("E_CLI", format!("unknown --to format '{v}'"), 2),
                }
            }
            "--sort" => sort = true,
            "-o" | "--out" => {
                i += 1;
                out_path = args.get(i).cloned();
            }
            other => return emit_err("E_CLI", format!("unknown conv flag '{other}'"), 2),
        }
        i += 1;
    }

    let Some(to_fmt) = to else {
        return emit_err("E_CLI", "exert conv requires --to <format>", 2);
    };

    let input = match file.as_deref() {
        None | Some("-") => {
            let mut s = String::new();
            if let Err(e) = io::stdin().read_to_string(&mut s) {
                return emit_err("E_IO", format!("stdin read: {e}"), 2);
            }
            s
        }
        Some(p) => match fs::read_to_string(p) {
            Ok(s) => s,
            Err(e) => return emit_err("E_IO", format!("cannot read '{p}': {e}"), 2),
        },
    };

    match transduce(&input, from, to_fmt) {
        Ok(mut output) => {
            if sort && matches!(to_fmt, Format::Exert) {
                let mut lines: Vec<&str> =
                    output.lines().filter(|l| !l.trim().is_empty()).collect();
                let mut meta_lines = Vec::new();
                let mut body_lines = Vec::new();
                for l in lines.drain(..) {
                    if l.contains("\"kind\":\"meta\"") {
                        meta_lines.push(l);
                    } else {
                        body_lines.push(l);
                    }
                }
                body_lines.sort_unstable();
                meta_lines.extend(body_lines);
                output = meta_lines.join("\n");
            }
            if let Err(e) = emit_out(out_path.as_deref(), output.trim_end()) {
                return emit_err("E_IO", e, 2);
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            let env = Envelope::err(vec![e]);
            println!("{}", serde_json::to_string(&env).unwrap_or_default());
            ExitCode::from(1)
        }
    }
}

#[cfg(feature = "mcp")]
fn run_serve_cli(args: &[String]) -> ExitCode {
    use exert::serve::{ServeConfig, run_serve};

    let mut cfg = ServeConfig {
        files: Vec::new(),
        stdio: false,
        http: false,
        port: None,
        env_file: None,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("{HELP_SERVE}");
                return ExitCode::SUCCESS;
            }
            "--stdio" => cfg.stdio = true,
            "--http" => cfg.http = true,
            "-p" | "--port" => {
                i += 1;
                let Some(p) = args.get(i).and_then(|s| s.parse::<u16>().ok()) else {
                    return emit_err("E_CLI", "-p/--port requires a valid u16 port", 2);
                };
                cfg.port = Some(p);
                cfg.http = true;
            }
            "-f" | "--file" => {
                i += 1;
                let Some(f) = args.get(i) else {
                    return emit_err("E_CLI", "-f requires a path", 2);
                };
                cfg.files.push(f.clone());
            }
            "--env-file" => {
                i += 1;
                let Some(ef) = args.get(i) else {
                    return emit_err("E_CLI", "--env-file requires a path", 2);
                };
                cfg.env_file = Some(ef.clone());
            }
            other => return emit_err("E_CLI", format!("unknown serve flag '{other}'"), 2),
        }
        i += 1;
    }

    if !cfg.stdio && !cfg.http {
        cfg.stdio = true;
    }
    if cfg.files.is_empty() {
        cfg.files.push(String::from(".exert.jsonl"));
    }

    match run_serve(cfg) {
        Ok(()) => ExitCode::SUCCESS,
        Err(errs) => {
            let env = Envelope::err(errs);
            println!("{}", serde_json::to_string(&env).unwrap_or_default());
            ExitCode::from(1)
        }
    }
}

#[cfg(feature = "mcp")]
fn run_auth_cmd(args: &[String]) -> ExitCode {
    if args.first().is_some_and(|a| a == "-h" || a == "--help") {
        println!("{HELP_AUTH}");
        return ExitCode::SUCCESS;
    }
    let (line, ok) = exert::serve::format_auth_envelope(exert::serve::run_auth_cli(args));
    println!("{line}");
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if let Some(first) = args.first() {
        match first.as_str() {
            "-h" | "--help" => {
                println!("{HELP_ROOT}");
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("exert {VERSION}");
                return ExitCode::SUCCESS;
            }
            #[cfg(feature = "conv")]
            "conv" => return run_conv_cli(&args[1..]),
            #[cfg(feature = "mcp")]
            "serve" => return run_serve_cli(&args[1..]),
            #[cfg(feature = "mcp")]
            "auth" => return run_auth_cmd(&args[1..]),
            _ => {}
        }
    }

    let mut files: Vec<String> = Vec::new();
    let mut data_arg: Option<String> = None;
    let mut raw_filters: Vec<String> = Vec::new();
    let mut raw_limits: Vec<String> = Vec::new();
    let mut jobs: usize = 1;
    let mut state: Option<String> = None;
    let mut event: Option<String> = None;
    let mut dry_run = false;
    let mut validate_only = false;
    let mut out_path: Option<String> = None;
    let mut targets: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("{HELP_ROOT}");
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("exert {VERSION}");
                return ExitCode::SUCCESS;
            }
            "-f" | "--file" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return emit_err("E_CLI", "-f requires a path", 2);
                };
                files.push(v.clone());
            }
            "-d" | "--data" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return emit_err("E_CLI", "-d requires JSON, file path, or '-'", 2);
                };
                data_arg = Some(v.clone());
            }
            "-F" | "--filter" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return emit_err("E_CLI", "-F/--filter requires a key=value expression", 2);
                };
                raw_filters.push(v.clone());
            }
            "-j" | "--jobs" => {
                i += 1;
                let Some(v) = args.get(i).and_then(|s| s.parse::<usize>().ok()) else {
                    return emit_exert_err(
                        ExertError::new(
                            "E_JOBS",
                            None,
                            "-j/--jobs requires a non-negative integer",
                        )
                        .with_hint(format!(
                            "pass 0 for CPU-core auto-sizing or an integer in 1..={MAX_JOBS}"
                        )),
                        2,
                    );
                };
                jobs = v;
            }
            "--limit" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return emit_exert_err(
                        ExertError::new(
                            "E_TAG_LIMIT",
                            None,
                            "--limit requires '<key>=<value>:<N>'",
                        )
                        .with_hint("example: --limit speed=slow:1"),
                        2,
                    );
                };
                raw_limits.push(v.clone());
            }
            "-s" | "--state" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return emit_err("E_CLI", "-s requires a state name", 2);
                };
                state = Some(v.clone());
            }
            "-e" | "--event" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return emit_err("E_CLI", "-e requires an event name", 2);
                };
                event = Some(v.clone());
            }
            "--dry-run" => dry_run = true,
            "-n" | "--validate" => validate_only = true,
            "-o" | "--out" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    return emit_err("E_CLI", "-o requires a file path", 2);
                };
                out_path = Some(v.clone());
            }
            flag if flag.starts_with('-') => {
                return emit_err("E_CLI", format!("unknown flag '{flag}'"), 2);
            }
            id => targets.push(id.to_string()),
        }
        i += 1;
    }

    if dry_run && (state.is_none() || event.is_none()) {
        return emit_err(
            "E_CLI",
            "--dry-run requires both -s <state> and -e <event>",
            2,
        );
    }
    if event.is_some() && state.is_none() {
        return emit_err("E_CLI", "-e <event> requires -s <state>", 2);
    }

    let mut filters = Vec::new();
    for raw_f in &raw_filters {
        match FilterExpr::parse(raw_f) {
            Ok(f) => filters.push(f),
            Err(e) => {
                let env = Envelope::err(vec![e]);
                println!("{}", serde_json::to_string(&env).unwrap_or_default());
                return ExitCode::from(2);
            }
        }
    }

    let canon = match load_canon(&files) {
        Ok(c) => c,
        Err(errs) => {
            let env = Envelope::err(errs);
            println!("{}", serde_json::to_string(&env).unwrap_or_default());
            return ExitCode::from(1);
        }
    };

    if validate_only {
        let env = match canon.validate() {
            Ok(rep) => Envelope::ok(serde_json::to_value(rep).unwrap_or(Value::Null)),
            Err(errs) => Envelope::err(errs),
        };
        let ok = env.is_ok();
        let txt = serde_json::to_string(&env).unwrap_or_default();
        if let Err(e) = emit_out(out_path.as_deref(), &txt) {
            return emit_err("E_IO", e, 2);
        }
        return if ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }

    let batches = match load_fact_batches(data_arg.as_deref()) {
        Ok(b) => b,
        Err(e) => return emit_err("E_DATA", e, 2),
    };

    let worker_count = match resolve_jobs(jobs) {
        Ok(w) => w,
        Err(e) => return emit_exert_err(e, 2),
    };
    let mut cli_limits: BTreeMap<String, usize> = BTreeMap::new();
    for raw in &raw_limits {
        match parse_tag_limit_arg(raw) {
            Ok((k, cap)) => {
                if let Some(prev) = cli_limits.get(&k) {
                    return emit_exert_err(
                        ExertError::new(
                            "E_TAG_LIMIT",
                            Some(k.clone()),
                            format!("duplicate --limit for '{k}' (already set to {prev})"),
                        )
                        .with_hint(format!("pass '--limit {k}:<N>' only once")),
                        2,
                    );
                }
                cli_limits.insert(k, cap);
            }
            Err(e) => return emit_exert_err(e, 2),
        }
    }
    if !cli_limits.is_empty()
        && let Err(errs) = canon.resolve_tag_limits(&cli_limits)
    {
        let env = Envelope::err(errs);
        println!("{}", serde_json::to_string(&env).unwrap_or_default());
        return ExitCode::from(2);
    }

    #[cfg(feature = "otel")]
    let otel_hub = if std::env::var("EXERT_OTEL_FILE")
        .ok()
        .is_some_and(|s| !s.trim().is_empty())
        || std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT")
            .ok()
            .is_some_and(|s| !s.trim().is_empty())
    {
        Some(OtelHub::from_env())
    } else {
        None
    };

    let mut all_ok = true;
    let mut lines = Vec::with_capacity(batches.len());

    for facts in batches {
        let sess = match (&state, &event) {
            (Some(st), Some(ev)) => {
                Session::step(canon.clone(), st.clone(), ev.clone(), facts, dry_run)
            }
            (Some(st), None) => Session::probe(canon.clone(), st.clone(), None, facts),
            (None, None) => {
                Session::check_filtered(canon.clone(), targets.clone(), &filters, facts)
            }
            (None, Some(_)) => unreachable!(),
        };

        #[cfg(feature = "otel")]
        let env = match &otel_hub {
            Some(hub) => run_session_traced_with_limits(sess, worker_count, &cli_limits, None, hub),
            None => run_session_jobs_with_limits(sess, worker_count, &cli_limits, None),
        };
        #[cfg(not(feature = "otel"))]
        let env = run_session_jobs_with_limits(sess, worker_count, &cli_limits, None);

        if !env.is_ok() {
            all_ok = false;
        }
        lines.push(serde_json::to_string(&env).unwrap_or_default());
    }

    #[cfg(feature = "otel")]
    if let Some(hub) = otel_hub {
        hub.shutdown();
    }

    if let Err(e) = emit_out(out_path.as_deref(), &lines.join("\n")) {
        return emit_err("E_IO", e, 2);
    }

    if all_ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
