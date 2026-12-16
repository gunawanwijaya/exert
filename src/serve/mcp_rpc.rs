//! JSON-RPC 2.0 MCP dispatcher (`tools`, `resources`, `templates`, `completions`, `prompts`, `logging`).

use crate::serve::mcp_tools::{call_tool, list_tools, read_node_resource};
use crate::serve::session::{LogLevel, SessionHub};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;

/// Protocol version advertised during `initialize`.
pub const MCP_PROTOCOL_VERSION: &str = "2025-11-25";

/// Result of dispatching a single JSON-RPC 2.0 message.
#[derive(Debug, Clone)]
pub struct RpcOutcome {
    /// Optional JSON-RPC response (`None` for notifications).
    pub response: Option<Value>,
    /// Any progress/log notifications emitted while handling the request.
    pub notifications: Vec<Value>,
}

fn ok_resp(id: Value, result: Value) -> RpcOutcome {
    RpcOutcome {
        response: Some(json!({ "jsonrpc": "2.0", "id": id, "result": result })),
        notifications: Vec::new(),
    }
}

fn err_resp(id: Value, code: i64, msg: &str) -> RpcOutcome {
    RpcOutcome {
        response: Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": msg }
        })),
        notifications: Vec::new(),
    }
}

/// Converts a JSON-RPC `id` (`string | number`) into a canonical lookup key.
#[doc(hidden)]
pub fn req_id_key(id: &Value) -> String {
    match id {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Dispatches one parsed JSON-RPC 2.0 message against `hub`.
pub fn dispatch_rpc(hub: &SessionHub, session_id: &str, msg: &Value) -> RpcOutcome {
    let Some(method) = msg.get("method").and_then(Value::as_str) else {
        return RpcOutcome {
            response: None,
            notifications: Vec::new(),
        };
    };

    let id = msg.get("id").cloned();
    let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));

    if method == "notifications/cancelled" {
        if let Some(target_id) = params.get("requestId") {
            hub.trigger_cancel(&req_id_key(target_id));
        }
        return RpcOutcome {
            response: None,
            notifications: Vec::new(),
        };
    }
    if method.starts_with("notifications/") {
        return RpcOutcome {
            response: None,
            notifications: Vec::new(),
        };
    }

    let Some(req_id) = id else {
        return RpcOutcome {
            response: None,
            notifications: Vec::new(),
        };
    };

    match method {
        "initialize" => {
            hub.ensure_session(session_id);
            ok_resp(
                req_id,
                json!({
                    "protocolVersion": MCP_PROTOCOL_VERSION,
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
            )
        }
        "ping" => ok_resp(req_id, json!({})),
        "tools/list" => {
            let canon = hub.canon_snapshot();
            let mut tools = list_tools(&canon);
            tools.extend(hub.upstreams.read().expect("upstreams read").list_tools());
            ok_resp(req_id, json!({ "tools": tools }))
        }
        "tools/call" => {
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return err_resp(req_id, -32602, "tools/call requires string 'name'");
            };
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let progress_token = params
                .get("_meta")
                .and_then(|m| m.get("progressToken"))
                .cloned();
            let id_key = req_id_key(&req_id);
            let cancel = hub.register_cancel(&id_key);
            let mut notifications = Vec::new();

            let result = call_tool(hub, name, &args, &cancel, |done, node_id| {
                if let Some(tok) = &progress_token {
                    notifications.push(json!({
                        "jsonrpc": "2.0",
                        "method": "notifications/progress",
                        "params": {
                            "progressToken": tok,
                            "progress": done,
                            "message": node_id
                        }
                    }));
                }
                if hub.allows_log(session_id, LogLevel::Info) {
                    notifications.push(json!({
                        "jsonrpc": "2.0",
                        "method": "notifications/message",
                        "params": {
                            "level": "info",
                            "logger": "exert",
                            "data": format!("completed node '{node_id}'")
                        }
                    }));
                }
            });
            hub.clear_cancel(&id_key);

            RpcOutcome {
                response: Some(json!({ "jsonrpc": "2.0", "id": req_id, "result": result })),
                notifications,
            }
        }
        "resources/list" => {
            let raw = hub.raw_files.read().expect("raw_files read");
            let list: Vec<Value> = raw
                .keys()
                .map(|path| {
                    json!({
                        "uri": format!("exert://file/{path}"),
                        "name": path,
                        "mimeType": "application/x-ndjson"
                    })
                })
                .collect();
            ok_resp(req_id, json!({ "resources": list }))
        }
        "resources/templates/list" => ok_resp(
            req_id,
            json!({
                "resourceTemplates": [
                    {
                        "uriTemplate": "exert://node/{id}",
                        "name": "Canon Node",
                        "description": "Single fact, tool, gate, edge, or decision record plus DAG dependencies.",
                        "mimeType": "application/json"
                    },
                    {
                        "uriTemplate": "exert://state/{state}",
                        "name": "FSA State Outgoing Edges",
                        "description": "All outgoing edges, gates, and fault_to targets from an FSA state.",
                        "mimeType": "application/json"
                    },
                    {
                        "uriTemplate": "exert://file/{path}",
                        "name": "Raw Canon File",
                        "description": "Raw .exert.jsonl contents of a loaded file.",
                        "mimeType": "application/x-ndjson"
                    }
                ]
            }),
        ),
        "resources/read" => {
            let Some(uri) = params.get("uri").and_then(Value::as_str) else {
                return err_resp(req_id, -32602, "resources/read requires string 'uri'");
            };
            if let Some(node_id) = uri.strip_prefix("exert://node/") {
                let canon = hub.canon_snapshot();
                let Some(val) = read_node_resource(&canon, node_id) else {
                    return err_resp(req_id, -32002, &format!("node '{node_id}' not found"));
                };
                return ok_resp(
                    req_id,
                    json!({
                        "contents": [{
                            "uri": uri,
                            "mimeType": "application/json",
                            "text": serde_json::to_string(&val).unwrap_or_default()
                        }]
                    }),
                );
            }
            if let Some(state) = uri.strip_prefix("exert://state/") {
                let canon = hub.canon_snapshot();
                let edges: Vec<Value> = canon
                    .edges
                    .iter()
                    .filter(|e| e.enabled && e.from == state)
                    .map(|e| {
                        json!({
                            "id": e.id,
                            "on": e.on,
                            "to": e.to,
                            "priority": e.priority,
                            "gates": e.gates,
                            "effects": e.effects,
                            "fault_to": e.fault_to
                        })
                    })
                    .collect();
                return ok_resp(
                    req_id,
                    json!({
                        "contents": [{
                            "uri": uri,
                            "mimeType": "application/json",
                            "text": serde_json::to_string(&json!({ "state": state, "edges": edges })).unwrap_or_default()
                        }]
                    }),
                );
            }
            if let Some(path) = uri.strip_prefix("exert://file/") {
                let raw = hub.raw_files.read().expect("raw_files read");
                let Some(text) = raw.get(path) else {
                    return err_resp(req_id, -32002, &format!("file '{path}' not found"));
                };
                return ok_resp(
                    req_id,
                    json!({
                        "contents": [{
                            "uri": uri,
                            "mimeType": "application/x-ndjson",
                            "text": text
                        }]
                    }),
                );
            }
            err_resp(req_id, -32002, &format!("unsupported resource uri '{uri}'"))
        }
        "resources/subscribe" => {
            if let Some(uri) = params.get("uri").and_then(Value::as_str) {
                hub.subscribe(session_id, uri.to_string());
            }
            ok_resp(req_id, json!({}))
        }
        "resources/unsubscribe" => {
            if let Some(uri) = params.get("uri").and_then(Value::as_str) {
                hub.unsubscribe(session_id, uri);
            }
            ok_resp(req_id, json!({}))
        }
        "logging/setLevel" => {
            let Some(level_str) = params.get("level").and_then(Value::as_str) else {
                return err_resp(req_id, -32602, "logging/setLevel requires 'level'");
            };
            let Some(level) = LogLevel::parse(level_str) else {
                return err_resp(req_id, -32602, &format!("invalid log level '{level_str}'"));
            };
            hub.set_log_level(session_id, level);
            ok_resp(req_id, json!({}))
        }
        "completion/complete" => {
            let prefix = params
                .get("argument")
                .and_then(|a| a.get("value"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let arg_name = params
                .get("argument")
                .and_then(|a| a.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let canon = hub.canon_snapshot();
            let mut candidates = BTreeSet::new();
            if arg_name == "state" {
                for e in &canon.edges {
                    if e.enabled {
                        candidates.insert(e.from.clone());
                        candidates.insert(e.to.clone());
                    }
                }
            } else {
                for id in canon.facts.keys().chain(canon.execs.keys()) {
                    candidates.insert(id.clone());
                }
            }
            let values: Vec<String> = candidates
                .into_iter()
                .filter(|c| c.starts_with(prefix))
                .take(50)
                .collect();
            let total = values.len();
            ok_resp(
                req_id,
                json!({ "completion": { "values": values, "total": total, "hasMore": false } }),
            )
        }
        "prompts/list" => ok_resp(
            req_id,
            json!({
                "prompts": [
                    {
                        "name": "exert_audit_repo",
                        "description": "Run exert_check and summarize any failing governance gates.",
                        "arguments": []
                    },
                    {
                        "name": "exert_author_edge",
                        "description": "Draft a new FSA edge transition and stage it disabled via exert_stage_rows.",
                        "arguments": [
                            { "name": "state", "description": "Source FSA state", "required": true }
                        ]
                    }
                ]
            }),
        ),
        "prompts/get" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            match name {
                "exert_audit_repo" => ok_resp(
                    req_id,
                    json!({
                        "messages": [{
                            "role": "user",
                            "content": { "type": "text", "text": "Call exert_check and report all passing and failing gate IDs." }
                        }]
                    }),
                ),
                "exert_author_edge" => {
                    let st = params
                        .get("arguments")
                        .and_then(|a| a.get("state"))
                        .and_then(Value::as_str)
                        .unwrap_or("draft");
                    ok_resp(
                        req_id,
                        json!({
                            "messages": [{
                                "role": "user",
                                "content": { "type": "text", "text": format!("Read exert://state/{st}, design a candidate edge JSONL row, verify with exert_dry_run, and stage with exert_stage_rows.") }
                            }]
                        }),
                    )
                }
                _ => err_resp(req_id, -32602, &format!("unknown prompt '{name}'")),
            }
        }
        _ => err_resp(req_id, -32601, &format!("method '{method}' not found")),
    }
}

/// Helper used by tests to inspect cancellation registration without spawning HTTP/stdio.
#[doc(hidden)]
pub fn cancel_flag_for_test(hub: &SessionHub, req_id: &str) -> std::sync::Arc<AtomicBool> {
    hub.register_cancel(req_id)
}
