//! Zero-dependency OTLP/HTTP JSON encoders (`#![no_std]`) and std background exporter (`feature = "otel"`).

use super::{
    AttrVal, InstrumentationScope, KeyValue, LogData, MetricKind, MetricPoint, MetricValue,
    ResourceInfo, SpanData,
};
use alloc::string::String;
use core::fmt::Write as _;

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

fn push_any_value(out: &mut String, val: &AttrVal) {
    out.push('{');
    match val {
        AttrVal::String(s) => {
            out.push_str("\"stringValue\":");
            push_json_str(out, s);
        }
        AttrVal::Int(n) => {
            let _ = write!(out, "\"intValue\":\"{n}\"");
        }
        AttrVal::Float(f) => {
            let safe = if f.is_finite() { *f } else { 0.0 };
            let _ = write!(out, "\"doubleValue\":{safe}");
        }
        AttrVal::Bool(b) => {
            let _ = write!(out, "\"boolValue\":{b}");
        }
    }
    out.push('}');
}

fn push_kv_list(out: &mut String, attrs: &[KeyValue]) {
    out.push('[');
    for (i, kv) in attrs.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"key\":");
        push_json_str(out, &kv.key);
        out.push_str(",\"value\":");
        push_any_value(out, &kv.value);
        out.push('}');
    }
    out.push(']');
}

fn push_resource(out: &mut String, res: &ResourceInfo) {
    out.push_str("{\"attributes\":[{\"key\":\"service.name\",\"value\":{\"stringValue\":");
    push_json_str(out, &res.service_name);
    out.push_str("}},{\"key\":\"service.version\",\"value\":{\"stringValue\":");
    push_json_str(out, &res.service_version);
    out.push_str("}}");
    for kv in &res.attributes {
        out.push_str(",{\"key\":");
        push_json_str(out, &kv.key);
        out.push_str(",\"value\":");
        push_any_value(out, &kv.value);
        out.push('}');
    }
    out.push_str("]}");
}

fn push_scope(out: &mut String, scope: &InstrumentationScope) {
    out.push_str("{\"name\":");
    push_json_str(out, &scope.name);
    out.push_str(",\"version\":");
    push_json_str(out, &scope.version);
    out.push('}');
}

/// Encodes `spans` into an OTLP/HTTP JSON `ExportTraceServiceRequest` payload (`/v1/traces`).
pub fn encode_traces_json(
    spans: &[SpanData],
    resource: &ResourceInfo,
    scope: &InstrumentationScope,
) -> String {
    let mut out = String::with_capacity(256 + spans.len() * 192);
    out.push_str("{\"resourceSpans\":[{\"resource\":");
    push_resource(&mut out, resource);
    out.push_str(",\"scopeSpans\":[{\"scope\":");
    push_scope(&mut out, scope);
    out.push_str(",\"spans\":[");

    for (i, sp) in spans.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"traceId\":");
        push_json_str(&mut out, &sp.trace_id);
        out.push_str(",\"spanId\":");
        push_json_str(&mut out, &sp.span_id);
        if let Some(ref pid) = sp.parent_span_id
            && !pid.is_empty()
        {
            out.push_str(",\"parentSpanId\":");
            push_json_str(&mut out, pid);
        }
        out.push_str(",\"name\":");
        push_json_str(&mut out, &sp.name);
        let _ = write!(
            out,
            ",\"kind\":{},\"startTimeUnixNano\":\"{}\",\"endTimeUnixNano\":\"{}\",\"attributes\":",
            sp.kind as u8, sp.start_time_unix_nano, sp.end_time_unix_nano
        );
        push_kv_list(&mut out, &sp.attributes);
        let _ = write!(out, ",\"status\":{{\"code\":{}", sp.status_code as u8);
        if !sp.status_message.is_empty() {
            out.push_str(",\"message\":");
            push_json_str(&mut out, &sp.status_message);
        }
        out.push_str("}}");
    }

    out.push_str("]}]}]}");
    out
}

/// Encodes `logs` into an OTLP/HTTP JSON `ExportLogsServiceRequest` payload (`/v1/logs`).
pub fn encode_logs_json(
    logs: &[LogData],
    resource: &ResourceInfo,
    scope: &InstrumentationScope,
) -> String {
    let mut out = String::with_capacity(256 + logs.len() * 160);
    out.push_str("{\"resourceLogs\":[{\"resource\":");
    push_resource(&mut out, resource);
    out.push_str(",\"scopeLogs\":[{\"scope\":");
    push_scope(&mut out, scope);
    out.push_str(",\"logRecords\":[");

    for (i, lg) in logs.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "{{\"timeUnixNano\":\"{}\",\"severityNumber\":{},\"severityText\":",
            lg.time_unix_nano, lg.severity_number as u8
        );
        push_json_str(&mut out, &lg.severity_text);
        out.push_str(",\"body\":{\"stringValue\":");
        push_json_str(&mut out, &lg.body);
        out.push_str("},\"attributes\":");
        push_kv_list(&mut out, &lg.attributes);
        if let Some(ref tid) = lg.trace_id
            && !tid.is_empty()
        {
            out.push_str(",\"traceId\":");
            push_json_str(&mut out, tid);
        }
        if let Some(ref sid) = lg.span_id
            && !sid.is_empty()
        {
            out.push_str(",\"spanId\":");
            push_json_str(&mut out, sid);
        }
        out.push('}');
    }

    out.push_str("]}]}]}");
    out
}

/// Encodes `metrics` into an OTLP/HTTP JSON `ExportMetricsServiceRequest` payload (`/v1/metrics`).
pub fn encode_metrics_json(
    metrics: &[MetricPoint],
    resource: &ResourceInfo,
    scope: &InstrumentationScope,
) -> String {
    let mut out = String::with_capacity(256 + metrics.len() * 160);
    out.push_str("{\"resourceMetrics\":[{\"resource\":");
    push_resource(&mut out, resource);
    out.push_str(",\"scopeMetrics\":[{\"scope\":");
    push_scope(&mut out, scope);
    out.push_str(",\"metrics\":[");

    for (i, m) in metrics.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"name\":");
        push_json_str(&mut out, &m.name);
        out.push_str(",\"unit\":");
        push_json_str(&mut out, &m.unit);
        match m.kind {
            MetricKind::Gauge => out.push_str(",\"gauge\":{\"dataPoints\":[{"),
            MetricKind::Sum => out.push_str(
                ",\"sum\":{\"aggregationTemporality\":2,\"isMonotonic\":true,\"dataPoints\":[{",
            ),
        }
        let _ = write!(out, "\"timeUnixNano\":\"{}\",", m.time_unix_nano);
        match m.value {
            MetricValue::Int(n) => {
                let _ = write!(out, "\"asInt\":\"{n}\"");
            }
            MetricValue::Double(f) => {
                let safe = if f.is_finite() { f } else { 0.0 };
                let _ = write!(out, "\"asDouble\":{safe}");
            }
        }
        out.push_str(",\"attributes\":");
        push_kv_list(&mut out, &m.attributes);
        out.push_str("}]}}");
    }

    out.push_str("]}]}]}");
    out
}

#[cfg(feature = "otel")]
mod exporter {
    use super::{encode_logs_json, encode_metrics_json, encode_traces_json};
    use crate::otel::{InstrumentationScope, OtelSignal, ResourceInfo};
    use std::io::{Read, Write};
    use std::net::{TcpStream, ToSocketAddrs};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
    use std::sync::{Arc, Mutex};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    enum Cmd {
        Signal(OtelSignal),
        Flush(mpsc::Sender<()>),
        Shutdown,
    }

    #[derive(Debug, Clone)]
    struct HttpTarget {
        host: String,
        port: u16,
        base_path: String,
    }

    fn parse_http_endpoint(raw: &str) -> Option<HttpTarget> {
        let stripped = raw.trim().strip_prefix("http://")?;
        let (host_port, rest) = match stripped.find('/') {
            Some(idx) => (&stripped[..idx], &stripped[idx..]),
            None => (stripped, ""),
        };
        if host_port.is_empty() {
            return None;
        }
        let (host, port) = match host_port.rsplit_once(':') {
            Some((h, p)) => (h.to_string(), p.parse::<u16>().ok()?),
            None => (host_port.to_string(), 80),
        };
        let base_path = rest.trim_end_matches('/').to_string();
        Some(HttpTarget {
            host,
            port,
            base_path,
        })
    }

    /// Parses comma-separated `k1=v1,k2=v2` env vars (`OTEL_EXPORTER_OTLP_HEADERS`, `OTEL_RESOURCE_ATTRIBUTES`).
    pub fn parse_kv_pairs(raw: &str) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for entry in raw.split(',') {
            let trimmed = entry.trim();
            if let Some((k, v)) = trimmed.split_once('=') {
                let key = k.trim();
                let val = v.trim();
                if !key.is_empty() {
                    out.push((key.to_string(), pct_decode(val)));
                }
            }
        }
        out
    }

    fn pct_decode(s: &str) -> String {
        let bytes = s.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%'
                && i + 2 < bytes.len()
                && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
            {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
            out.push(bytes[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    fn hex_val(b: u8) -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    }

    fn post_json(
        target: &HttpTarget,
        headers: &[(String, String)],
        suffix: &str,
        body: &str,
    ) -> Result<(), ()> {
        let addrs: Vec<_> = (target.host.as_str(), target.port)
            .to_socket_addrs()
            .map_err(|_| ())?
            .collect();
        let addr = *addrs.first().ok_or(())?;
        let mut stream =
            TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|_| ())?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));

        let path = format!("{}{suffix}", target.base_path);
        let mut req = format!(
            "POST {path} HTTP/1.1\r\nHost: {}:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
            target.host,
            target.port,
            body.len()
        );
        for (k, v) in headers {
            if !k.contains('\r') && !k.contains('\n') && !v.contains('\r') && !v.contains('\n') {
                req.push_str(&format!("{k}: {v}\r\n"));
            }
        }
        req.push_str("\r\n");
        req.push_str(body);

        stream.write_all(req.as_bytes()).map_err(|_| ())?;
        let mut resp = [0_u8; 256];
        let n = stream.read(&mut resp).map_err(|_| ())?;
        let head = String::from_utf8_lossy(&resp[..n]);
        if head.starts_with("HTTP/1.1 2") || head.starts_with("HTTP/1.0 2") {
            Ok(())
        } else {
            Err(())
        }
    }

    /// Bounded background OTLP/HTTP JSON exporter targeting Grafana Alloy / LGTM / OTel Collector.
    pub struct OtlpHttpExporter {
        tx: SyncSender<Cmd>,
        sent: Arc<AtomicU64>,
        dropped: Arc<AtomicU64>,
        errors: Arc<AtomicU64>,
        handle: Mutex<Option<JoinHandle<()>>>,
    }

    impl OtlpHttpExporter {
        /// Initializes an exporter if `OTEL_EXPORTER_OTLP_ENDPOINT` is set to a valid `http://` URL.
        pub fn from_env(resource: ResourceInfo, scope: InstrumentationScope) -> Option<Self> {
            let endpoint = std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT").ok()?;
            let headers = std::env::var("OTEL_EXPORTER_OTLP_HEADERS")
                .map(|raw| parse_kv_pairs(&raw))
                .unwrap_or_default();
            Self::new(&endpoint, headers, resource, scope)
        }

        /// Initializes an exporter against `endpoint` with custom HTTP headers.
        pub fn new(
            endpoint: &str,
            headers: Vec<(String, String)>,
            resource: ResourceInfo,
            scope: InstrumentationScope,
        ) -> Option<Self> {
            let target = parse_http_endpoint(endpoint)?;
            let (tx, rx) = mpsc::sync_channel::<Cmd>(1024);
            let sent = Arc::new(AtomicU64::new(0));
            let dropped = Arc::new(AtomicU64::new(0));
            let errors = Arc::new(AtomicU64::new(0));

            let sent_w = Arc::clone(&sent);
            let err_w = Arc::clone(&errors);

            let handle = thread::Builder::new()
                .name(String::from("exert-otlp"))
                .spawn(move || {
                    let mut spans = Vec::new();
                    let mut logs = Vec::new();
                    let mut metrics = Vec::new();

                    let flush_all =
                        |spans: &mut Vec<_>, logs: &mut Vec<_>, metrics: &mut Vec<_>| {
                            if !spans.is_empty() {
                                let body = encode_traces_json(spans, &resource, &scope);
                                if post_json(&target, &headers, "/v1/traces", &body).is_ok() {
                                    sent_w.fetch_add(spans.len() as u64, Ordering::Relaxed);
                                } else {
                                    err_w.fetch_add(1, Ordering::Relaxed);
                                }
                                spans.clear();
                            }
                            if !logs.is_empty() {
                                let body = encode_logs_json(logs, &resource, &scope);
                                if post_json(&target, &headers, "/v1/logs", &body).is_ok() {
                                    sent_w.fetch_add(logs.len() as u64, Ordering::Relaxed);
                                } else {
                                    err_w.fetch_add(1, Ordering::Relaxed);
                                }
                                logs.clear();
                            }
                            if !metrics.is_empty() {
                                let body = encode_metrics_json(metrics, &resource, &scope);
                                if post_json(&target, &headers, "/v1/metrics", &body).is_ok() {
                                    sent_w.fetch_add(metrics.len() as u64, Ordering::Relaxed);
                                } else {
                                    err_w.fetch_add(1, Ordering::Relaxed);
                                }
                                metrics.clear();
                            }
                        };

                    loop {
                        match rx.recv_timeout(Duration::from_millis(500)) {
                            Ok(Cmd::Signal(sig)) => {
                                match sig {
                                    OtelSignal::Span(s) => spans.push(s),
                                    OtelSignal::Log(l) => logs.push(l),
                                    OtelSignal::Metric(m) => metrics.push(m),
                                }
                                if spans.len() + logs.len() + metrics.len() >= 64 {
                                    flush_all(&mut spans, &mut logs, &mut metrics);
                                }
                            }
                            Ok(Cmd::Flush(ack)) => {
                                flush_all(&mut spans, &mut logs, &mut metrics);
                                let _ = ack.send(());
                            }
                            Ok(Cmd::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                                flush_all(&mut spans, &mut logs, &mut metrics);
                                break;
                            }
                            Err(RecvTimeoutError::Timeout) => {
                                flush_all(&mut spans, &mut logs, &mut metrics);
                            }
                        }
                    }
                })
                .ok()?;

            Some(Self {
                tx,
                sent,
                dropped,
                errors,
                handle: Mutex::new(Some(handle)),
            })
        }

        /// Non-blocking enqueue into the bounded background channel (drops cleanly if saturated).
        pub fn enqueue(&self, sig: OtelSignal) {
            if self.tx.try_send(Cmd::Signal(sig)).is_err() {
                self.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }

        /// Blocks briefly until the worker flushes queued batches.
        pub fn force_flush(&self) {
            let (ack_tx, ack_rx) = mpsc::channel();
            if self.tx.send(Cmd::Flush(ack_tx)).is_ok() {
                let _ = ack_rx.recv_timeout(Duration::from_secs(3));
            }
        }

        /// Flushes pending batches and joins the background thread.
        pub fn shutdown(&self) {
            let _ = self.tx.send(Cmd::Shutdown);
            if let Ok(mut guard) = self.handle.lock()
                && let Some(h) = guard.take()
            {
                let _ = h.join();
            }
        }

        /// Number of signals successfully exported.
        pub fn sent(&self) -> u64 {
            self.sent.load(Ordering::Relaxed)
        }

        /// Number of signals dropped due to backpressure.
        pub fn dropped(&self) -> u64 {
            self.dropped.load(Ordering::Relaxed)
        }

        /// Number of failed OTLP HTTP export attempts.
        pub fn errors(&self) -> u64 {
            self.errors.load(Ordering::Relaxed)
        }
    }

    impl Drop for OtlpHttpExporter {
        fn drop(&mut self) {
            self.shutdown();
        }
    }
}

#[cfg(feature = "otel")]
pub use exporter::{OtlpHttpExporter, parse_kv_pairs};
