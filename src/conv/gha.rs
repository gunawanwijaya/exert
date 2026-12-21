//! GitHub Actions workflow YAML <-> `.exert.jsonl` transducer (zero-dep subset parser).

use crate::model::{ExertError, OnDisabled, Record};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use serde_json::Value;

fn sanitize_id(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches(|c| c == '_' || c == '-').to_string()
}

fn canonicalize_id(raw: &str, fallback: &str) -> String {
    let mut s = sanitize_id(raw);
    if s.is_empty() {
        s = fallback.to_string();
    }
    if !s.as_bytes()[0].is_ascii_alphabetic() {
        s = format!("n_{s}");
    }
    if s.len() > 32 {
        s.truncate(32);
    }
    s
}

fn unquote(s: &str) -> &str {
    let t = s.trim();
    t.strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .or_else(|| t.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')))
        .unwrap_or(t)
}

/// Imports a GitHub Actions workflow YAML into canonical Exert `gate` and `edge` records.
pub fn from_gha(input: &str) -> Result<Vec<Record>, ExertError> {
    let mut records = Vec::new();
    records.push(Record::Meta {
        schema: None,
        root: Some(String::from(".")),
        initial: None,
        session_env: None,
        tag_limits: Default::default(),
    });

    let mut in_jobs = false;
    let mut curr_job: Option<String> = None;
    let mut step_idx = 0usize;
    let mut step_name: Option<String> = None;

    for raw_line in input.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = raw_line.len() - raw_line.trim_start().len();

        if indent == 0 {
            in_jobs = trimmed == "jobs:";
            curr_job = None;
            continue;
        }
        if !in_jobs {
            continue;
        }

        if indent == 2
            && let Some(job_key) = trimmed.strip_suffix(':')
        {
            curr_job = Some(canonicalize_id(job_key, "job"));
            step_idx = 0;
            step_name = None;
            continue;
        }

        let Some(ref job) = curr_job else {
            continue;
        };

        if let Some(after) = trimmed.strip_prefix("needs:") {
            let clean = after.trim().trim_start_matches('[').trim_end_matches(']');
            for dep in clean.split(',').map(unquote).filter(|s| !s.is_empty()) {
                let dep_id = canonicalize_id(dep, "dep");
                records.push(Record::Edge {
                    id: canonicalize_id(&format!("needs_{dep_id}_{job}"), "needs"),
                    enabled: true,
                    r#override: false,
                    from: dep_id,
                    on: String::from("pass"),
                    to: job.clone(),
                    priority: 0,
                    gates: Vec::new(),
                    effects: Vec::new(),
                    fault_to: None,
                    tags: BTreeMap::new(),
                    desc: None,
                });
            }
            continue;
        }

        let step_body = trimmed.strip_prefix("- ").unwrap_or(trimmed);
        if let Some(name_val) = step_body.strip_prefix("name:") {
            step_name = Some(unquote(name_val).to_string());
        } else if let Some(run_val) = step_body.strip_prefix("run:") {
            let cmd_str = unquote(run_val).to_string();
            let slug = step_name
                .take()
                .map(|n| sanitize_id(&n))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("step_{step_idx}"));
            step_idx += 1;
            records.push(Record::Gate {
                id: canonicalize_id(&format!("{job}_{slug}"), "step"),
                enabled: true,
                on_disabled: OnDisabled::Reject,
                r#override: false,
                cmd: Some(alloc::vec![String::from("sh"), String::from("-c"), cmd_str]),
                op: None,
                args: None,
                stdin: None,
                env: BTreeMap::new(),
                needs: Vec::new(),
                timeout_ms: None,
                tags: BTreeMap::new(),
                desc: None,
            });
        } else if let Some(uses_val) = step_body.strip_prefix("uses:") {
            let action = unquote(uses_val).to_string();
            let slug = step_name
                .take()
                .map(|n| sanitize_id(&n))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("uses_{step_idx}"));
            step_idx += 1;
            records.push(Record::Tool {
                id: canonicalize_id(&format!("{job}_{slug}"), "uses"),
                enabled: true,
                on_disabled: OnDisabled::Reject,
                r#override: false,
                cmd: None,
                op: Some(String::from("gha.uses")),
                args: Some(alloc::vec![Value::String(action)]),
                stdin: None,
                env: BTreeMap::new(),
                needs: Vec::new(),
                timeout_ms: None,
                tags: BTreeMap::new(),
                desc: None,
            });
        }
    }

    if records.len() <= 1 {
        return Err(ExertError::new(
            "E_CONV_GHA",
            None,
            "no GitHub Actions jobs/steps found in YAML",
        ));
    }
    Ok(records)
}

/// Exports canonical Exert `gate`/`tool` records into a GitHub Actions workflow YAML.
pub fn to_gha(records: &[Record]) -> Result<String, ExertError> {
    let mut yaml = String::from(
        "name: exert\n\
         \n\
         on:\n\
           push:\n\
           pull_request:\n\
         \n\
         permissions:\n\
           contents: read\n\
         \n\
         jobs:\n\
           exert:\n\
             runs-on: ubuntu-latest\n\
             steps:\n",
    );

    for rec in records {
        match rec {
            Record::Gate {
                id,
                enabled: true,
                cmd: Some(argv),
                ..
            }
            | Record::Tool {
                id,
                enabled: true,
                cmd: Some(argv),
                ..
            } => {
                let run_line = if argv.len() == 3 && argv[0] == "sh" && argv[1] == "-c" {
                    argv[2].clone()
                } else {
                    argv.join(" ")
                };
                yaml.push_str(&format!("      - name: {id}\n        run: {run_line}\n"));
            }
            Record::Tool {
                id,
                enabled: true,
                op: Some(op),
                args: Some(args),
                ..
            } if op == "gha.uses" => {
                if let Some(Value::String(action)) = args.first() {
                    yaml.push_str(&format!("      - name: {id}\n        uses: {action}\n"));
                }
            }
            _ => {}
        }
    }

    Ok(yaml)
}
