//! Exert v0.5.0 CLI — pure JSON/NDJSON rule evaluator and FSA orchestrator.

#![forbid(unsafe_code)]

use exert::canon::{Canon, SourceDoc};
use exert::fsa::Session;
use exert::model::{Envelope, ExertError};
use exert::runner::run_session;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

struct Cli {
    files: Vec<String>,
    out: Option<PathBuf>,
    data: Option<String>,
    state: Option<String>,
    event: Option<String>,
    dry_run: bool,
    no_exec: bool,
    targets: Vec<String>,
}

fn print_help() {
    println!(
        "exert {}\n\nUsage:\n  exert [OPTIONS] [ID...]\n  exert conv [OPTIONS] --to <FMT>\n  exert serve [OPTIONS]\n  exert auth <session|passwd|token> [ACTOR] --env <ENV_KEY> [--env-file <PATH>]\n\nOptions:\n  -f, --file <PATH>       Canon file, folder of *.jsonl, or '-' for stdin [default: .exert.jsonl]\n  -o, --out <PATH>        Write JSON/NDJSON output to file instead of stdout\n  -d, --data <JSON|PATH>  Input bindings as inline JSON, .json file, or .jsonl batch\n  -s, --state <STATE>     Current FSA state (omit -e to probe all outgoing transitions)\n  -e, --event <EVENT>     FSA event to fire from --state\n      --dry-run           With --state and --event: evaluate Phase 1 gates only\n  -n, --no-exec           Validate schema, IDs, DAG cycles, and FSA topology only\n  -h, --help              Print help\n  -V, --version           Print version",
        env!("CARGO_PKG_VERSION")
    );
}

fn parse_cli(raw: &[String]) -> Result<Option<Cli>, String> {
    if let Some(first) = raw.first().map(String::as_str)
        && matches!(first, "conv" | "serve" | "auth")
    {
        return Err(format!(
            "subcommand '{first}' is not compiled in this build (enable 'conv' or 'mcp' feature)"
        ));
    }

    let mut cli = Cli {
        files: Vec::new(),
        out: None,
        data: None,
        state: None,
        event: None,
        dry_run: false,
        no_exec: false,
        targets: Vec::new(),
    };

    let mut i = 0;
    while i < raw.len() {
        match raw[i].as_str() {
            "-h" | "--help" => {
                print_help();
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("exert {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "-f" | "--file" => {
                i += 1;
                cli.files.push(
                    raw.get(i)
                        .cloned()
                        .ok_or_else(|| "expected path after -f/--file".to_string())?,
                );
            }
            "-o" | "--out" => {
                i += 1;
                cli.out = Some(PathBuf::from(
                    raw.get(i)
                        .cloned()
                        .ok_or_else(|| "expected path after -o/--out".to_string())?,
                ));
            }
            "-d" | "--data" => {
                i += 1;
                cli.data = Some(
                    raw.get(i)
                        .cloned()
                        .ok_or_else(|| "expected JSON or path after -d/--data".to_string())?,
                );
            }
            "-s" | "--state" => {
                i += 1;
                cli.state = Some(
                    raw.get(i)
                        .cloned()
                        .ok_or_else(|| "expected state after -s/--state".to_string())?,
                );
            }
            "-e" | "--event" => {
                i += 1;
                cli.event = Some(
                    raw.get(i)
                        .cloned()
                        .ok_or_else(|| "expected event after -e/--event".to_string())?,
                );
            }
            "--dry-run" => cli.dry_run = true,
            "-n" | "--no-exec" => cli.no_exec = true,
            flag if flag.starts_with('-') => {
                return Err(format!("unknown flag '{flag}'"));
            }
            id => cli.targets.push(id.to_string()),
        }
        i += 1;
    }

    if cli.dry_run && (cli.state.is_none() || cli.event.is_none()) {
        return Err("--dry-run requires both --state and --event".to_string());
    }
    if cli.event.is_some() && cli.state.is_none() {
        return Err("--event requires --state".to_string());
    }
    if cli.files.is_empty() {
        cli.files.push(String::from(".exert.jsonl"));
    }
    Ok(Some(cli))
}

fn load_canon_docs(files: &[String]) -> Result<Vec<(String, String, String)>, ExertError> {
    let mut loaded = Vec::new();
    for spec in files {
        if spec == "-" {
            let mut buf = String::new();
            io::stdin()
                .read_to_string(&mut buf)
                .map_err(|e| ExertError::new("E_IO", Some("stdin".into()), e.to_string()))?;
            loaded.push((String::from("stdin"), String::from("."), buf));
            continue;
        }
        let path = Path::new(spec);
        if path.is_dir() {
            let mut entries: Vec<PathBuf> = fs::read_dir(path)
                .map_err(|e| ExertError::new("E_IO", Some(spec.clone()), e.to_string()))?
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("jsonl"))
                .collect();
            entries.sort();
            for p in entries {
                let text = fs::read_to_string(&p).map_err(|e| {
                    ExertError::new("E_IO", Some(p.display().to_string()), e.to_string())
                })?;
                let root = p
                    .parent()
                    .filter(|d| !d.as_os_str().is_empty())
                    .unwrap_or_else(|| Path::new("."))
                    .to_string_lossy()
                    .into_owned();
                loaded.push((p.display().to_string(), root, text));
            }
        } else {
            let text = fs::read_to_string(path)
                .map_err(|e| ExertError::new("E_IO", Some(spec.clone()), e.to_string()))?;
            let root = path
                .parent()
                .filter(|d| !d.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."))
                .to_string_lossy()
                .into_owned();
            loaded.push((spec.clone(), root, text));
        }
    }
    Ok(loaded)
}

fn parse_fact_object(raw: &str) -> Result<BTreeMap<String, Value>, ExertError> {
    let val: Value = serde_json::from_str(raw.trim())
        .map_err(|e| ExertError::new("E_DATA_JSON", None, format!("invalid facts JSON: {e}")))?;
    let Some(obj) = val.as_object() else {
        return Err(ExertError::new(
            "E_DATA_JSON",
            None,
            "input facts must be a JSON object",
        ));
    };
    Ok(obj.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
}

fn load_fact_batches(cli: &Cli) -> Result<Vec<BTreeMap<String, Value>>, ExertError> {
    if let Some(spec) = &cli.data {
        let trimmed = spec.trim();
        if trimmed.starts_with('{') {
            return Ok(vec![parse_fact_object(trimmed)?]);
        }
        let path = Path::new(trimmed);
        let raw = fs::read_to_string(path)
            .map_err(|e| ExertError::new("E_IO", Some(trimmed.into()), e.to_string()))?;
        if path.extension().and_then(|s| s.to_str()) == Some("jsonl") {
            let mut batch = Vec::new();
            for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
                batch.push(parse_fact_object(line)?);
            }
            return Ok(batch);
        }
        return Ok(vec![parse_fact_object(&raw)?]);
    }

    let stdin_is_rules = cli.files.iter().any(|f| f == "-");
    if !stdin_is_rules && !io::stdin().is_terminal() {
        let mut raw = String::new();
        io::stdin()
            .read_to_string(&mut raw)
            .map_err(|e| ExertError::new("E_IO", Some("stdin".into()), e.to_string()))?;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Ok(vec![BTreeMap::new()]);
        }
        if let Ok(single) = parse_fact_object(trimmed) {
            return Ok(vec![single]);
        }
        let mut batch = Vec::new();
        for line in trimmed.lines().map(str::trim).filter(|l| !l.is_empty()) {
            batch.push(parse_fact_object(line)?);
        }
        return Ok(batch);
    }

    Ok(vec![BTreeMap::new()])
}

fn write_output(out_path: Option<&Path>, lines: &[String]) -> io::Result<()> {
    let body = format!("{}\n", lines.join("\n"));
    match out_path {
        Some(p) => fs::write(p, body),
        None => {
            let mut stdout = io::stdout().lock();
            stdout.write_all(body.as_bytes())?;
            stdout.flush()
        }
    }
}

fn emit_err(out: Option<&Path>, errors: Vec<ExertError>, code: u8) -> ExitCode {
    let line = serde_json::to_string(&Envelope::err(errors)).unwrap_or_default();
    let _ = write_output(out, &[line]);
    ExitCode::from(code)
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();

    #[cfg(feature = "mcp")]
    if raw.first().map(String::as_str) == Some("auth") {
        if raw.get(1).is_some_and(|a| a == "-h" || a == "--help") {
            println!(
                "Usage:\n  exert auth session --env <ENV_KEY> [--env-file <PATH>]\n  exert auth passwd <ACTOR_ID> --env <ENV_KEY> --password-stdin [--env-file <PATH>]\n  exert auth token <ACTOR_ID> --env <ENV_KEY> [--env-file <PATH>]"
            );
            return ExitCode::SUCCESS;
        }
        let (line, ok) = exert::serve::format_auth_envelope(exert::serve::run_auth_cli(&raw[1..]));
        let _ = write_output(None, &[line]);
        return if ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(2)
        };
    }

    #[cfg(feature = "mcp")]
    if raw.first().map(String::as_str) == Some("serve") {
        let mut files = Vec::new();
        let mut env_file = None;
        let mut http = false;
        let mut stdio = false;
        let mut port = None;
        let mut i = 1;
        while i < raw.len() {
            match raw[i].as_str() {
                "-h" | "--help" => {
                    println!(
                        "Usage: exert serve [--http | --stdio] [-p, --port <PORT>] [-f, --file <PATH>...] [--env-file <PATH>]"
                    );
                    return ExitCode::SUCCESS;
                }
                "--http" => http = true,
                "--stdio" => stdio = true,
                "--env-file" => {
                    i += 1;
                    match raw.get(i) {
                        Some(p) => env_file = Some(PathBuf::from(p)),
                        None => {
                            return emit_err(
                                None,
                                vec![ExertError::new(
                                    "E_CLI",
                                    None,
                                    "expected path after --env-file",
                                )],
                                2,
                            );
                        }
                    }
                }
                "-p" | "--port" => {
                    i += 1;
                    match raw.get(i).and_then(|s| s.parse::<u16>().ok()) {
                        Some(p) => port = Some(p),
                        None => {
                            return emit_err(
                                None,
                                vec![ExertError::new(
                                    "E_CLI",
                                    None,
                                    "expected port number after -p/--port",
                                )],
                                2,
                            );
                        }
                    }
                }
                "-f" | "--file" => {
                    i += 1;
                    match raw.get(i) {
                        Some(f) => files.push(f.clone()),
                        None => {
                            return emit_err(
                                None,
                                vec![ExertError::new(
                                    "E_CLI",
                                    None,
                                    "expected path after -f/--file",
                                )],
                                2,
                            );
                        }
                    }
                }
                flag => {
                    return emit_err(
                        None,
                        vec![ExertError::new(
                            "E_CLI",
                            None,
                            format!("unknown serve flag '{flag}'"),
                        )],
                        2,
                    );
                }
            }
            i += 1;
        }
        let cfg = exert::serve::ServeConfig {
            files,
            env_file,
            http,
            stdio,
            port,
        };
        return match exert::serve::run_serve(cfg) {
            Ok(()) => ExitCode::SUCCESS,
            Err(msg) => {
                eprintln!("{msg}");
                ExitCode::from(1)
            }
        };
    }

    #[cfg(feature = "conv")]
    if raw.first().map(String::as_str) == Some("conv") {
        let mut file: Option<String> = None;
        let mut out: Option<PathBuf> = None;
        let mut from_fmt: Option<exert::conv::Format> = None;
        let mut to_fmt: Option<exert::conv::Format> = None;
        let mut i = 1;
        while i < raw.len() {
            match raw[i].as_str() {
                "-h" | "--help" => {
                    println!(
                        "Usage: exert conv [-f, --file <PATH|->] [--from <FMT>] --to <FMT> [-o, --out <PATH>]\nFormats: exert | bpmn | dmn | cmmn | asl | gha"
                    );
                    return ExitCode::SUCCESS;
                }
                "-f" | "--file" => {
                    i += 1;
                    file = raw.get(i).cloned();
                }
                "-o" | "--out" => {
                    i += 1;
                    out = raw.get(i).map(PathBuf::from);
                }
                "--from" => {
                    i += 1;
                    match raw.get(i).and_then(|s| exert::conv::Format::parse(s)) {
                        Some(f) => from_fmt = Some(f),
                        None => {
                            return emit_err(
                                out.as_deref(),
                                vec![ExertError::new(
                                    "E_CLI",
                                    None,
                                    "invalid or missing --from format",
                                )],
                                2,
                            );
                        }
                    }
                }
                "--to" => {
                    i += 1;
                    match raw.get(i).and_then(|s| exert::conv::Format::parse(s)) {
                        Some(f) => to_fmt = Some(f),
                        None => {
                            return emit_err(
                                out.as_deref(),
                                vec![ExertError::new(
                                    "E_CLI",
                                    None,
                                    "invalid or missing --to format",
                                )],
                                2,
                            );
                        }
                    }
                }
                flag => {
                    return emit_err(
                        out.as_deref(),
                        vec![ExertError::new(
                            "E_CLI",
                            None,
                            format!("unknown conv flag '{flag}'"),
                        )],
                        2,
                    );
                }
            }
            i += 1;
        }
        let Some(target) = to_fmt else {
            return emit_err(
                out.as_deref(),
                vec![ExertError::new(
                    "E_CLI",
                    None,
                    "exert conv requires --to <FMT>",
                )],
                2,
            );
        };
        let input = match file.as_deref() {
            None | Some("-") => {
                let mut buf = String::new();
                if let Err(e) = io::stdin().read_to_string(&mut buf) {
                    return emit_err(
                        out.as_deref(),
                        vec![ExertError::new("E_IO", None, e.to_string())],
                        2,
                    );
                }
                buf
            }
            Some(path) => match fs::read_to_string(path) {
                Ok(s) => s,
                Err(e) => {
                    return emit_err(
                        out.as_deref(),
                        vec![ExertError::new(
                            "E_IO",
                            Some(path.to_string()),
                            e.to_string(),
                        )],
                        2,
                    );
                }
            },
        };
        return match exert::conv::transduce(&input, from_fmt, target) {
            Ok(rendered) => {
                let res = match out.as_deref() {
                    Some(p) => fs::write(p, rendered),
                    None => {
                        let mut stdout = io::stdout().lock();
                        stdout
                            .write_all(rendered.as_bytes())
                            .and_then(|()| stdout.flush())
                    }
                };
                match res {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(e) => {
                        eprintln!("exert conv: write failed: {e}");
                        ExitCode::from(1)
                    }
                }
            }
            Err(err) => emit_err(out.as_deref(), vec![err], 2),
        };
    }

    let cli = match parse_cli(&raw) {
        Ok(Some(c)) => c,
        Ok(None) => return ExitCode::SUCCESS,
        Err(msg) => return emit_err(None, vec![ExertError::new("E_CLI", None, msg)], 2),
    };

    let raw_docs = match load_canon_docs(&cli.files) {
        Ok(d) => d,
        Err(e) => return emit_err(cli.out.as_deref(), vec![e], 2),
    };
    let doc_refs: Vec<SourceDoc<'_>> = raw_docs
        .iter()
        .map(|(name, root, content)| SourceDoc {
            name,
            root,
            content,
        })
        .collect();
    let canon = match Canon::parse_sources(&doc_refs) {
        Ok(c) => c,
        Err(errs) => return emit_err(cli.out.as_deref(), errs, 2),
    };

    if cli.no_exec {
        return match canon.validate() {
            Ok(rep) => {
                let line = serde_json::to_string(&Envelope::ok(json!(rep))).unwrap_or_default();
                let _ = write_output(cli.out.as_deref(), &[line]);
                ExitCode::SUCCESS
            }
            Err(errs) => emit_err(cli.out.as_deref(), errs, 2),
        };
    }

    let batches = match load_fact_batches(&cli) {
        Ok(b) => b,
        Err(e) => return emit_err(cli.out.as_deref(), vec![e], 2),
    };

    let mut out_lines = Vec::with_capacity(batches.len());
    let mut any_failed = false;

    for facts in batches {
        let sess = match (&cli.state, &cli.event) {
            (Some(s), Some(e)) => {
                Session::step(canon.clone(), s.clone(), e.clone(), facts, cli.dry_run)
            }
            (Some(s), None) => Session::probe(canon.clone(), s.clone(), None, facts),
            _ => Session::check(canon.clone(), cli.targets.clone(), facts),
        };
        let env = run_session(sess);
        if !env.is_ok() {
            any_failed = true;
        }
        out_lines.push(serde_json::to_string(&env).unwrap_or_default());
    }

    if let Err(e) = write_output(cli.out.as_deref(), &out_lines) {
        eprintln!("exert: write failed: {e}");
        return ExitCode::from(1);
    }

    ExitCode::from(u8::from(any_failed))
}
