//! MCP built-in tools (`exert_check`, `exert_probe`, `exert_step`, `exert_query`, `exert_dry_run`, `exert_stage_rows`) + canon/upstream dispatch.

use crate::bitset::FilterExpr;
use crate::canon::{Canon, SourceDoc};
use crate::fsa::Session;
use crate::model::{Envelope, ExertError};
use crate::otel::{KeyValue, MetricKind, MetricValue, SpanKind, StatusCode, now_ns};
use crate::query::{QueryOpts, query_canon};
use crate::runner::{
    MAX_JOBS, RunEvent, format_active_nodes, resolve_jobs, run_session_traced_observed,
};
use crate::serve::session::SessionHub;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

fn builtin_tool_defs() -> Vec<Value> {
    vec![
        json!({
            "name": "exert_check",
            "description": "Evaluate enabled canon gates/tools (with optional target IDs, -F tag filters, and parallel wave jobs).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "targets": { "type": "array", "items": { "type": "string" } },
                    "filters": { "type": "array", "items": { "type": "string" } },
                    "facts": { "type": "object" },
                    "jobs": { "type": "integer", "minimum": 0, "maximum": 32 }
                }
            }
        }),
        json!({
            "name": "exert_probe",
            "description": "Run read-only Phase-1 FSA probe from a state (never runs Phase-2 effects).",
            "inputSchema": {
                "type": "object",
                "required": ["state"],
                "properties": {
                    "state": { "type": "string" },
                    "event": { "type": "string" },
                    "facts": { "type": "object" }
                }
            }
        }),
        json!({
            "name": "exert_step",
            "description": "Execute two-phase FSA transition from (state, event).",
            "inputSchema": {
                "type": "object",
                "required": ["state", "event"],
                "properties": {
                    "state": { "type": "string" },
                    "event": { "type": "string" },
                    "facts": { "type": "object" },
                    "dry_run": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "exert_query",
            "description": "Search canon records by keywords, kinds, bitset tag filters, and optional 1-hop DAG/FSA neighbors.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "kinds": { "type": "array", "items": { "type": "string" } },
                    "filters": { "type": "array", "items": { "type": "string" } },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100 },
                    "include_neighbors": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "exert_dry_run",
            "description": "Parse and statically validate candidate JSONL rows against the current canon without mutating disk.",
            "inputSchema": {
                "type": "object",
                "required": ["rows"],
                "properties": {
                    "rows": { "type": "array", "items": { "type": "string" } }
                }
            }
        }),
        json!({
            "name": "exert_stage_rows",
            "description": "Append candidate JSONL rows to the canon forced to enabled=false (waivers stripped) for human review.",
            "inputSchema": {
                "type": "object",
                "required": ["rows"],
                "properties": {
                    "rows": { "type": "array", "items": { "type": "string" } }
                }
            }
        }),
    ]
}

/// Lists all built-in, canon `tool`, and allowlisted upstream MCP tools permitted for `actor`.
pub fn list_tools_for_actor(hub: &SessionHub, actor: Option<&str>) -> Vec<Value> {
    let canon = hub.canon_snapshot();
    let mut tools = Vec::new();

    for def in builtin_tool_defs() {
        let name = def["name"].as_str().unwrap_or("");
        if hub.allows_tool(actor, name) {
            tools.push(def);
        }
    }

    for id in &canon.exec_order {
        let Some(node) = canon.execs.get(id) else {
            continue;
        };
        if node.is_gate() || !node.is_enabled() {
            continue;
        }
        if !hub.allows_tool(actor, id) {
            continue;
        }
        tools.push(json!({
            "name": id,
            "description": format!("Execute canon tool '{id}' ({})", node.loc),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "facts": { "type": "object" }
                }
            }
        }));
    }

    for up_tool in hub.list_upstream_tools() {
        let name = up_tool["name"].as_str().unwrap_or("");
        if hub.allows_tool(actor, name) {
            tools.push(up_tool);
        }
    }

    tools
}

fn extract_facts(args: &Value) -> BTreeMap<String, Value> {
    args.get("facts")
        .and_then(Value::as_object)
        .map(|obj| obj.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default()
}

fn extract_string_list(args: &Value, key: &str) -> Vec<String> {
    args.get(key)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

fn summarize_envelope(env: &Envelope) -> String {
    match env {
        Envelope::Errors { errors } => match errors.first() {
            Some(e) => format!("error: {} ({} total)", e.code, errors.len()),
            None => String::from("error"),
        },
        Envelope::Data { data } => {
            if let Some(passed) = data.get("passed").and_then(Value::as_array) {
                let waived = data
                    .get("waived")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                let ms = data
                    .get("elapsed_ms")
                    .or_else(|| data.get("stage_total_ms"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                return format!("ok ({} passed, {waived} waived, {ms}ms)", passed.len());
            }
            if let Some(passable) = data.get("passable").and_then(Value::as_array) {
                let blocked = data
                    .get("blocked")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                return format!("ok ({} passable, {blocked} blocked)", passable.len());
            }
            if let Some(to) = data.get("to").and_then(Value::as_str) {
                let status = if data.get("faulted").and_then(Value::as_bool) == Some(true) {
                    "faulted"
                } else {
                    "ok"
                };
                return format!("{status} (to={to})");
            }
            if let Some(total) = data.get("total").and_then(Value::as_u64) {
                return format!("ok ({total} total)");
            }
            if let Some(valid) = data.get("valid").and_then(Value::as_bool) {
                return format!("ok (valid={valid})");
            }
            if let Some(staged) = data.get("staged").and_then(Value::as_u64) {
                return format!("ok ({staged} staged)");
            }
            String::from("ok")
        }
    }
}

fn wrap_envelope(env: Envelope) -> Value {
    let is_error = !env.is_ok();
    let summary = summarize_envelope(&env);
    let structured = serde_json::to_value(&env).unwrap_or_else(|_| json!({}));
    json!({
        "content": [{ "type": "text", "text": summary }],
        "structuredContent": structured,
        "isError": is_error
    })
}

fn err_result(code: &str, id: Option<String>, msg: impl Into<String>) -> Value {
    wrap_envelope(Envelope::err(vec![ExertError::new(code, id, msg)]))
}

fn run_traced_with_progress(
    hub: &SessionHub,
    sess: Session,
    jobs: usize,
    progress_token: Option<&Value>,
    cancel: Option<&AtomicBool>,
    emit: &mut dyn FnMut(Value),
) -> Value {
    let empty_limits = BTreeMap::new();
    let mut on_event = |ev: RunEvent| {
        hub.push_run_event(&ev);
        let Some(tok) = progress_token else { return };
        match ev {
            RunEvent::RunStart { total, .. } => {
                let mut params = json!({
                    "progressToken": tok,
                    "progress": 0,
                    "message": "starting"
                });
                if let Some(t) = total
                    && let Some(obj) = params.as_object_mut()
                {
                    obj.insert("total".to_string(), json!(t));
                }
                emit(json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/progress",
                    "params": params
                }));
            }
            RunEvent::NodeDone {
                id,
                ok,
                elapsed_ms,
                done,
                total,
                active,
                ..
            } => {
                let status = if ok { "ok" } else { "err" };
                let msg = if active.is_empty() {
                    format!("{status} {id} ({elapsed_ms}ms)")
                } else {
                    format!(
                        "{status} {id} ({elapsed_ms}ms); running: {}",
                        format_active_nodes(&active)
                    )
                };
                let mut params = json!({
                    "progressToken": tok,
                    "progress": done,
                    "message": msg
                });
                if let Some(t) = total
                    && let Some(obj) = params.as_object_mut()
                {
                    obj.insert("total".to_string(), json!(t));
                }
                emit(json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/progress",
                    "params": params
                }));
            }
            RunEvent::Heartbeat {
                elapsed_ms,
                done,
                total,
                active,
                waiting,
            } => {
                emit(json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/message",
                    "params": {
                        "level": "info",
                        "logger": "exert.runner",
                        "data": {
                            "event": "heartbeat",
                            "elapsed_ms": elapsed_ms,
                            "done": done,
                            "total": total,
                            "waiting": waiting,
                            "active": format_active_nodes(&active)
                        }
                    }
                }));
            }
            RunEvent::NodeStart { .. } | RunEvent::RunDone { .. } => {}
        }
    };
    wrap_envelope(run_session_traced_observed(
        sess,
        jobs,
        &empty_limits,
        cancel,
        &hub.otel,
        Some(&mut on_event),
    ))
}

/// Executes an MCP `tools/call` invocation, collecting notifications into the returned `Vec`.
pub fn call_tool_for_actor(
    hub: &SessionHub,
    actor: Option<&str>,
    name: &str,
    args: &Value,
    progress_token: Option<&Value>,
    cancel: Option<&AtomicBool>,
) -> (Value, Vec<Value>) {
    let mut notifications = Vec::new();
    let res =
        call_tool_for_actor_stream(hub, actor, name, args, progress_token, cancel, &mut |n| {
            notifications.push(n)
        });
    (res, notifications)
}

/// Executes an MCP `tools/call` invocation, streaming progress and heartbeat notifications live to `emit`.
pub fn call_tool_for_actor_stream(
    hub: &SessionHub,
    actor: Option<&str>,
    name: &str,
    args: &Value,
    progress_token: Option<&Value>,
    cancel: Option<&AtomicBool>,
    emit: &mut dyn FnMut(Value),
) -> Value {
    let start_ns = now_ns();

    if !hub.allows_tool(actor, name) {
        let res = err_result(
            "E_FORBIDDEN",
            Some(name.to_string()),
            format!("actor is not permitted to invoke tool '{name}'"),
        );
        record_tool_telemetry(hub, name, start_ns, false);
        return res;
    }

    if !matches!(name, "exert_check" | "exert_probe" | "exert_step")
        && let Some(tok) = progress_token
    {
        emit(json!({
            "jsonrpc": "2.0",
            "method": "notifications/progress",
            "params": { "progressToken": tok, "progress": 0, "total": 1 }
        }));
    }

    let result = match name {
        "exert_check" => {
            let targets = extract_string_list(args, "targets");
            let raw_filters = extract_string_list(args, "filters");
            let mut filters = Vec::new();
            let mut bad_filter = None;
            for f in &raw_filters {
                match FilterExpr::parse(f) {
                    Ok(parsed) => filters.push(parsed),
                    Err(e) => {
                        bad_filter = Some(e);
                        break;
                    }
                }
            }
            if let Some(e) = bad_filter {
                wrap_envelope(Envelope::err(vec![e]))
            } else {
                let jobs_res = match args.get("jobs") {
                    None => Ok(1),
                    Some(v) => match v.as_u64().and_then(|n| usize::try_from(n).ok()) {
                        Some(raw) => resolve_jobs(raw),
                        None => Err(ExertError::new(
                            "E_BAD_ARGS",
                            Some("jobs".to_string()),
                            format!(
                                "exert_check 'jobs' must be an integer in 0..={MAX_JOBS}, got {v}"
                            ),
                        )
                        .with_hint(format!(
                            "pass 0 for CPU-core auto-sizing or an integer in 1..={MAX_JOBS}"
                        ))),
                    },
                };
                match jobs_res {
                    Ok(jobs) => {
                        let facts = extract_facts(args);
                        let sess =
                            Session::check_filtered(hub.canon_snapshot(), targets, &filters, facts);
                        run_traced_with_progress(hub, sess, jobs, progress_token, cancel, emit)
                    }
                    Err(e) => wrap_envelope(Envelope::err(vec![e])),
                }
            }
        }
        "exert_probe" => {
            let Some(state) = args.get("state").and_then(Value::as_str) else {
                return err_result("E_BAD_ARGS", None, "exert_probe requires string 'state'");
            };
            if !hub.allows_probe(actor, state) {
                err_result(
                    "E_FORBIDDEN",
                    Some(state.to_string()),
                    format!("actor is not permitted to probe state '{state}'"),
                )
            } else {
                let event = args.get("event").and_then(Value::as_str).map(String::from);
                let facts = extract_facts(args);
                let sess = Session::probe(hub.canon_snapshot(), state.to_string(), event, facts);
                run_traced_with_progress(hub, sess, 1, progress_token, cancel, emit)
            }
        }
        "exert_step" => {
            let Some(state) = args.get("state").and_then(Value::as_str) else {
                return err_result("E_BAD_ARGS", None, "exert_step requires string 'state'");
            };
            let Some(event) = args.get("event").and_then(Value::as_str) else {
                return err_result("E_BAD_ARGS", None, "exert_step requires string 'event'");
            };
            if !hub.allows_step(actor, state, event) {
                err_result(
                    "E_FORBIDDEN",
                    Some(format!("{state}:{event}")),
                    format!("actor is not permitted to step ({state}, {event})"),
                )
            } else {
                let facts = extract_facts(args);
                let dry_run = args
                    .get("dry_run")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let sess = Session::step(
                    hub.canon_snapshot(),
                    state.to_string(),
                    event.to_string(),
                    facts,
                    dry_run,
                );
                run_traced_with_progress(hub, sess, 1, progress_token, cancel, emit)
            }
        }
        "exert_query" => {
            let text = args.get("query").and_then(Value::as_str).unwrap_or("");
            let kinds = extract_string_list(args, "kinds");
            let raw_filters = extract_string_list(args, "filters");
            let mut filters = Vec::new();
            let mut bad_filter = None;
            for f in &raw_filters {
                match FilterExpr::parse(f) {
                    Ok(parsed) => filters.push(parsed),
                    Err(e) => {
                        bad_filter = Some(e);
                        break;
                    }
                }
            }
            if let Some(e) = bad_filter {
                wrap_envelope(Envelope::err(vec![e]))
            } else {
                let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
                let include_neighbors = args
                    .get("include_neighbors")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let canon = hub.canon_snapshot();
                let data = query_canon(
                    &canon,
                    &QueryOpts {
                        text,
                        kinds: &kinds,
                        filters: &filters,
                        limit,
                        include_neighbors,
                    },
                );
                wrap_envelope(Envelope::ok(data))
            }
        }
        "exert_dry_run" => {
            let rows = extract_string_list(args, "rows");
            let mut combined = hub
                .raw_files_snapshot()
                .first()
                .map(|(_, c)| c.clone())
                .unwrap_or_default();
            if !combined.is_empty() && !combined.ends_with('\n') {
                combined.push('\n');
            }
            for r in &rows {
                combined.push_str(r);
                combined.push('\n');
            }
            match Canon::parse_sources(&[SourceDoc {
                name: "dry_run.jsonl",
                root: ".",
                content: &combined,
            }])
            .and_then(|c| c.validate())
            {
                Ok(rep) => wrap_envelope(Envelope::ok(json!({
                    "valid": true,
                    "report": rep
                }))),
                Err(errs) => wrap_envelope(Envelope::err(errs)),
            }
        }
        "exert_stage_rows" => {
            let rows = extract_string_list(args, "rows");
            match hub.stage_rows(&rows) {
                Ok((staged, fp)) => wrap_envelope(Envelope::ok(json!({
                    "staged": staged,
                    "fingerprint": fp
                }))),
                Err(errs) => wrap_envelope(Envelope::err(errs)),
            }
        }
        other => {
            let canon = hub.canon_snapshot();
            if canon.execs.contains_key(other) {
                let facts = extract_facts(args);
                let sess = Session::check(canon, vec![other.to_string()], facts);
                run_traced_with_progress(hub, sess, 1, None, cancel, emit)
            } else if let Some(up_res) = hub.try_call_upstream(other, args) {
                match up_res {
                    Ok(v) => v,
                    Err(e) => wrap_envelope(Envelope::err(vec![e])),
                }
            } else {
                err_result(
                    "E_UNKNOWN_TOOL",
                    Some(other.to_string()),
                    format!("unknown MCP tool '{other}'"),
                )
            }
        }
    };

    if !matches!(name, "exert_check" | "exert_probe" | "exert_step")
        && let Some(tok) = progress_token
    {
        emit(json!({
            "jsonrpc": "2.0",
            "method": "notifications/progress",
            "params": { "progressToken": tok, "progress": 1, "total": 1 }
        }));
    }

    let ok = !result
        .get("isError")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    record_tool_telemetry(hub, name, start_ns, ok);

    result
}

fn record_tool_telemetry(hub: &SessionHub, name: &str, start_ns: u64, ok: bool) {
    let end_ns = now_ns();
    let dur_ms = end_ns.saturating_sub(start_ns) as f64 / 1_000_000.0;
    let attrs = vec![
        KeyValue::str("mcp.tool", name),
        KeyValue::bool("mcp.ok", ok),
    ];
    hub.otel.emit_span(
        format!("mcp.tool.{name}"),
        SpanKind::Server,
        (start_ns, end_ns),
        (
            if ok {
                StatusCode::Ok
            } else {
                StatusCode::Error
            },
            if ok { "" } else { "tool call returned error" },
        ),
        attrs.clone(),
    );
    hub.otel.emit_metric(
        "exert.mcp.tool_duration_ms",
        "ms",
        MetricKind::Gauge,
        MetricValue::Double(dur_ms),
        attrs,
    );
}
