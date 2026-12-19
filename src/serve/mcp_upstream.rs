//! Persistent stdio MCP upstream proxy pool with allowlist filtering and banner-resilient JSON-RPC framing.

use crate::bitset::glob_matches;
use crate::canon::Canon;
use crate::model::{ExertError, Record};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;

/// Returns `true` if `tool_name` matches any allowlist pattern (`*`, exact, or `prefix*`).
pub fn allow_matches(allow: &[String], tool_name: &str) -> bool {
    allow.iter().any(|pat| glob_matches(pat, tool_name))
}

struct UpstreamSpec {
    id: String,
    cmd: Vec<String>,
    allow: Vec<String>,
}

struct LiveChild {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Drop for LiveChild {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct UpstreamEntry {
    spec: UpstreamSpec,
    proc: Mutex<Option<LiveChild>>,
}

impl UpstreamEntry {
    fn ensure_connected(
        spec: &UpstreamSpec,
        slot: &mut Option<LiveChild>,
    ) -> Result<(), ExertError> {
        if slot.is_some() {
            return Ok(());
        }
        if spec.cmd.is_empty() || spec.cmd[0].trim().is_empty() {
            return Err(ExertError::new(
                "E_UPSTREAM_SPAWN",
                Some(spec.id.clone()),
                format!("upstream '{}' has empty cmd", spec.id),
            ));
        }
        let mut child = Command::new(&spec.cmd[0])
            .args(&spec.cmd[1..])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| {
                ExertError::new(
                    "E_UPSTREAM_SPAWN",
                    Some(spec.id.clone()),
                    format!("failed to spawn upstream '{}': {e}", spec.id),
                )
            })?;
        let stdin = child.stdin.take().ok_or_else(|| {
            ExertError::new(
                "E_UPSTREAM_SPAWN",
                Some(spec.id.clone()),
                "missing stdin pipe",
            )
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            ExertError::new(
                "E_UPSTREAM_SPAWN",
                Some(spec.id.clone()),
                "missing stdout pipe",
            )
        })?;

        let mut live = LiveChild {
            child,
            stdin,
            stdout: BufReader::new(stdout),
            next_id: 1,
        };

        let init_req = json!({
            "jsonrpc": "2.0",
            "id": live.next_id,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": { "name": "exert", "version": env!("CARGO_PKG_VERSION") }
            }
        });
        live.next_id += 1;
        let _ = Self::rpc_raw(&spec.id, &mut live, &init_req)?;

        let notif = json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        });
        let _ = writeln!(live.stdin, "{notif}");
        let _ = live.stdin.flush();

        *slot = Some(live);
        Ok(())
    }

    fn rpc_raw(id: &str, live: &mut LiveChild, req: &Value) -> Result<Value, ExertError> {
        let req_id = req.get("id").cloned();
        writeln!(live.stdin, "{req}").map_err(|e| {
            ExertError::new(
                "E_UPSTREAM_IO",
                Some(id.to_string()),
                format!("upstream write failed: {e}"),
            )
        })?;
        live.stdin.flush().map_err(|e| {
            ExertError::new(
                "E_UPSTREAM_IO",
                Some(id.to_string()),
                format!("upstream flush failed: {e}"),
            )
        })?;

        let mut line = String::new();
        for _ in 0..64 {
            line.clear();
            let n = live.stdout.read_line(&mut line).map_err(|e| {
                ExertError::new(
                    "E_UPSTREAM_IO",
                    Some(id.to_string()),
                    format!("upstream read failed: {e}"),
                )
            })?;
            if n == 0 {
                return Err(ExertError::new(
                    "E_UPSTREAM_EOF",
                    Some(id.to_string()),
                    format!("upstream '{id}' closed stdout before replying"),
                ));
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            if req_id.is_some() && val.get("id") != req_id.as_ref() {
                continue;
            }
            return Ok(val);
        }
        Err(ExertError::new(
            "E_UPSTREAM_EOF",
            Some(id.to_string()),
            format!("upstream '{id}' exceeded noise limit without JSON-RPC response"),
        ))
    }

    fn request(&self, method: &str, params: Value) -> Result<Value, ExertError> {
        let mut slot = self.proc.lock().expect("upstream lock");
        Self::ensure_connected(&self.spec, &mut slot)?;
        let live = slot.as_mut().expect("connected");
        let id = live.next_id;
        live.next_id += 1;
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });
        let resp = Self::rpc_raw(&self.spec.id, live, &req);
        if resp.is_err() {
            *slot = None;
        }
        resp
    }
}

/// Pool of active stdio MCP upstream servers declared in a [`Canon`].
#[derive(Default)]
pub struct UpstreamPool {
    entries: BTreeMap<String, UpstreamEntry>,
}

impl UpstreamPool {
    /// Builds a pool from all active `kind: "upstream"` records in `canon`.
    pub fn from_canon(canon: &Canon) -> Self {
        let mut entries = BTreeMap::new();
        for (_, _, rec) in &canon.records {
            if let Record::Upstream {
                id,
                enabled: true,
                cmd,
                allow,
                ..
            } = rec
            {
                entries.insert(
                    id.clone(),
                    UpstreamEntry {
                        spec: UpstreamSpec {
                            id: id.clone(),
                            cmd: cmd.clone(),
                            allow: allow.clone(),
                        },
                        proc: Mutex::new(None),
                    },
                );
            }
        }
        Self { entries }
    }

    /// Queries all configured upstreams for their allowed tools, prefixing each as `<up_id>__<tool>`.
    pub fn list_tools(&self) -> Vec<Value> {
        let mut out = Vec::new();
        for entry in self.entries.values() {
            let Ok(resp) = entry.request("tools/list", json!({})) else {
                continue;
            };
            let Some(tools) = resp
                .get("result")
                .and_then(|r| r.get("tools"))
                .and_then(Value::as_array)
            else {
                continue;
            };
            for tool in tools {
                let Some(raw_name) = tool.get("name").and_then(Value::as_str) else {
                    continue;
                };
                if !allow_matches(&entry.spec.allow, raw_name) {
                    continue;
                }
                let mut prefixed = tool.clone();
                if let Some(obj) = prefixed.as_object_mut() {
                    obj.insert(
                        String::from("name"),
                        Value::String(format!("{}__{raw_name}", entry.spec.id)),
                    );
                }
                out.push(prefixed);
            }
        }
        out
    }

    /// Attempts to route a `<up_id>__<tool>` invocation to its owning upstream.
    pub fn try_call(&self, full_name: &str, args: &Value) -> Option<Result<Value, ExertError>> {
        let (up_id, tool_name) = full_name.split_once("__")?;
        let entry = self.entries.get(up_id)?;
        if !allow_matches(&entry.spec.allow, tool_name) {
            return Some(Err(ExertError::new(
                "E_UPSTREAM_DENIED",
                Some(full_name.to_string()),
                format!("tool '{tool_name}' is not allowlisted on upstream '{up_id}'"),
            )));
        }
        let resp = match entry.request(
            "tools/call",
            json!({ "name": tool_name, "arguments": args }),
        ) {
            Ok(v) => v,
            Err(e) => return Some(Err(e)),
        };
        if let Some(err_obj) = resp.get("error") {
            let msg = err_obj
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("upstream JSON-RPC error");
            return Some(Err(ExertError::new(
                "E_UPSTREAM_RPC",
                Some(full_name.to_string()),
                msg,
            )));
        }
        Some(Ok(resp.get("result").cloned().unwrap_or_else(|| json!({}))))
    }
}
