//! Built-in `exert_*` MCP tools and canon `tool` execution with `structuredContent` + progress.

use crate::canon::{Canon, SourceDoc, stage_disabled_row};
use crate::dag::extract_refs;
use crate::fsa::Session;
use crate::model::{Envelope, ExertError, Record};
use crate::runner::run_session_with_hooks;
use crate::serve::session::SessionHub;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::atomic::AtomicBool;

fn envelope_output_schema() -> Value {
    json!({
        "type": "object",
        "oneOf": [
            { "required": ["data"], "properties": { "data": {} } },
            { "required": ["errors"], "properties": { "errors": { "type": "array" } } }
        ]
    })
}

/// Builds the full MCP `tools/list` array (built-in engine tools + active canon `tool` nodes).
pub fn list_tools(canon: &Canon) -> Vec<Value> {
    let out_schema = envelope_output_schema();
    let mut tools = vec![
        json!({
            "name": "exert_check",
            "description": "Evaluate active global gates (or explicit gate/tool IDs) in DAG order.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "targets": { "type": "array", "items": { "type": "string" } },
                    "data": { "type": "object" }
                }
            },
            "outputSchema": out_schema,
            "annotations": { "readOnlyHint": true, "idempotentHint": true }
        }),
        json!({
            "name": "exert_probe",
            "description": "Evaluate Phase 1 read-only gates for all outgoing transitions from an FSA state.",
            "inputSchema": {
                "type": "object",
                "required": ["state"],
                "properties": {
                    "state": { "type": "string" },
                    "event": { "type": "string" },
                    "data": { "type": "object" }
                }
            },
            "outputSchema": out_schema,
            "annotations": { "readOnlyHint": true, "idempotentHint": true }
        }),
        json!({
            "name": "exert_step",
            "description": "Execute a two-phase FSA transition (gates -> effects, with fault_to compensation).",
            "inputSchema": {
                "type": "object",
                "required": ["state", "event"],
                "properties": {
                    "state": { "type": "string" },
                    "event": { "type": "string" },
                    "data": { "type": "object" },
                    "dry_run": { "type": "boolean", "default": false }
                }
            },
            "outputSchema": out_schema,
            "annotations": { "readOnlyHint": false, "destructiveHint": true }
        }),
        json!({
            "name": "exert_query",
            "description": "Search canon records (facts, tools, gates, edges, decisions) by keyword and DAG neighborhood.",
            "inputSchema": {
                "type": "object",
                "required": ["query"],
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
                }
            },
            "outputSchema": out_schema,
            "annotations": { "readOnlyHint": true, "idempotentHint": true }
        }),
        json!({
            "name": "exert_dry_run",
            "description": "Validate candidate JSONL rows in memory alongside the active canon without writing to disk.",
            "inputSchema": {
                "type": "object",
                "required": ["rows"],
                "properties": {
                    "rows": { "type": "array", "items": { "type": "string" } }
                }
            },
            "outputSchema": out_schema,
            "annotations": { "readOnlyHint": true, "idempotentHint": true }
        }),
        json!({
            "name": "exert_stage_rows",
            "description": "Validate and append candidate JSONL rows to the primary canon with enabled=false forced.",
            "inputSchema": {
                "type": "object",
                "required": ["rows"],
                "properties": {
                    "rows": { "type": "array", "items": { "type": "string" } }
                }
            },
            "outputSchema": out_schema,
            "annotations": { "readOnlyHint": false, "destructiveHint": false }
        }),
    ];

    for id in &canon.exec_order {
        let Some(node) = canon.execs.get(id) else {
            continue;
        };
        if !node.enabled || node.is_gate {
            continue;
        }
        let mut props = Map::new();
        for dep in extract_refs(node) {
            if canon.facts.contains_key(&dep) {
                props.insert(dep, json!({}));
            }
        }
        tools.push(json!({
            "name": node.id,
            "description": format!("Canon tool '{}' ({})", node.id, node.loc),
            "inputSchema": { "type": "object", "properties": props },
            "outputSchema": out_schema
        }));
    }

    tools
}

fn parse_facts_arg(args: &Value) -> BTreeMap<String, Value> {
    args.get("data")
        .and_then(Value::as_object)
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default()
}

fn tool_response(env: Envelope) -> Value {
    let is_error = !env.is_ok();
    let structured = serde_json::to_value(&env).unwrap_or(Value::Null);
    let text = serde_json::to_string(&structured).unwrap_or_default();
    json!({
        "content": [{ "type": "text", "text": text }],
        "structuredContent": structured,
        "isError": is_error
    })
}

fn query_canon(canon: &Canon, query: &str, limit: usize) -> Envelope {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(|s| s.to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let mut scored: Vec<(usize, Value)> = Vec::new();

    for (file, line, rec) in &canon.records {
        let serialized = serde_json::to_string(rec).unwrap_or_default();
        let hay = serialized.to_lowercase();
        let score: usize = if terms.is_empty() {
            1
        } else {
            terms.iter().filter(|t| hay.contains(t.as_str())).count()
        };
        if score > 0 {
            scored.push((
                score,
                json!({
                    "loc": format!("{file}:{line}"),
                    "score": score,
                    "record": rec,
                }),
            ));
        }
    }
    scored.sort_by_key(|(s, _)| std::cmp::Reverse(*s));
    let matches: Vec<Value> = scored.into_iter().take(limit).map(|(_, v)| v).collect();
    Envelope::ok(json!({ "matches": matches, "total": matches.len() }))
}

fn dry_run_rows(hub: &SessionHub, rows: &[String]) -> Envelope {
    let raw_map = hub.raw_files.read().expect("raw_files read");
    let mut docs_owned: Vec<(String, String, String)> = raw_map
        .iter()
        .map(|(k, v)| (k.clone(), String::from("."), v.clone()))
        .collect();
    drop(raw_map);

    let candidate = rows.join("\n");
    docs_owned.push((String::from("<candidate>"), String::from("."), candidate));
    let refs: Vec<SourceDoc<'_>> = docs_owned
        .iter()
        .map(|(n, r, c)| SourceDoc {
            name: n,
            root: r,
            content: c,
        })
        .collect();
    match Canon::parse_sources(&refs).and_then(|c| c.validate()) {
        Ok(rep) => Envelope::ok(json!({ "valid": true, "report": rep })),
        Err(errors) => Envelope::err(errors),
    }
}

fn stage_rows(hub: &SessionHub, rows: &[String]) -> Envelope {
    let mut staged = Vec::with_capacity(rows.len());
    for raw in rows {
        match stage_disabled_row(raw) {
            Ok(norm) => staged.push(norm),
            Err(e) => return Envelope::err(vec![e]),
        }
    }
    if let Envelope::Errors { errors } = dry_run_rows(hub, &staged) {
        return Envelope::err(errors);
    }

    let mut file = match OpenOptions::new()
        .create(true)
        .append(true)
        .open(&hub.primary_file)
    {
        Ok(f) => f,
        Err(e) => {
            return Envelope::err(vec![ExertError::new(
                "E_IO",
                Some(hub.primary_file.display().to_string()),
                e.to_string(),
            )]);
        }
    };
    for line in &staged {
        if let Err(e) = writeln!(file, "{line}") {
            return Envelope::err(vec![ExertError::new(
                "E_IO",
                Some(hub.primary_file.display().to_string()),
                e.to_string(),
            )]);
        }
    }
    match hub.reload() {
        Ok(fp) => Envelope::ok(json!({
            "staged": staged.len(),
            "file": hub.primary_file.display().to_string(),
            "fingerprint": fp
        })),
        Err(errors) => Envelope::err(errors),
    }
}

/// Dispatches an MCP `tools/call` invocation with live progress reporting and cancellation.
pub fn call_tool<F>(
    hub: &SessionHub,
    name: &str,
    args: &Value,
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Value
where
    F: FnMut(usize, &str),
{
    let canon = hub.canon_snapshot();
    let env = match name {
        "exert_check" => {
            let targets: Vec<String> = args
                .get("targets")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            let facts = parse_facts_arg(args);
            run_session_with_hooks(
                Session::check(canon, targets, facts),
                cancel,
                &mut on_progress,
            )
        }
        "exert_probe" => {
            let Some(state) = args.get("state").and_then(Value::as_str) else {
                return tool_response(Envelope::err(vec![ExertError::new(
                    "E_BAD_ARGS",
                    None,
                    "exert_probe requires string 'state'",
                )]));
            };
            let event = args.get("event").and_then(Value::as_str).map(String::from);
            let facts = parse_facts_arg(args);
            run_session_with_hooks(
                Session::probe(canon, state.to_string(), event, facts),
                cancel,
                &mut on_progress,
            )
        }
        "exert_step" => {
            let (Some(state), Some(event)) = (
                args.get("state").and_then(Value::as_str),
                args.get("event").and_then(Value::as_str),
            ) else {
                return tool_response(Envelope::err(vec![ExertError::new(
                    "E_BAD_ARGS",
                    None,
                    "exert_step requires string 'state' and 'event'",
                )]));
            };
            let dry_run = args
                .get("dry_run")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let facts = parse_facts_arg(args);
            run_session_with_hooks(
                Session::step(canon, state.to_string(), event.to_string(), facts, dry_run),
                cancel,
                &mut on_progress,
            )
        }
        "exert_query" => {
            let q = args.get("query").and_then(Value::as_str).unwrap_or("");
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
            query_canon(&canon, q, limit.clamp(1, 50))
        }
        "exert_dry_run" => {
            let rows: Vec<String> = args
                .get("rows")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            dry_run_rows(hub, &rows)
        }
        "exert_stage_rows" => {
            let rows: Vec<String> = args
                .get("rows")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            stage_rows(hub, &rows)
        }
        other => {
            if let Some(res) = hub
                .upstreams
                .read()
                .expect("upstreams read")
                .try_call(other, args)
            {
                return match res {
                    Ok(val) => val,
                    Err(err) => tool_response(Envelope::err(vec![err])),
                };
            }
            if let Some(node) = canon.execs.get(other)
                && node.enabled
                && !node.is_gate
            {
                let facts: BTreeMap<String, Value> = args
                    .as_object()
                    .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                    .unwrap_or_default();
                run_session_with_hooks(
                    Session::check(canon, vec![other.to_string()], facts),
                    cancel,
                    &mut on_progress,
                )
            } else {
                Envelope::err(vec![ExertError::new(
                    "E_UNKNOWN_TOOL",
                    Some(other.to_string()),
                    format!("unknown or disabled tool '{other}'"),
                )])
            }
        }
    };

    tool_response(env)
}

/// Returns all record summaries matching an active node ID (for `exert://node/{id}`).
pub fn read_node_resource(canon: &Canon, id: &str) -> Option<Value> {
    let rec = canon.records.iter().rev().find(|(_, _, r)| match r {
        Record::Meta { .. } => false,
        Record::Fact { id: i, .. }
        | Record::Tool { id: i, .. }
        | Record::Gate { id: i, .. }
        | Record::Edge { id: i, .. }
        | Record::Upstream { id: i, .. }
        | Record::Decision { id: i, .. }
        | Record::Acl { id: i, .. }
        | Record::Actor { id: i, .. } => i == id,
    })?;
    let deps: Vec<String> = canon
        .execs
        .get(id)
        .map(|n| extract_refs(n).into_iter().collect())
        .unwrap_or_default();
    Some(json!({
        "loc": format!("{}:{}", rec.0, rec.1),
        "record": rec.2,
        "deps": deps
    }))
}
