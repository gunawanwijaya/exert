//! Zero-dependency OpenTelemetry-compatible telemetry pipeline.
//!
//! Defines pluggable `SpanProcessor`, `LogProcessor`, and `MetricProcessor` traits
//! so every signal tees simultaneously into a local bounded ring buffer (for the
//! workbench UI and offline failover) and an optional OTLP/HTTP JSON sink
//! (Grafana LGTM / Alloy), while remaining drop-in adaptable to `opentelemetry_sdk`.

pub mod otlp;
pub mod ring;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

pub use otlp::{OtlpHttpExporter, OtlpStatus};
pub use ring::{RingSnapshot, RingTelemetry};

/// W3C 16-byte trace identifier.
pub type TraceId = [u8; 16];
/// W3C 8-byte span identifier.
pub type SpanId = [u8; 8];

/// Typed telemetry attribute value compatible with OTLP JSON.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum AttrVal {
    Str(&'static str),
    Owned(String),
    Int(i64),
    Float(f64),
    Bool(bool),
}

/// Completed trace span emitted to registered [`SpanProcessor`]s.
#[derive(Clone, Debug, Serialize)]
pub struct SpanData {
    #[serde(serialize_with = "ser_trace_id")]
    pub trace_id: TraceId,
    #[serde(serialize_with = "ser_span_id")]
    pub span_id: SpanId,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "ser_opt_span_id"
    )]
    pub parent_span_id: Option<SpanId>,
    pub name: &'static str,
    pub start_ns: u64,
    pub end_ns: u64,
    pub ok: bool,
    pub attrs: Vec<(&'static str, AttrVal)>,
}

/// Structured log record emitted to registered [`LogProcessor`]s.
#[derive(Clone, Debug, Serialize)]
pub struct LogData {
    pub ts_ns: u64,
    pub severity: u8, // OTel SeverityNumber: 9=INFO, 13=WARN, 17=ERROR
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "ser_opt_trace_id"
    )]
    pub trace_id: Option<TraceId>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "ser_opt_span_id"
    )]
    pub span_id: Option<SpanId>,
    pub body: String,
    pub attrs: Vec<(&'static str, AttrVal)>,
}

/// Timestamped metric sample emitted to registered [`MetricProcessor`]s.
#[derive(Clone, Debug, Serialize)]
pub struct MetricPoint {
    pub ts_ns: u64,
    pub name: &'static str,
    pub value: f64,
    pub attrs: Vec<(&'static str, AttrVal)>,
}

/// Pluggable sink invoked synchronously when a span ends.
pub trait SpanProcessor: Send + Sync {
    fn on_end(&self, span: &SpanData);
    fn force_flush(&self) {}
}

/// Pluggable sink invoked synchronously when a log record is emitted.
pub trait LogProcessor: Send + Sync {
    fn emit(&self, record: &LogData);
    fn force_flush(&self) {}
}

/// Pluggable sink invoked synchronously when a metric point is recorded.
pub trait MetricProcessor: Send + Sync {
    fn record(&self, point: &MetricPoint);
    fn force_flush(&self) {}
}

/// Read interface shared between local ring storage and remote telemetry backends.
pub trait TelemetryQuery: Send + Sync {
    fn query_metrics(&self, since_ns: u64) -> Vec<MetricPoint>;
    fn query_spans(&self, since_ns: u64) -> Vec<SpanData>;
    fn query_logs(&self, since_ns: u64) -> Vec<LogData>;
}

/// Fan-out telemetry tee. Always owns a local `RingTelemetry` store and forwards
/// every signal to all registered processors.
pub struct TelemetryHub {
    pub ring: Arc<RingTelemetry>,
    otlp: Option<Arc<OtlpHttpExporter>>,
    spans: Vec<Arc<dyn SpanProcessor>>,
    logs: Vec<Arc<dyn LogProcessor>>,
    metrics: Vec<Arc<dyn MetricProcessor>>,
}

impl TelemetryHub {
    pub fn new(ring: Arc<RingTelemetry>) -> Self {
        let spans: Vec<Arc<dyn SpanProcessor>> = vec![ring.clone()];
        let logs: Vec<Arc<dyn LogProcessor>> = vec![ring.clone()];
        let metrics: Vec<Arc<dyn MetricProcessor>> = vec![ring.clone()];
        Self {
            ring,
            otlp: None,
            spans,
            logs,
            metrics,
        }
    }

    /// Build a hub from `OTEL_EXPORTER_OTLP_ENDPOINT` (e.g. `http://127.0.0.1:4318`)
    /// and optional `OTEL_SERVICE_NAME` (defaults to `"exert"`).
    pub fn from_env() -> Self {
        let ring = Arc::new(RingTelemetry::default());
        let mut hub = Self::new(ring);
        if let Ok(endpoint) = std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT") {
            let trimmed = endpoint.trim();
            if !trimmed.is_empty() {
                let service = std::env::var("OTEL_SERVICE_NAME")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "exert".to_string());
                if let Some(exp) = OtlpHttpExporter::start(trimmed, service) {
                    let exp = Arc::new(exp);
                    hub.spans.push(exp.clone());
                    hub.logs.push(exp.clone());
                    hub.metrics.push(exp.clone());
                    hub.otlp = Some(exp);
                }
            }
        }
        hub
    }

    pub fn add_span_processor(&mut self, p: Arc<dyn SpanProcessor>) {
        self.spans.push(p);
    }

    pub fn add_log_processor(&mut self, p: Arc<dyn LogProcessor>) {
        self.logs.push(p);
    }

    pub fn add_metric_processor(&mut self, p: Arc<dyn MetricProcessor>) {
        self.metrics.push(p);
    }

    pub fn emit_span(&self, span: SpanData) {
        for p in &self.spans {
            p.on_end(&span);
        }
    }

    pub fn emit_log(&self, record: LogData) {
        for p in &self.logs {
            p.emit(&record);
        }
    }

    pub fn record_metric(&self, point: MetricPoint) {
        for p in &self.metrics {
            p.record(&point);
        }
    }

    pub fn force_flush(&self) {
        for p in &self.spans {
            p.force_flush();
        }
        for p in &self.logs {
            p.force_flush();
        }
        for p in &self.metrics {
            p.force_flush();
        }
    }

    pub fn otlp_status(&self) -> OtlpStatus {
        match &self.otlp {
            Some(exp) => exp.status(),
            None => OtlpStatus::disabled(),
        }
    }

    pub fn snapshot(&self, since_ns: u64) -> RingSnapshot {
        self.ring.snapshot(since_ns, self.otlp_status())
    }
}

/// Returns the current Unix timestamp in nanoseconds.
pub fn now_ns() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

static ID_SEQ: AtomicU64 = AtomicU64::new(1);

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Generates a non-zero 16-byte W3C trace ID.
pub fn next_trace_id() -> TraceId {
    let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
    let t = now_ns();
    let hi = splitmix64(t ^ seq).to_be_bytes();
    let lo = splitmix64(seq.rotate_left(17) ^ t).to_be_bytes();
    let mut out = [0u8; 16];
    out[..8].copy_from_slice(&hi);
    out[8..].copy_from_slice(&lo);
    out
}

/// Generates a non-zero 8-byte W3C span ID.
pub fn next_span_id() -> SpanId {
    let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
    splitmix64(now_ns() ^ seq.wrapping_mul(0x517c_c1b7_2722_0a95)).to_be_bytes()
}

/// Encodes a byte slice as lowercase hexadecimal.
#[doc(hidden)]
pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn ser_trace_id<S: serde::Serializer>(id: &TraceId, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&hex_encode(id))
}

fn ser_span_id<S: serde::Serializer>(id: &SpanId, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&hex_encode(id))
}

fn ser_opt_trace_id<S: serde::Serializer>(id: &Option<TraceId>, s: S) -> Result<S::Ok, S::Error> {
    match id {
        Some(v) => s.serialize_str(&hex_encode(v)),
        None => s.serialize_none(),
    }
}

fn ser_opt_span_id<S: serde::Serializer>(id: &Option<SpanId>, s: S) -> Result<S::Ok, S::Error> {
    match id {
        Some(v) => s.serialize_str(&hex_encode(v)),
        None => s.serialize_none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Mutex;

    struct CaptureProc {
        spans: Mutex<Vec<SpanData>>,
        logs: Mutex<Vec<LogData>>,
        metrics: Mutex<Vec<MetricPoint>>,
    }

    impl CaptureProc {
        fn new() -> Self {
            Self {
                spans: Mutex::new(Vec::new()),
                logs: Mutex::new(Vec::new()),
                metrics: Mutex::new(Vec::new()),
            }
        }
    }

    impl SpanProcessor for CaptureProc {
        fn on_end(&self, span: &SpanData) {
            self.spans.lock().unwrap().push(span.clone());
        }
    }

    impl LogProcessor for CaptureProc {
        fn emit(&self, record: &LogData) {
            self.logs.lock().unwrap().push(record.clone());
        }
    }

    impl MetricProcessor for CaptureProc {
        fn record(&self, point: &MetricPoint) {
            self.metrics.lock().unwrap().push(point.clone());
        }
    }

    #[test]
    fn hub_tees_all_three_signals_to_ring_and_custom_processor() {
        let ring = Arc::new(RingTelemetry::with_capacities(4, 4, 4));
        let cap = Arc::new(CaptureProc::new());
        let mut hub = TelemetryHub::new(ring.clone());
        hub.add_span_processor(cap.clone());
        hub.add_log_processor(cap.clone());
        hub.add_metric_processor(cap.clone());

        let tid = next_trace_id();
        let sid = next_span_id();
        hub.emit_span(SpanData {
            trace_id: tid,
            span_id: sid,
            parent_span_id: None,
            name: "mcp.call",
            start_ns: 100,
            end_ns: 250,
            ok: true,
            attrs: vec![("tool", AttrVal::Str("x04.cov"))],
        });
        hub.emit_log(LogData {
            ts_ns: 200,
            severity: 9,
            trace_id: Some(tid),
            span_id: Some(sid),
            body: "ok".into(),
            attrs: vec![],
        });
        hub.record_metric(MetricPoint {
            ts_ns: 300,
            name: "exert.mcp.latency_ms",
            value: 1.5,
            attrs: vec![],
        });

        assert_eq!(cap.spans.lock().unwrap().len(), 1);
        assert_eq!(cap.logs.lock().unwrap().len(), 1);
        assert_eq!(cap.metrics.lock().unwrap().len(), 1);

        let snap = hub.snapshot(0);
        assert_eq!(snap.spans.len(), 1);
        assert_eq!(snap.logs.len(), 1);
        assert_eq!(snap.metrics.len(), 1);

        // Delta query excludes older points
        let delta = hub.snapshot(250);
        assert_eq!(delta.spans.len(), 0);
        assert_eq!(delta.logs.len(), 0);
        assert_eq!(delta.metrics.len(), 1);
    }

    #[test]
    fn ring_evicts_oldest_when_capacity_exceeded() {
        let ring = RingTelemetry::with_capacities(3, 2, 2);
        for i in 1..=5_u64 {
            ring.record(&MetricPoint {
                ts_ns: i * 10,
                name: "m",
                value: i as f64,
                attrs: vec![],
            });
        }
        let pts = ring.query_metrics(0);
        assert_eq!(pts.len(), 3);
        assert_eq!(pts[0].ts_ns, 30);
        assert_eq!(pts[2].ts_ns, 50);
    }

    #[test]
    fn otlp_http_exporter_delivers_valid_json_batches() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = std::thread::spawn(move || {
            let mut paths = Vec::new();
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap();
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let first_line = req.lines().next().unwrap_or("").to_string();
                paths.push((first_line, req));
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}");
            }
            paths
        });

        let exp = OtlpHttpExporter::start(&format!("http://{addr}"), "exert-test".into()).unwrap();
        exp.on_end(&SpanData {
            trace_id: next_trace_id(),
            span_id: next_span_id(),
            parent_span_id: None,
            name: "fsa.step",
            start_ns: 1000,
            end_ns: 2000,
            ok: true,
            attrs: vec![("edge", AttrVal::Str("edge.pre_commit"))],
        });
        exp.emit(&LogData {
            ts_ns: 1500,
            severity: 9,
            trace_id: None,
            span_id: None,
            body: "stepped".into(),
            attrs: vec![],
        });
        exp.record(&MetricPoint {
            ts_ns: 1600,
            name: "exert.http.ms",
            value: 4.2,
            attrs: vec![],
        });
        exp.force_flush();

        let received = server.join().unwrap();
        assert_eq!(received.len(), 3);
        assert!(
            received
                .iter()
                .any(|(l, b)| l.starts_with("POST /v1/traces ") && b.contains("resourceSpans"))
        );
        assert!(
            received
                .iter()
                .any(|(l, b)| l.starts_with("POST /v1/logs ") && b.contains("resourceLogs"))
        );
        assert!(
            received
                .iter()
                .any(|(l, b)| l.starts_with("POST /v1/metrics ") && b.contains("resourceMetrics"))
        );
        assert!(exp.status().remote_ok);
    }
}
