use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::time::{Duration, Instant};

use serde::Serialize;

use super::{
    AttrVal, LogData, LogProcessor, MetricPoint, MetricProcessor, SpanData, SpanProcessor,
    hex_encode,
};

/// Live health and drop counters for the remote OTLP/HTTP exporter.
#[derive(Clone, Debug, Serialize)]
pub struct OtlpStatus {
    pub configured: bool,
    pub remote_ok: bool,
    pub dropped: u64,
}

impl OtlpStatus {
    pub fn disabled() -> Self {
        Self {
            configured: false,
            remote_ok: false,
            dropped: 0,
        }
    }
}

enum Msg {
    Span(SpanData),
    Log(LogData),
    Metric(MetricPoint),
    Flush(mpsc::Sender<()>),
}

struct SharedState {
    remote_ok: AtomicBool,
    dropped: AtomicU64,
}

/// Background-thread OTLP/HTTP JSON exporter with bounded queueing and backoff.
pub struct OtlpHttpExporter {
    tx: SyncSender<Msg>,
    state: Arc<SharedState>,
}

impl OtlpHttpExporter {
    /// Parse `http://host:port[/prefix]` and spawn a single background batch worker.
    /// Returns `None` if the URL scheme is unsupported (e.g. non-HTTP).
    pub fn start(endpoint: &str, service_name: String) -> Option<Self> {
        let (addr, base_path) = parse_http_endpoint(endpoint)?;
        let (tx, rx) = mpsc::sync_channel::<Msg>(64);
        let state = Arc::new(SharedState {
            remote_ok: AtomicBool::new(false),
            dropped: AtomicU64::new(0),
        });
        let st = state.clone();

        let _ = std::thread::Builder::new()
            .name("exert-otlp".into())
            .spawn(move || {
                let mut spans = Vec::new();
                let mut logs = Vec::new();
                let mut metrics = Vec::new();
                let mut backoff = Duration::from_secs(2);
                let mut next_retry = Instant::now();
                let flush_every = Duration::from_secs(5);
                let mut last_flush = Instant::now();

                loop {
                    let wait = flush_every.saturating_sub(last_flush.elapsed());
                    let force_ack = match rx.recv_timeout(wait) {
                        Ok(Msg::Span(s)) => {
                            spans.push(s);
                            None
                        }
                        Ok(Msg::Log(l)) => {
                            logs.push(l);
                            None
                        }
                        Ok(Msg::Metric(m)) => {
                            metrics.push(m);
                            None
                        }
                        Ok(Msg::Flush(ack)) => Some(ack),
                        Err(RecvTimeoutError::Timeout) => None,
                        Err(RecvTimeoutError::Disconnected) => break,
                    };

                    let should_flush = force_ack.is_some()
                        || last_flush.elapsed() >= flush_every
                        || spans.len() + logs.len() + metrics.len() >= 32;

                    if should_flush {
                        let has_data = !spans.is_empty() || !logs.is_empty() || !metrics.is_empty();
                        if has_data && (force_ack.is_some() || Instant::now() >= next_retry) {
                            let mut ok = true;
                            if !spans.is_empty() {
                                let body = encode_spans(&service_name, &spans);
                                ok &= post_otlp(&addr, &format!("{base_path}/v1/traces"), &body);
                                spans.clear();
                            }
                            if !logs.is_empty() {
                                let body = encode_logs(&service_name, &logs);
                                ok &= post_otlp(&addr, &format!("{base_path}/v1/logs"), &body);
                                logs.clear();
                            }
                            if !metrics.is_empty() {
                                let body = encode_metrics(&service_name, &metrics);
                                ok &= post_otlp(&addr, &format!("{base_path}/v1/metrics"), &body);
                                metrics.clear();
                            }
                            st.remote_ok.store(ok, Ordering::Relaxed);
                            if ok {
                                backoff = Duration::from_secs(2);
                                next_retry = Instant::now();
                            } else {
                                st.dropped.fetch_add(1, Ordering::Relaxed);
                                next_retry = Instant::now() + backoff;
                                backoff = (backoff * 2).min(Duration::from_secs(60));
                            }
                        } else if has_data {
                            spans.clear();
                            logs.clear();
                            metrics.clear();
                            st.dropped.fetch_add(1, Ordering::Relaxed);
                        }
                        last_flush = Instant::now();
                        if let Some(ack) = force_ack {
                            let _ = ack.send(());
                        }
                    }
                }
            });

        Some(Self { tx, state })
    }

    pub fn status(&self) -> OtlpStatus {
        OtlpStatus {
            configured: true,
            remote_ok: self.state.remote_ok.load(Ordering::Relaxed),
            dropped: self.state.dropped.load(Ordering::Relaxed),
        }
    }

    fn enqueue(&self, msg: Msg) {
        if self.tx.try_send(msg).is_err() {
            self.state.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn force_flush(&self) {
        let (ack_tx, ack_rx) = mpsc::channel();
        if self.tx.send(Msg::Flush(ack_tx)).is_ok() {
            let _ = ack_rx.recv_timeout(Duration::from_secs(3));
        }
    }
}

impl SpanProcessor for OtlpHttpExporter {
    fn on_end(&self, span: &SpanData) {
        self.enqueue(Msg::Span(span.clone()));
    }

    fn force_flush(&self) {
        OtlpHttpExporter::force_flush(self);
    }
}

impl LogProcessor for OtlpHttpExporter {
    fn emit(&self, record: &LogData) {
        self.enqueue(Msg::Log(record.clone()));
    }
}

impl MetricProcessor for OtlpHttpExporter {
    fn record(&self, point: &MetricPoint) {
        self.enqueue(Msg::Metric(point.clone()));
    }
}

fn parse_http_endpoint(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("http://")?;
    let (host_port, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].trim_end_matches('/')),
        None => (rest, ""),
    };
    if host_port.is_empty() {
        return None;
    }
    let addr = if host_port.contains(':') {
        host_port.to_string()
    } else {
        format!("{host_port}:4318")
    };
    Some((addr, path.to_string()))
}

fn post_otlp(addr: &str, path: &str, body: &str) -> bool {
    let Ok(mut stream) = TcpStream::connect(addr) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut head = [0u8; 64];
    let Ok(n) = stream.read(&mut head) else {
        return false;
    };
    let status_line = std::str::from_utf8(&head[..n]).unwrap_or("");
    status_line.contains(" 200") || status_line.contains(" 202") || status_line.contains(" 204")
}

fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_attrs(out: &mut String, attrs: &[(&'static str, AttrVal)]) {
    out.push('[');
    for (i, (k, v)) in attrs.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"key\":");
        push_json_str(out, k);
        out.push_str(",\"value\":{");
        match v {
            AttrVal::Str(s) => {
                out.push_str("\"stringValue\":");
                push_json_str(out, s);
            }
            AttrVal::Owned(s) => {
                out.push_str("\"stringValue\":");
                push_json_str(out, s);
            }
            AttrVal::Int(n) => {
                let _ = write!(out, "\"intValue\":\"{n}\"");
            }
            AttrVal::Float(f) => {
                let _ = write!(out, "\"doubleValue\":{f}");
            }
            AttrVal::Bool(b) => {
                let _ = write!(out, "\"boolValue\":{b}");
            }
        }
        out.push_str("}}");
    }
    out.push(']');
}

fn write_envelope_head(
    out: &mut String,
    root_key: &str,
    scope_key: &str,
    items_key: &str,
    svc: &str,
) {
    let _ = write!(
        out,
        "{{\"{root_key}\":[{{\"resource\":{{\"attributes\":[{{\"key\":\"service.name\",\"value\":{{\"stringValue\":"
    );
    push_json_str(out, svc);
    let _ = write!(
        out,
        "}}}}]}},\"{scope_key}\":[{{\"scope\":{{\"name\":\"exert\"}},\"{items_key}\":["
    );
}

fn encode_spans(service_name: &str, spans: &[SpanData]) -> String {
    let mut out = String::with_capacity(spans.len() * 192 + 128);
    write_envelope_head(
        &mut out,
        "resourceSpans",
        "scopeSpans",
        "spans",
        service_name,
    );
    for (i, s) in spans.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "{{\"traceId\":\"{}\",\"spanId\":\"{}\",",
            hex_encode(&s.trace_id),
            hex_encode(&s.span_id)
        );
        if let Some(pid) = s.parent_span_id {
            let _ = write!(out, "\"parentSpanId\":\"{}\",", hex_encode(&pid));
        }
        out.push_str("\"name\":");
        push_json_str(&mut out, s.name);
        let _ = write!(
            out,
            ",\"kind\":2,\"startTimeUnixNano\":\"{}\",\"endTimeUnixNano\":\"{}\",\"attributes\":",
            s.start_ns, s.end_ns
        );
        write_attrs(&mut out, &s.attrs);
        let code = if s.ok { 1 } else { 2 };
        let _ = write!(out, ",\"status\":{{\"code\":{code}}}}}");
    }
    out.push_str("]}]}]}");
    out
}

fn encode_logs(service_name: &str, logs: &[LogData]) -> String {
    let mut out = String::with_capacity(logs.len() * 160 + 128);
    write_envelope_head(
        &mut out,
        "resourceLogs",
        "scopeLogs",
        "logRecords",
        service_name,
    );
    for (i, l) in logs.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "{{\"timeUnixNano\":\"{}\",\"severityNumber\":{},\"body\":{{\"stringValue\":",
            l.ts_ns, l.severity
        );
        push_json_str(&mut out, &l.body);
        out.push_str("},\"attributes\":");
        write_attrs(&mut out, &l.attrs);
        if let Some(tid) = l.trace_id {
            let _ = write!(out, ",\"traceId\":\"{}\"", hex_encode(&tid));
        }
        if let Some(sid) = l.span_id {
            let _ = write!(out, ",\"spanId\":\"{}\"", hex_encode(&sid));
        }
        out.push('}');
    }
    out.push_str("]}]}]}");
    out
}

fn encode_metrics(service_name: &str, metrics: &[MetricPoint]) -> String {
    let mut out = String::with_capacity(metrics.len() * 160 + 128);
    write_envelope_head(
        &mut out,
        "resourceMetrics",
        "scopeMetrics",
        "metrics",
        service_name,
    );
    for (i, m) in metrics.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"name\":");
        push_json_str(&mut out, m.name);
        let _ = write!(
            out,
            ",\"gauge\":{{\"dataPoints\":[{{\"timeUnixNano\":\"{}\",\"asDouble\":{},\"attributes\":",
            m.ts_ns, m.value
        );
        write_attrs(&mut out, &m.attrs);
        out.push_str("}]}}");
    }
    out.push_str("]}]}]}");
    out
}
