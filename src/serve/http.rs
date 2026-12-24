//! Bounded loopback HTTP/1.1 server for MCP Streamable HTTP (`/mcp`) and Admin Workbench (`/admin/*`).

use crate::model::{Envelope, ExertError};
use crate::serve::admin_api::{ApiResp, handle_admin_request, query_param};
use crate::serve::mcp_rpc::{dispatch_rpc_as_traced, dispatch_rpc_stream_traced};
use crate::serve::session::SessionHub;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;
const MAX_CONCURRENT_CONNS: usize = 64;
const MAX_SSE_STREAMS: usize = 16;

static NEXT_SESSION_ID: AtomicU64 = AtomicU64::new(1);

/// Binds a loopback-only HTTP listener on `127.0.0.1:<port>` (defaults to `7437`).
pub fn bind_http_listener(port: Option<u16>) -> Result<(TcpListener, SocketAddr), ExertError> {
    let p = port.unwrap_or(7437);
    let listener = TcpListener::bind(("127.0.0.1", p)).map_err(|e| {
        ExertError::new(
            "E_HTTP_BIND",
            None,
            format!("failed binding 127.0.0.1:{p}: {e}"),
        )
    })?;
    let addr = listener
        .local_addr()
        .map_err(|e| ExertError::new("E_HTTP_BIND", None, format!("local_addr failed: {e}")))?;
    Ok((listener, addr))
}

struct ConnGuard {
    hub: Arc<SessionHub>,
}

impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.hub.active_conns.fetch_sub(1, Ordering::Relaxed);
    }
}

struct SseGuard<'a> {
    hub: &'a SessionHub,
}

impl Drop for SseGuard<'_> {
    fn drop(&mut self) {
        self.hub.active_sse.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Runs the bounded HTTP accept loop, rejecting connection floods with `503 Service Unavailable`.
pub fn serve_http_loop(hub: Arc<SessionHub>, listener: TcpListener) {
    for incoming in listener.incoming() {
        let Ok(mut stream) = incoming else {
            continue;
        };
        let prev = hub.active_conns.fetch_add(1, Ordering::Relaxed);
        if prev >= MAX_CONCURRENT_CONNS {
            hub.active_conns.fetch_sub(1, Ordering::Relaxed);
            let _ = write_api_resp(
                &mut stream,
                &ApiResp::err_one(503, "E_OVERLOADED", "too many concurrent HTTP connections"),
            );
            continue;
        }
        let hub_c = Arc::clone(&hub);
        let _ = thread::Builder::new()
            .name(String::from("exert-http"))
            .spawn(move || {
                let _guard = ConnGuard {
                    hub: Arc::clone(&hub_c),
                };
                handle_conn(&hub_c, stream);
            });
    }
}

fn status_reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Payload Too Large",
        422 => "Unprocessable Entity",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    }
}

fn write_api_resp(stream: &mut TcpStream, resp: &ApiResp) -> std::io::Result<()> {
    let reason = status_reason(resp.status);
    let mut head = format!(
        "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nConnection: close\r\n",
        resp.status,
        resp.content_type,
        resp.body.len()
    );
    for (k, v) in &resp.headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(resp.body.as_bytes())?;
    stream.flush()
}

enum ReadErr {
    HeadersTooLarge,
    BodyTooLarge,
    BadRequest,
    Io,
}

struct HttpReq {
    method: String,
    path: String,
    query: String,
    headers: BTreeMap<String, String>,
    body: String,
}

fn read_http_request(stream: &TcpStream) -> Result<HttpReq, ReadErr> {
    let mut reader = BufReader::new(stream);
    let mut head_bytes = 0_usize;

    let mut req_line = String::new();
    let n = (&mut reader)
        .take((MAX_HEADER_BYTES + 1) as u64)
        .read_line(&mut req_line)
        .map_err(|_| ReadErr::Io)?;
    if n == 0 {
        return Err(ReadErr::Io);
    }
    head_bytes += n;
    if head_bytes > MAX_HEADER_BYTES {
        return Err(ReadErr::HeadersTooLarge);
    }

    let mut parts = req_line.split_whitespace();
    let method = parts
        .next()
        .ok_or(ReadErr::BadRequest)?
        .to_ascii_uppercase();
    let target = parts.next().ok_or(ReadErr::BadRequest)?;
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (target.to_string(), String::new()),
    };

    let mut headers = BTreeMap::new();
    loop {
        let mut line = String::new();
        let remaining = MAX_HEADER_BYTES.saturating_sub(head_bytes) + 1;
        let read = (&mut reader)
            .take(remaining as u64)
            .read_line(&mut line)
            .map_err(|_| ReadErr::Io)?;
        if read == 0 {
            break;
        }
        head_bytes += read;
        if head_bytes > MAX_HEADER_BYTES {
            return Err(ReadErr::HeadersTooLarge);
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let content_len = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    if content_len > MAX_BODY_BYTES {
        return Err(ReadErr::BodyTooLarge);
    }

    let mut body_buf = vec![0_u8; content_len];
    if content_len > 0 {
        reader.read_exact(&mut body_buf).map_err(|_| ReadErr::Io)?;
    }

    Ok(HttpReq {
        method,
        path,
        query,
        headers,
        body: String::from_utf8_lossy(&body_buf).into_owned(),
    })
}

fn is_loopback_origin(origin: &str) -> bool {
    let low = origin.trim().to_ascii_lowercase();
    let Some(rest) = low
        .strip_prefix("http://")
        .or_else(|| low.strip_prefix("https://"))
    else {
        return false;
    };
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    let Some(port_part) = authority
        .strip_prefix("[::1]")
        .or_else(|| authority.strip_prefix("localhost"))
        .or_else(|| authority.strip_prefix("127.0.0.1"))
    else {
        return false;
    };
    if port_part.is_empty() {
        return true;
    }
    let Some(port_str) = port_part.strip_prefix(':') else {
        return false;
    };
    !port_str.is_empty()
        && port_str.bytes().all(|b| b.is_ascii_digit())
        && port_str.parse::<u16>().is_ok_and(|p| p > 0)
}

fn extract_cookie<'a>(cookie_hdr: &'a str, name: &str) -> Option<&'a str> {
    for part in cookie_hdr.split(';') {
        if let Some((k, v)) = part.trim().split_once('=')
            && k.trim() == name
        {
            return Some(v.trim());
        }
    }
    None
}

fn authenticate_req(hub: &SessionHub, headers: &BTreeMap<String, String>) -> Option<String> {
    if let Some(auth) = headers.get("authorization")
        && let Some(tok) = auth
            .strip_prefix("Bearer ")
            .or_else(|| auth.strip_prefix("bearer "))
        && let Some(actor) = hub.authenticate_bearer(tok.trim())
    {
        return Some(actor);
    }
    if let Some(cookie) = headers.get("cookie")
        && let Some(val) = extract_cookie(cookie, "exert_session")
        && let Some(actor) = hub.verify_session_cookie(val)
    {
        return Some(actor);
    }
    None
}

fn handle_conn(hub: &SessionHub, mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let req = match read_http_request(&stream) {
        Ok(r) => r,
        Err(ReadErr::HeadersTooLarge) => {
            let _ = write_api_resp(
                &mut stream,
                &ApiResp::err_one(
                    431,
                    "E_HEADER_TOO_LARGE",
                    "HTTP headers exceed 16 KiB limit",
                ),
            );
            return;
        }
        Err(ReadErr::BodyTooLarge) => {
            let _ = write_api_resp(
                &mut stream,
                &ApiResp::err_one(413, "E_BODY_TOO_LARGE", "HTTP body exceeds 8 MiB limit"),
            );
            return;
        }
        Err(ReadErr::BadRequest) => {
            let _ = write_api_resp(
                &mut stream,
                &ApiResp::err_one(400, "E_BAD_HTTP", "malformed HTTP request line"),
            );
            return;
        }
        Err(ReadErr::Io) => return,
    };

    if matches!(req.method.as_str(), "POST" | "PUT" | "DELETE")
        && let Some(origin) = req.headers.get("origin")
        && !is_loopback_origin(origin)
    {
        let _ = write_api_resp(
            &mut stream,
            &ApiResp::err_one(403, "E_ORIGIN_DENIED", "cross-origin mutation rejected"),
        );
        return;
    }

    let actor = authenticate_req(hub, &req.headers);

    if req.path == "/mcp" {
        handle_mcp_http(hub, &mut stream, &req, actor.as_deref());
        return;
    }

    if req.method == "GET" && req.path == "/admin/sse" {
        handle_admin_sse(hub, &mut stream, &req, actor.as_deref());
        return;
    }

    let csrf_hdr = req.headers.get("x-exert-csrf").map(String::as_str);
    let resp = handle_admin_request(
        hub,
        &req.method,
        &req.path,
        &req.query,
        actor.as_deref(),
        csrf_hdr,
        &req.body,
    );
    let _ = write_api_resp(&mut stream, &resp);
}

fn handle_mcp_http(hub: &SessionHub, stream: &mut TcpStream, req: &HttpReq, actor: Option<&str>) {
    let has_auth_header = req
        .headers
        .get("authorization")
        .is_some_and(|v| !v.trim().is_empty());
    if (hub.auth_enabled() || has_auth_header) && actor.is_none() {
        let _ = write_api_resp(
            stream,
            &ApiResp::err_one(401, "E_UNAUTHENTICATED", "authentication required for /mcp"),
        );
        return;
    }

    match req.method.as_str() {
        "POST" => {
            if !hub.allows_actor(actor, "mcp:rpc") {
                let _ = write_api_resp(
                    stream,
                    &ApiResp::err_one(403, "E_FORBIDDEN", "requires mcp:rpc"),
                );
                return;
            }
            let msg: Value = match serde_json::from_str(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    let _ = write_api_resp(
                        stream,
                        &ApiResp::err_one(400, "E_BAD_JSON", format!("invalid JSON-RPC body: {e}")),
                    );
                    return;
                }
            };
            if let Some(req_sid) = req.headers.get("mcp-session-id")
                && hub.is_mcp_session_closed(req_sid)
            {
                let _ = write_api_resp(
                    stream,
                    &ApiResp::err_one(404, "E_SESSION_CLOSED", "MCP session has been terminated"),
                );
                return;
            }
            let sess_id = req
                .headers
                .get("mcp-session-id")
                .cloned()
                .unwrap_or_else(|| {
                    format!("mcp-{}", NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed))
                });
            let wants_sse = req
                .headers
                .get("accept")
                .is_some_and(|a| a.contains("text/event-stream"));
            let traceparent = req.headers.get("traceparent").map(String::as_str);
            if wants_sse && msg.get("id").is_some() {
                let mut sse_started = false;
                let mut write_err = false;
                let mut emit_sse = |notif: Value| {
                    if write_err {
                        return;
                    }
                    if !sse_started {
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nMcp-Session-Id: {sess_id}\r\nConnection: close\r\n\r\n"
                        );
                        if stream.write_all(hdr.as_bytes()).is_err() || stream.flush().is_err() {
                            write_err = true;
                            return;
                        }
                        sse_started = true;
                    }
                    let chunk = format!(
                        "event: message\ndata: {}\n\n",
                        serde_json::to_string(&notif).unwrap_or_default()
                    );
                    if stream.write_all(chunk.as_bytes()).is_err() || stream.flush().is_err() {
                        write_err = true;
                    }
                };
                let outcome = dispatch_rpc_stream_traced(
                    hub,
                    &sess_id,
                    actor,
                    traceparent,
                    &msg,
                    &mut emit_sse,
                );
                for n in outcome.notifications {
                    emit_sse(n);
                }
                if let Some(response) = outcome.response {
                    emit_sse(response);
                } else if !sse_started {
                    let mut resp = ApiResp::json(202, &json!({}));
                    resp.body.clear();
                    resp.headers.push((String::from("Mcp-Session-Id"), sess_id));
                    let _ = write_api_resp(stream, &resp);
                }
                return;
            }

            let outcome = dispatch_rpc_as_traced(hub, &sess_id, actor, traceparent, &msg);
            let Some(response) = outcome.response else {
                let mut resp = ApiResp::json(202, &json!({}));
                resp.body.clear();
                resp.headers.push((String::from("Mcp-Session-Id"), sess_id));
                let _ = write_api_resp(stream, &resp);
                return;
            };
            let mut resp = ApiResp::json(200, &response);
            resp.headers.push((String::from("Mcp-Session-Id"), sess_id));
            let _ = write_api_resp(stream, &resp);
        }
        "GET" => {
            if !hub.allows_actor(actor, "mcp:sse") {
                let _ = write_api_resp(
                    stream,
                    &ApiResp::err_one(403, "E_FORBIDDEN", "requires mcp:sse"),
                );
                return;
            }
            let wants_sse = req
                .headers
                .get("accept")
                .is_some_and(|a| a.contains("text/event-stream"));
            if !wants_sse {
                let _ = write_api_resp(
                    stream,
                    &ApiResp::err_one(
                        405,
                        "E_METHOD_NOT_ALLOWED",
                        "GET /mcp requires Accept: text/event-stream",
                    ),
                );
                return;
            }
            handle_mcp_sse(hub, stream, req);
        }
        "DELETE" => {
            if !hub.allows_actor(actor, "mcp:session") {
                let _ = write_api_resp(
                    stream,
                    &ApiResp::err_one(403, "E_FORBIDDEN", "requires mcp:session"),
                );
                return;
            }
            if let Some(sid) = req.headers.get("mcp-session-id") {
                hub.close_mcp_session(sid);
            }
            let _ = write_api_resp(stream, &ApiResp::ok(json!({ "closed": true })));
        }
        _ => {
            let _ = write_api_resp(
                stream,
                &ApiResp::err_one(405, "E_METHOD_NOT_ALLOWED", "unsupported /mcp method"),
            );
        }
    }
}

fn handle_mcp_sse(hub: &SessionHub, stream: &mut TcpStream, req: &HttpReq) {
    let sess_id = req.headers.get("mcp-session-id").cloned();
    if let Some(ref sid) = sess_id
        && hub.is_mcp_session_closed(sid)
    {
        let _ = write_api_resp(
            stream,
            &ApiResp::err_one(404, "E_SESSION_CLOSED", "MCP session has been terminated"),
        );
        return;
    }

    let prev = hub.active_sse.fetch_add(1, Ordering::Relaxed);
    if prev >= MAX_SSE_STREAMS {
        hub.active_sse.fetch_sub(1, Ordering::Relaxed);
        let _ = write_api_resp(
            stream,
            &ApiResp::err_one(503, "E_SSE_LIMIT", "maximum concurrent SSE streams reached"),
        );
        return;
    }
    let _guard = SseGuard { hub };

    let mut header = String::from(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\n",
    );
    if let Some(ref sid) = sess_id {
        header.push_str(&format!("Mcp-Session-Id: {sid}\r\n"));
    }
    header.push_str("Connection: close\r\n\r\n");
    if stream.write_all(header.as_bytes()).is_err() || stream.flush().is_err() {
        return;
    }

    let after_id = req
        .headers
        .get("last-event-id")
        .and_then(|s| s.parse::<u64>().ok());
    let oneshot = query_param(&req.query, "oneshot").is_some_and(|v| v == "1" || v == "true");

    let (mut cursor_id, replayed) = hub.open_sse_stream(after_id);
    if replayed.is_empty() {
        if !oneshot
            && (write!(stream, "id: {cursor_id}\nretry: 1000\ndata:\n\n").is_err()
                || stream.flush().is_err())
        {
            return;
        }
    } else {
        for (eid, payload) in replayed {
            cursor_id = cursor_id.max(eid);
            if write!(stream, "id: {eid}\nevent: message\ndata: {payload}\n\n").is_err() {
                return;
            }
        }
        if stream.flush().is_err() {
            return;
        }
    }

    if oneshot {
        return;
    }

    let mut last_keepalive = std::time::Instant::now();
    loop {
        if sess_id
            .as_deref()
            .is_some_and(|sid| hub.is_mcp_session_closed(sid))
        {
            return;
        }
        let events = hub.replay_sse_since(cursor_id);
        let mut wrote_event = false;
        for (eid, payload) in events {
            cursor_id = cursor_id.max(eid);
            if write!(stream, "id: {eid}\nevent: message\ndata: {payload}\n\n").is_err() {
                return;
            }
            wrote_event = true;
        }
        if wrote_event {
            last_keepalive = std::time::Instant::now();
            if stream.flush().is_err() {
                return;
            }
        } else if last_keepalive.elapsed() >= Duration::from_secs(5) {
            last_keepalive = std::time::Instant::now();
            if stream.write_all(b": keepalive\n\n").is_err() || stream.flush().is_err() {
                return;
            }
        }
        hub.wait_sse_events(cursor_id, sess_id.as_deref(), Duration::from_millis(500));
    }
}

fn handle_admin_sse(hub: &SessionHub, stream: &mut TcpStream, req: &HttpReq, actor: Option<&str>) {
    if hub.auth_enabled() && actor.is_none() {
        let _ = write_api_resp(
            stream,
            &ApiResp::err_one(401, "E_UNAUTHENTICATED", "authentication required"),
        );
        return;
    }
    if !hub.allows_actor(actor, "admin:read") {
        let _ = write_api_resp(
            stream,
            &ApiResp::err_one(403, "E_FORBIDDEN", "requires admin:read"),
        );
        return;
    }

    let prev = hub.active_sse.fetch_add(1, Ordering::Relaxed);
    if prev >= MAX_SSE_STREAMS {
        hub.active_sse.fetch_sub(1, Ordering::Relaxed);
        let _ = write_api_resp(
            stream,
            &ApiResp::err_one(503, "E_SSE_LIMIT", "maximum concurrent SSE streams reached"),
        );
        return;
    }
    let _guard = SseGuard { hub };

    let header = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n";
    if stream.write_all(header.as_bytes()).is_err() || stream.flush().is_err() {
        return;
    }

    let mut last_seq = query_param(&req.query, "after_seq")
        .or_else(|| req.headers.get("last-event-id").cloned())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or_else(|| hub.otel.stats().last_seq);
    let mut last_run_seq = query_param(&req.query, "after_run_seq")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or_else(|| hub.latest_run_seq());
    let mut last_fp = hub.canon_snapshot().fingerprint;

    let oneshot = query_param(&req.query, "oneshot").is_some_and(|v| v == "1" || v == "true");
    if !oneshot && (stream.write_all(b"retry: 1000\n: ok\n\n").is_err() || stream.flush().is_err())
    {
        return;
    }

    let started = std::time::Instant::now();
    let mut last_keepalive = started;
    let max_window = Duration::from_secs(60);

    loop {
        let mut wrote_event = false;
        let signals = hub.otel.signals_since(last_seq);
        for sig in signals {
            let seq = match &sig {
                crate::otel::OtelSignal::Span(s) => s.seq,
                crate::otel::OtelSignal::Log(l) => l.seq,
                crate::otel::OtelSignal::Metric(m) => m.seq,
            };
            last_seq = last_seq.max(seq);
            let data = serde_json::to_string(&sig).unwrap_or_default();
            if write!(stream, "id: {seq}\nevent: otel\ndata: {data}\n\n").is_err() {
                return;
            }
            wrote_event = true;
        }
        let run_events = hub.run_events_since(last_run_seq);
        for (rseq, data) in run_events {
            last_run_seq = last_run_seq.max(rseq);
            if write!(stream, "event: run\ndata: {data}\n\n").is_err() {
                return;
            }
            wrote_event = true;
        }
        let curr_fp = hub.canon_snapshot().fingerprint;
        if curr_fp != last_fp {
            last_fp = curr_fp.clone();
            let ev = json!({ "fingerprint": curr_fp });
            if write!(stream, "event: canon\ndata: {ev}\n\n").is_err() {
                return;
            }
            wrote_event = true;
        }
        if wrote_event {
            last_keepalive = std::time::Instant::now();
        } else if last_keepalive.elapsed() >= Duration::from_millis(2500) {
            last_keepalive = std::time::Instant::now();
            if write!(stream, ": keepalive\n\n").is_err() {
                return;
            }
        }
        if stream.flush().is_err() {
            return;
        }
        if oneshot || started.elapsed() >= max_window {
            break;
        }
        hub.wait_run_events(last_run_seq, Duration::from_millis(250));
    }

    let _ = Envelope::ok(json!(true));
}
