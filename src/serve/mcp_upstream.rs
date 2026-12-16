//! Persistent stdio MCP upstream proxy pool for `"kind": "upstream"` records.

use crate::canon::Canon;
use crate::model::{ExertError, Record};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;

/// Returns `true` if `tool_name` matches any pattern in `allow` (`*`, `prefix*`, or exact).
#[doc(hidden)]
pub fn allow_matches(allow: &[String], tool_name: &str) -> bool {
    allow.iter().any(|pat| {
        if pat == "*" {
            true
        } else if let Some(prefix) = pat.strip_suffix('*') {
            tool_name.starts_with(prefix)
        } else {
            pat == tool_name
        }
    })
}

struct LiveChild {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl LiveChild {
    fn send_rpc(&mut self, method: &str, params: Value) -> Result<Value, ExertError> {
        let id = self.next_id;
        self.next_id += 1;
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });
        let line = serde_json::to_string(&req)
            .map_err(|e| ExertError::new("E_UPSTREAM_SER", None, e.to_string()))?;
        writeln!(self.stdin, "{line}")
            .and_then(|()| self.stdin.flush())
            .map_err(|e| ExertError::new("E_UPSTREAM_IO", None, e.to_string()))?;

        let mut buf = String::new();
        loop {
            buf.clear();
            let n = self
                .stdout
                .read_line(&mut buf)
                .map_err(|e| ExertError::new("E_UPSTREAM_IO", None, e.to_string()))?;
            if n == 0 {
                return Err(ExertError::new(
                    "E_UPSTREAM_EOF",
                    None,
                    "upstream MCP server closed stdout",
                ));
            }
            let Ok(msg) = serde_json::from_str::<Value>(buf.trim()) else {
                continue;
            };
            if msg.get("id").and_then(Value::as_u64) == Some(id) {
                return Ok(msg);
            }
        }
    }

    fn send_notif(&mut self, method: &str) -> Result<(), ExertError> {
        let req = json!({ "jsonrpc": "2.0", "method": method });
        let line = serde_json::to_string(&req)
            .map_err(|e| ExertError::new("E_UPSTREAM_SER", None, e.to_string()))?;
        writeln!(self.stdin, "{line}")
            .and_then(|()| self.stdin.flush())
            .map_err(|e| ExertError::new("E_UPSTREAM_IO", None, e.to_string()))
    }
}

impl Drop for LiveChild {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct UpstreamEntry {
    id: String,
    cmd: Vec<String>,
    allow: Vec<String>,
    live: Mutex<Option<LiveChild>>,
}

impl UpstreamEntry {
    fn with_live<T, F>(&self, f: F) -> Result<T, ExertError>
    where
        F: FnOnce(&mut LiveChild) -> Result<T, ExertError>,
    {
        let mut guard = self.live.lock().expect("upstream lock");
        if guard.is_none() {
            let Some((bin, args)) = self.cmd.split_first() else {
                return Err(ExertError::new(
                    "E_UPSTREAM_CMD",
                    Some(self.id.clone()),
                    "upstream cmd must be non-empty",
                ));
            };
            let mut child = Command::new(bin)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| {
                    ExertError::new(
                        "E_UPSTREAM_SPAWN",
                        Some(self.id.clone()),
                        format!("failed to spawn upstream '{bin}': {e}"),
                    )
                })?;
            let stdin = child.stdin.take().ok_or_else(|| {
                ExertError::new(
                    "E_UPSTREAM_IO",
                    Some(self.id.clone()),
                    "missing child stdin",
                )
            })?;
            let stdout = child.stdout.take().ok_or_else(|| {
                ExertError::new(
                    "E_UPSTREAM_IO",
                    Some(self.id.clone()),
                    "missing child stdout",
                )
            })?;
            let mut live = LiveChild {
                child,
                stdin,
                stdout: BufReader::new(stdout),
                next_id: 1,
            };
            let _ = live.send_rpc(
                "initialize",
                json!({
                    "protocolVersion": "2025-11-25",
                    "capabilities": {},
                    "clientInfo": { "name": "exert-proxy", "version": env!("CARGO_PKG_VERSION") }
                }),
            )?;
            let _ = live.send_notif("notifications/initialized");
            *guard = Some(live);
        }

        let res = f(guard.as_mut().expect("initialized"));
        if res.is_err() {
            *guard = None;
        }
        res
    }

    fn list_tools(&self) -> Vec<Value> {
        let Ok(resp) = self.with_live(|live| live.send_rpc("tools/list", json!({}))) else {
            return Vec::new();
        };
        let Some(arr) = resp
            .get("result")
            .and_then(|r| r.get("tools"))
            .and_then(Value::as_array)
        else {
            return Vec::new();
        };

        let mut out = Vec::new();
        for tool in arr {
            let Some(name) = tool.get("name").and_then(Value::as_str) else {
                continue;
            };
            if !allow_matches(&self.allow, name) {
                continue;
            }
            let mut proxied = tool.clone();
            if let Some(obj) = proxied.as_object_mut() {
                obj.insert(
                    String::from("name"),
                    Value::String(format!("{}__{name}", self.id)),
                );
            }
            out.push(proxied);
        }
        out
    }

    fn call_tool(&self, tool_name: &str, args: &Value) -> Result<Value, ExertError> {
        if !allow_matches(&self.allow, tool_name) {
            return Err(ExertError::new(
                "E_UPSTREAM_DENIED",
                Some(self.id.clone()),
                format!(
                    "tool '{tool_name}' is not allowed by upstream '{}'",
                    self.id
                ),
            ));
        }
        let resp = self.with_live(|live| {
            live.send_rpc(
                "tools/call",
                json!({ "name": tool_name, "arguments": args }),
            )
        })?;
        if let Some(result) = resp.get("result") {
            return Ok(result.clone());
        }
        let msg = resp
            .get("error")
            .and_then(|e| e.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("upstream tool call failed");
        Err(ExertError::new(
            "E_UPSTREAM_ERR",
            Some(self.id.clone()),
            msg,
        ))
    }
}

/// Pool of active stdio MCP upstreams declared in the loaded [`Canon`].
#[derive(Default)]
pub struct UpstreamPool {
    entries: BTreeMap<String, UpstreamEntry>,
}

impl UpstreamPool {
    /// Builds an [`UpstreamPool`] from all active `"kind": "upstream"` records in `canon`.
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
                        id: id.clone(),
                        cmd: cmd.clone(),
                        allow: allow.clone(),
                        live: Mutex::new(None),
                    },
                );
            }
        }
        Self { entries }
    }

    /// Collects all allowlisted tools across configured upstreams, namespaced as `<id>__<tool>`.
    pub fn list_tools(&self) -> Vec<Value> {
        let mut out = Vec::new();
        for entry in self.entries.values() {
            out.extend(entry.list_tools());
        }
        out
    }

    /// Proxies a `<upstream_id>__<tool_name>` call if it matches an active upstream.
    pub fn try_call(&self, full_name: &str, args: &Value) -> Option<Result<Value, ExertError>> {
        let (up_id, tool_name) = full_name.split_once("__")?;
        let entry = self.entries.get(up_id)?;
        Some(entry.call_tool(tool_name, args))
    }
}
