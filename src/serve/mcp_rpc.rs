//! JSON-RPC 2.0 MCP 2025-11-25 dispatcher (tools, resources, completions, prompts, logging, cancellation).

use crate::otel::{KeyValue, MetricKind, MetricValue};
use crate::query::read_node_resource;
use crate::serve::mcp_tools::{call_tool_for_actor_traced, list_tools_for_actor};
use crate::serve::session::{LogLevel, SessionHub};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// Result of dispatching one JSON-RPC message (optional reply + zero or more server notifications).
#[derive(Debug, Clone)]
pub struct RpcOutcome {
    /// JSON-RPC response (`None` for incoming notifications).
    pub response: Option<Value>,
    /// Outbound notifications (such as `notifications/progress`) emitted during handling.
    pub notifications: Vec<Value>,
}

/// Converts a JSON-RPC `id` (number or string) into a canonical lookup key.
pub fn req_id_key(id: &Value) -> String {
    match id {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Test helper registering a cancellation flag under `req_id`.
#[doc(hidden)]
pub fn cancel_flag_for_test(hub: &SessionHub, req_id: &str) -> Arc<AtomicBool> {
    hub.register_cancel(req_id)
}

fn ok_resp(id: &Value, result: Value) -> RpcOutcome {
    RpcOutcome {
        response: Some(json!({ "jsonrpc": "2.0", "id": id, "result": result })),
        notifications: Vec::new(),
    }
}

fn err_resp(id: &Value, code: i64, message: impl Into<String>) -> RpcOutcome {
    RpcOutcome {
        response: Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": message.into() }
        })),
        notifications: Vec::new(),
    }
}

/// Dispatches an incoming MCP JSON-RPC message without actor context (stdio or unauthenticated loopback).
pub fn dispatch_rpc(hub: &SessionHub, session_id: &str, msg: &Value) -> RpcOutcome {
    dispatch_rpc_as(hub, session_id, None, msg)
}

/// Dispatches an incoming MCP JSON-RPC message scoped to authenticated `actor`.
pub fn dispatch_rpc_as(
    hub: &SessionHub,
    session_id: &str,
    actor: Option<&str>,
    msg: &Value,
) -> RpcOutcome {
    dispatch_rpc_as_traced(hub, session_id, actor, None, msg)
}

pub(crate) fn dispatch_rpc_as_traced(
    hub: &SessionHub,
    session_id: &str,
    actor: Option<&str>,
    traceparent: Option<&str>,
    msg: &Value,
) -> RpcOutcome {
    let mut notifications = Vec::new();
    let mut outcome =
        dispatch_rpc_stream_traced(hub, session_id, actor, traceparent, msg, &mut |n| {
            notifications.push(n);
        });
    outcome.notifications = notifications;
    outcome
}

/// Dispatches an incoming MCP JSON-RPC message while streaming progress/heartbeat notifications live to `emit`.
pub fn dispatch_rpc_stream(
    hub: &SessionHub,
    session_id: &str,
    actor: Option<&str>,
    msg: &Value,
    emit: &mut dyn FnMut(Value),
) -> RpcOutcome {
    dispatch_rpc_stream_traced(hub, session_id, actor, None, msg, emit)
}

pub(crate) fn dispatch_rpc_stream_traced(
    hub: &SessionHub,
    session_id: &str,
    actor: Option<&str>,
    traceparent: Option<&str>,
    msg: &Value,
    emit: &mut dyn FnMut(Value),
) -> RpcOutcome {
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
    let id_opt = msg.get("id");

    hub.otel.emit_metric(
        "exert.mcp.rpc_requests",
        "1",
        MetricKind::Sum,
        MetricValue::Int(1),
        vec![KeyValue::str("mcp.method", method)],
    );

    // Notifications (no `id`)
    if id_opt.is_none() {
        if method == "notifications/cancelled"
            && let Some(req_id) = params.get("requestId")
        {
            hub.trigger_cancel(&req_id_key(req_id));
        }
        return RpcOutcome {
            response: None,
            notifications: Vec::new(),
        };
    }

    let id = id_opt.expect("checked");
    match method {
        "initialize" => ok_resp(
            id,
            json!({
                "protocolVersion": "2025-11-25",
                "capabilities": {
                    "tools": { "listChanged": true },
                    "resources": { "subscribe": true, "listChanged": true },
                    "prompts": { "listChanged": false },
                    "logging": {},
                    "completions": {}
                },
                "serverInfo": {
                    "name": "exert",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }),
        ),
        "ping" => ok_resp(id, json!({})),
        "tools/list" => ok_resp(id, json!({ "tools": list_tools_for_actor(hub, actor) })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let meta = params.get("_meta");
            let progress_tok = meta.and_then(|m| m.get("progressToken"));
            let tp = traceparent.or_else(|| {
                meta.and_then(|m| m.get("traceparent"))
                    .and_then(Value::as_str)
            });
            let req_key = req_id_key(id);
            let cancel_flag = hub.register_cancel(&req_key);
            let result = call_tool_for_actor_traced(
                hub,
                actor,
                name,
                &args,
                (progress_tok, tp),
                Some(cancel_flag.as_ref()),
                emit,
            );
            hub.clear_cancel(&req_key);
            RpcOutcome {
                response: Some(json!({ "jsonrpc": "2.0", "id": id, "result": result })),
                notifications: Vec::new(),
            }
        }
        "resources/list" => {
            let resources: Vec<Value> = hub
                .raw_files_snapshot()
                .into_iter()
                .map(|(path, _)| {
                    json!({
                        "uri": format!("exert://file/{path}"),
                        "name": path,
                        "mimeType": "application/jsonl"
                    })
                })
                .collect();
            ok_resp(id, json!({ "resources": resources }))
        }
        "resources/templates/list" => ok_resp(
            id,
            json!({
                "resourceTemplates": [
                    {
                        "uriTemplate": "exert://node/{id}",
                        "name": "Canon Node",
                        "description": "Inspect a compiled fact, tool, gate, edge, state, acl, actor, or decision with 1-hop neighbors",
                        "mimeType": "application/json"
                    },
                    {
                        "uriTemplate": "exert://state/{state}",
                        "name": "FSA State",
                        "description": "Inspect outgoing and incoming transitions for an FSA state",
                        "mimeType": "application/json"
                    },
                    {
                        "uriTemplate": "exert://file/{path}",
                        "name": "Canon File",
                        "description": "Read raw .exert.jsonl source text",
                        "mimeType": "application/jsonl"
                    }
                ]
            }),
        ),
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            read_resource(hub, id, uri)
        }
        "resources/subscribe" => {
            if let Some(uri) = params.get("uri").and_then(Value::as_str) {
                hub.subscribe(session_id, uri);
            }
            ok_resp(id, json!({}))
        }
        "resources/unsubscribe" => {
            if let Some(uri) = params.get("uri").and_then(Value::as_str) {
                hub.unsubscribe(session_id, uri);
            }
            ok_resp(id, json!({}))
        }
        "completion/complete" => {
            let arg = params.get("argument").cloned().unwrap_or_else(|| json!({}));
            let arg_name = arg.get("name").and_then(Value::as_str).unwrap_or("");
            let prefix = arg.get("value").and_then(Value::as_str).unwrap_or("");
            let values = complete_values(hub, arg_name, prefix);
            ok_resp(
                id,
                json!({
                    "completion": {
                        "values": values,
                        "hasMore": false
                    }
                }),
            )
        }
        "logging/setLevel" => {
            let lvl_str = params.get("level").and_then(Value::as_str).unwrap_or("");
            match LogLevel::parse(lvl_str) {
                Some(lvl) => {
                    hub.set_log_level(session_id, lvl);
                    ok_resp(id, json!({}))
                }
                None => err_resp(id, -32602, format!("invalid log level '{lvl_str}'")),
            }
        }
        "prompts/list" => ok_resp(
            id,
            json!({
                "prompts": [
                    {
                        "name": "exert_audit_repo",
                        "description": "Audit active canon gates, waived rules, and disabled states."
                    },
                    {
                        "name": "exert_author_edge",
                        "description": "Draft a guarded two-phase FSA edge from a state.",
                        "arguments": [{ "name": "state", "required": true }]
                    }
                ]
            }),
        ),
        "prompts/get" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let p_args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match name {
                "exert_audit_repo" => ok_resp(
                    id,
                    json!({
                        "messages": [{
                            "role": "user",
                            "content": {
                                "type": "text",
                                "text": "Run exert_check and exert_query to audit all active gates, tag axes, waived rules, and FSA transitions in this canon."
                            }
                        }]
                    }),
                ),
                "exert_author_edge" => {
                    let st = p_args
                        .get("state")
                        .and_then(Value::as_str)
                        .unwrap_or("draft");
                    ok_resp(
                        id,
                        json!({
                            "messages": [{
                                "role": "user",
                                "content": {
                                    "type": "text",
                                    "text": format!("Inspect exert://state/{st}, validate new JSONL rows with exert_dry_run, and stage them with exert_stage_rows.")
                                }
                            }]
                        }),
                    )
                }
                other => err_resp(id, -32602, format!("unknown prompt '{other}'")),
            }
        }
        other => err_resp(id, -32601, format!("method not found: '{other}'")),
    }
}

fn read_resource(hub: &SessionHub, id: &Value, uri: &str) -> RpcOutcome {
    if let Some(node_id) = uri.strip_prefix("exert://node/") {
        let canon = hub.canon_snapshot();
        return match read_node_resource(&canon, node_id) {
            Some(payload) => ok_resp(
                id,
                json!({
                    "contents": [{
                        "uri": uri,
                        "mimeType": "application/json",
                        "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
                    }]
                }),
            ),
            None => err_resp(id, -32002, format!("node '{node_id}' not found")),
        };
    }

    if let Some(state) = uri.strip_prefix("exert://state/") {
        let canon = hub.canon_snapshot();
        let outgoing: Vec<Value> = canon
            .edges
            .iter()
            .filter(|e| e.from == state)
            .map(|e| json!({ "id": e.id, "on": e.on, "to": e.to, "enabled": e.is_enabled(), "priority": e.priority, "gates": e.gates, "effects": e.effects }))
            .collect();
        let incoming: Vec<Value> = canon
            .edges
            .iter()
            .filter(|e| e.to == state || e.fault_to.as_deref() == Some(state))
            .map(|e| json!({ "id": e.id, "from": e.from, "on": e.on, "enabled": e.is_enabled() }))
            .collect();
        let payload = json!({
            "state": state,
            "disabled": canon.is_state_disabled(state),
            "outgoing": outgoing,
            "incoming": incoming
        });
        return ok_resp(
            id,
            json!({
                "contents": [{
                    "uri": uri,
                    "mimeType": "application/json",
                    "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
                }]
            }),
        );
    }

    if let Some(file_path) = uri.strip_prefix("exert://file/") {
        let files = hub.raw_files_snapshot();
        return match files.into_iter().find(|(p, _)| p == file_path) {
            Some((_, text)) => ok_resp(
                id,
                json!({
                    "contents": [{
                        "uri": uri,
                        "mimeType": "application/jsonl",
                        "text": text
                    }]
                }),
            ),
            None => err_resp(id, -32002, format!("file '{file_path}' not loaded")),
        };
    }

    err_resp(id, -32602, format!("unsupported resource URI '{uri}'"))
}

fn complete_values(hub: &SessionHub, arg_name: &str, prefix: &str) -> Vec<String> {
    let canon = hub.canon_snapshot();
    let mut set = BTreeSet::new();
    match arg_name {
        "state" => {
            for s in canon.states.keys() {
                set.insert(s.clone());
            }
            for e in &canon.edges {
                set.insert(e.from.clone());
                set.insert(e.to.clone());
                if let Some(ft) = &e.fault_to {
                    set.insert(ft.clone());
                }
            }
        }
        "tag" | "filter" => {
            for (k, meta) in canon.tag_interner.axes() {
                for v in &meta.values {
                    set.insert(format!("{k}={v}"));
                }
            }
        }
        _ => {
            for id in canon.execs.keys() {
                set.insert(id.clone());
            }
            for id in canon.facts.keys() {
                set.insert(id.clone());
            }
            for e in &canon.edges {
                set.insert(e.id.clone());
            }
        }
    }
    set.into_iter()
        .filter(|v| v.starts_with(prefix))
        .take(32)
        .collect()
}
