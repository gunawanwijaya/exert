//! Zero-dependency Streamable HTTP (`POST/GET/DELETE /mcp`) + authenticated `/admin/*` workbench router.

use crate::serve::admin_api;
use crate::serve::mcp_rpc::dispatch_rpc;
use crate::serve::session::SessionHub;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;

const PLACEHOLDER_UI: &str = "<!doctype html><meta charset=\"utf-8\"><title>exert</title><h1>exert MCP Workbench</h1><p>UI bundle builds via x03.size.</p>";

pub(crate) struct HttpRequest {
    pub method: String,
    pub path: String,
    pub query: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            out.push(val);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl HttpRequest {
    /// Extracts a URL-decoded query parameter value (e.g. `?dir=src/serve`).
    pub(crate) fn query_param(&self, key: &str) -> Option<String> {
        if self.query.is_empty() {
            return None;
        }
        for pair in self.query.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            if percent_decode(k) == key {
                return Some(percent_decode(v));
            }
        }
        None
    }

    /// Extracts a named cookie value from the `Cookie` header.
    pub(crate) fn cookie(&self, name: &str) -> Option<&str> {
        let raw = self.headers.get("cookie")?;
        for part in raw.split(';') {
            if let Some((k, v)) = part.trim().split_once('=')
                && k.trim() == name
                && !v.trim().is_empty()
            {
                return Some(v.trim());
            }
        }
        None
    }

    /// Extracts a bearer token from `Authorization: Bearer <token>`.
    pub(crate) fn bearer_token(&self) -> Option<&str> {
        let raw = self.headers.get("authorization")?;
        let tok = raw
            .strip_prefix("Bearer ")
            .or_else(|| raw.strip_prefix("bearer "))?
            .trim();
        if tok.is_empty() { None } else { Some(tok) }
    }
}

fn read_http_request(stream: &mut TcpStream) -> Option<HttpRequest> {
    let mut reader = BufReader::new(stream);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).ok()? == 0 {
        return None;
    }
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?;
    let (raw_path, raw_query) = target.split_once('?').unwrap_or((target, ""));
    let path = raw_path.to_string();
    let query = raw_query.to_string();

    let mut headers = BTreeMap::new();
    let mut content_len = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            if key == "content-length" {
                content_len = val.parse().unwrap_or(0);
            }
            headers.insert(key, val);
        }
    }

    let mut body = vec![0u8; content_len.min(8 * 1024 * 1024)];
    if !body.is_empty() {
        reader.read_exact(&mut body).ok()?;
    }

    Some(HttpRequest {
        method,
        path,
        query,
        headers,
        body,
    })
}

pub(crate) fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    extra_headers: &[(&str, &str)],
    body: &[u8],
) {
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in extra_headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

struct HttpSpanGuard<'a> {
    hub: &'a SessionHub,
    span_name: &'static str,
    metric_name: &'static str,
    path: String,
    start_ns: u64,
    t0: std::time::Instant,
}

impl<'a> HttpSpanGuard<'a> {
    fn enter(hub: &'a SessionHub, req: &HttpRequest) -> Option<Self> {
        let p = req.path.as_str();
        if p == "/admin/sse" || p == "/admin/rum" || p == "/admin/telemetry/buffer" {
            return None;
        }
        let (span_name, metric_name) = if p == "/mcp" {
            ("http.mcp", "exert.mcp.ms")
        } else if p.starts_with("/admin/") {
            ("http.admin", "exert.admin.ms")
        } else {
            return None;
        };
        Some(Self {
            hub,
            span_name,
            metric_name,
            path: req.path.clone(),
            start_ns: crate::telemetry::now_ns(),
            t0: std::time::Instant::now(),
        })
    }
}

impl Drop for HttpSpanGuard<'_> {
    fn drop(&mut self) {
        let end_ns = crate::telemetry::now_ns();
        let ms = self.t0.elapsed().as_secs_f64() * 1000.0;
        self.hub
            .telemetry
            .record_metric(crate::telemetry::MetricPoint {
                ts_ns: end_ns,
                name: self.metric_name,
                value: ms,
                attrs: vec![(
                    "http.route",
                    crate::telemetry::AttrVal::Owned(self.path.clone()),
                )],
            });
        self.hub.telemetry.emit_span(crate::telemetry::SpanData {
            trace_id: crate::telemetry::next_trace_id(),
            span_id: crate::telemetry::next_span_id(),
            parent_span_id: None,
            name: self.span_name,
            start_ns: self.start_ns,
            end_ns,
            ok: true,
            attrs: vec![(
                "http.route",
                crate::telemetry::AttrVal::Owned(self.path.clone()),
            )],
        });
    }
}

fn handle_client(hub: &SessionHub, mut stream: TcpStream) {
    let Some(req) = read_http_request(&mut stream) else {
        return;
    };

    let _telemetry_guard = HttpSpanGuard::enter(hub, &req);
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/admin") | ("GET", "/") | ("GET", "/index.html") => {
            let disk_html = std::env::var("EXERT_UI_FILE")
                .ok()
                .and_then(|p| fs::read(p).ok())
                .or_else(|| fs::read("admin.min.html").ok())
                .or_else(|| fs::read("web/node_modules/.cache/exert/bundle/admin.min.html").ok());
            if let Some(body) = disk_html {
                write_response(
                    &mut stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    &[],
                    &body,
                );
            } else {
                write_response(
                    &mut stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    &[],
                    PLACEHOLDER_UI.as_bytes(),
                );
            }
        }
        (_, p) if p.starts_with("/admin/") => {
            admin_api::dispatch_admin(hub, &req, &mut stream);
        }
        ("GET", "/api/canon") => admin_api::handle_get_canon(hub, &req, &mut stream),
        ("POST", "/api/save") => admin_api::handle_save(hub, &req, &mut stream),
        ("POST", "/mcp") => {
            if !admin_api::authorize_mcp(hub, &req, &mut stream, "mcp:rpc") {
                return;
            }
            let Ok(msg) = serde_json::from_slice::<Value>(&req.body) else {
                write_response(
                    &mut stream,
                    "400 Bad Request",
                    "application/json",
                    &[],
                    br#"{"jsonrpc":"2.0","error":{"code":-32700,"message":"parse error"}}"#,
                );
                return;
            };
            let is_init = msg.get("method").and_then(Value::as_str) == Some("initialize");
            let session_id = req
                .headers
                .get("mcp-session-id")
                .cloned()
                .unwrap_or_else(|| {
                    if is_init {
                        hub.create_session()
                    } else {
                        String::from("default")
                    }
                });

            let outcome = dispatch_rpc(hub, &session_id, &msg);
            let wants_sse = req
                .headers
                .get("accept")
                .is_some_and(|a| a.contains("text/event-stream"))
                && !outcome.notifications.is_empty();

            if outcome.response.is_none() {
                write_response(
                    &mut stream,
                    "202 Accepted",
                    "application/json",
                    &[("Mcp-Session-Id", &session_id)],
                    b"",
                );
                return;
            }

            if wants_sse {
                let mut sse = String::new();
                for n in outcome.notifications {
                    let eid = hub.push_event(n.clone());
                    sse.push_str(&format!(
                        "id: {eid}\ndata: {}\n\n",
                        serde_json::to_string(&n).unwrap_or_default()
                    ));
                }
                if let Some(resp) = outcome.response {
                    sse.push_str(&format!(
                        "data: {}\n\n",
                        serde_json::to_string(&resp).unwrap_or_default()
                    ));
                }
                write_response(
                    &mut stream,
                    "200 OK",
                    "text/event-stream",
                    &[
                        ("Mcp-Session-Id", &session_id),
                        ("Cache-Control", "no-store"),
                    ],
                    sse.as_bytes(),
                );
            } else {
                let body = serde_json::to_vec(&outcome.response.unwrap_or(Value::Null))
                    .unwrap_or_default();
                write_response(
                    &mut stream,
                    "200 OK",
                    "application/json",
                    &[("Mcp-Session-Id", &session_id)],
                    &body,
                );
            }
        }
        ("GET", "/mcp") => {
            if !admin_api::authorize_mcp(hub, &req, &mut stream, "mcp:sse") {
                return;
            }
            let accepts_sse = req
                .headers
                .get("accept")
                .is_some_and(|a| a.contains("text/event-stream"));
            if !accepts_sse {
                write_response(
                    &mut stream,
                    "405 Method Not Allowed",
                    "text/plain",
                    &[],
                    b"Accept: text/event-stream required",
                );
                return;
            }
            let after_id = req
                .headers
                .get("last-event-id")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let mut sse = String::from(": connected\n\n");
            for ev in hub.events_after(after_id) {
                sse.push_str(&format!(
                    "id: {}\ndata: {}\n\n",
                    ev.id,
                    serde_json::to_string(&ev.payload).unwrap_or_default()
                ));
            }
            write_response(
                &mut stream,
                "200 OK",
                "text/event-stream",
                &[("Cache-Control", "no-store")],
                sse.as_bytes(),
            );
        }
        ("DELETE", "/mcp") => {
            if !admin_api::authorize_mcp(hub, &req, &mut stream, "mcp:session") {
                return;
            }
            if let Some(sid) = req.headers.get("mcp-session-id") {
                hub.remove_session(sid);
            }
            write_response(&mut stream, "200 OK", "application/json", &[], b"{}");
        }
        _ => write_response(
            &mut stream,
            "404 Not Found",
            "text/plain",
            &[],
            b"not found",
        ),
    }
}

/// Binds an HTTP listener on `127.0.0.1:<port>` (or walks `4200..=4299` when `port` is `None`).
pub fn bind_http_listener(port: Option<u16>) -> Result<(TcpListener, SocketAddr), String> {
    if let Some(p) = port {
        let listener = TcpListener::bind(("127.0.0.1", p))
            .map_err(|e| format!("failed to bind 127.0.0.1:{p}: {e}"))?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        return Ok((listener, addr));
    }
    for p in 4200..=4299 {
        if let Ok(listener) = TcpListener::bind(("127.0.0.1", p))
            && let Ok(addr) = listener.local_addr()
        {
            return Ok((listener, addr));
        }
    }
    Err(String::from("no available port in 127.0.0.1:4200..=4299"))
}

/// Serves incoming HTTP connections on `listener` until the listener closes.
pub fn serve_http_loop(hub: Arc<SessionHub>, listener: TcpListener) {
    for stream in listener.incoming().flatten() {
        let h = Arc::clone(&hub);
        thread::spawn(move || handle_client(&h, stream));
    }
}
