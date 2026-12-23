//! OpenTelemetry (OTLP/HTTP JSON) Sans-I/O ring (`otel-core`, zero deps) and native tee (`otel`).

pub mod otlp;
pub mod ring;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub use otlp::{encode_logs_json, encode_metrics_json, encode_traces_json};
pub use ring::{OtelRing, RingStats};

/// OTel SpanKind enum values matching `opentelemetry.proto.trace.v1.Span.SpanKind`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "lite", derive(serde::Serialize, serde::Deserialize))]
pub enum SpanKind {
    /// Unspecified span kind (`0`).
    Unspecified = 0,
    /// Internal operation (`1`).
    #[default]
    Internal = 1,
    /// Server-side request handler (`2`).
    Server = 2,
    /// Client-side outbound request (`3`).
    Client = 3,
    /// Async message producer (`4`).
    Producer = 4,
    /// Async message consumer (`5`).
    Consumer = 5,
}

/// OTel StatusCode enum values matching `opentelemetry.proto.trace.v1.Status.StatusCode`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "lite", derive(serde::Serialize, serde::Deserialize))]
pub enum StatusCode {
    /// Default unset status (`0`).
    #[default]
    Unset = 0,
    /// Operation completed without error (`1`).
    Ok = 1,
    /// Operation failed with error (`2`).
    Error = 2,
}

/// OTel SeverityNumber values matching `opentelemetry.proto.logs.v1.SeverityNumber`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "lite", derive(serde::Serialize, serde::Deserialize))]
pub enum SeverityNumber {
    /// TRACE (`1`).
    Trace = 1,
    /// DEBUG (`5`).
    Debug = 5,
    /// INFO (`9`).
    #[default]
    Info = 9,
    /// WARN (`13`).
    Warn = 13,
    /// ERROR (`17`).
    Error = 17,
    /// FATAL (`21`).
    Fatal = 21,
}

impl SeverityNumber {
    /// Returns the canonical OTel severity text label.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trace => "TRACE",
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
            Self::Fatal => "FATAL",
        }
    }
}

/// Typed OpenTelemetry `AnyValue` attribute payload.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "lite", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "lite", serde(untagged))]
pub enum AttrVal {
    /// UTF-8 string value (`stringValue`).
    String(String),
    /// 64-bit signed integer (`intValue`).
    Int(i64),
    /// 64-bit floating-point number (`doubleValue`).
    Float(f64),
    /// Boolean value (`boolValue`).
    Bool(bool),
}

/// Key-value OpenTelemetry attribute.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "lite", derive(serde::Serialize, serde::Deserialize))]
pub struct KeyValue {
    /// Attribute key.
    pub key: String,
    /// Attribute value.
    pub value: AttrVal,
}

impl KeyValue {
    /// Creates a string attribute.
    pub fn str(key: impl Into<String>, val: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: AttrVal::String(val.into()),
        }
    }

    /// Creates an integer attribute.
    pub fn int(key: impl Into<String>, val: i64) -> Self {
        Self {
            key: key.into(),
            value: AttrVal::Int(val),
        }
    }

    /// Creates a float attribute.
    pub fn float(key: impl Into<String>, val: f64) -> Self {
        Self {
            key: key.into(),
            value: AttrVal::Float(val),
        }
    }

    /// Creates a boolean attribute.
    pub fn bool(key: impl Into<String>, val: bool) -> Self {
        Self {
            key: key.into(),
            value: AttrVal::Bool(val),
        }
    }
}

/// OTLP `Resource` descriptor (`service.name`, `service.version`, extra resource attributes).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "lite", derive(serde::Serialize, serde::Deserialize))]
pub struct ResourceInfo {
    /// `service.name` resource attribute.
    pub service_name: String,
    /// `service.version` resource attribute.
    pub service_version: String,
    /// Additional resource key-value pairs.
    pub attributes: Vec<KeyValue>,
}

impl Default for ResourceInfo {
    fn default() -> Self {
        Self {
            service_name: String::from("exert"),
            service_version: String::from(env!("CARGO_PKG_VERSION")),
            attributes: Vec::new(),
        }
    }
}

/// OTLP `InstrumentationScope` descriptor.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "lite", derive(serde::Serialize, serde::Deserialize))]
pub struct InstrumentationScope {
    /// Instrumentation library name.
    pub name: String,
    /// Instrumentation library version.
    pub version: String,
}

impl Default for InstrumentationScope {
    fn default() -> Self {
        Self {
            name: String::from("exert.otel"),
            version: String::from(env!("CARGO_PKG_VERSION")),
        }
    }
}

/// OTLP trace span record.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "lite", derive(serde::Serialize, serde::Deserialize))]
pub struct SpanData {
    /// Monotonic ring sequence assigned on insert (`0` before insertion).
    pub seq: u64,
    /// 32-char lowercase hex OTel TraceId.
    pub trace_id: String,
    /// 16-char lowercase hex OTel SpanId.
    pub span_id: String,
    /// Optional 16-char lowercase hex parent SpanId.
    pub parent_span_id: Option<String>,
    /// Span operation name (e.g. `exec.node`, `mcp.tools/call`).
    pub name: String,
    /// Span kind.
    pub kind: SpanKind,
    /// Start timestamp in Unix nanoseconds.
    pub start_time_unix_nano: u64,
    /// End timestamp in Unix nanoseconds.
    pub end_time_unix_nano: u64,
    /// OTel status code.
    pub status_code: StatusCode,
    /// Optional status message.
    pub status_message: String,
    /// Structured span attributes.
    pub attributes: Vec<KeyValue>,
}

/// OTLP structured log record.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "lite", derive(serde::Serialize, serde::Deserialize))]
pub struct LogData {
    /// Monotonic ring sequence assigned on insert.
    pub seq: u64,
    /// Timestamp in Unix nanoseconds.
    pub time_unix_nano: u64,
    /// OTel severity number (`1..=21`).
    pub severity_number: SeverityNumber,
    /// Severity text (`INFO`, `WARN`, `ERROR`, ...).
    pub severity_text: String,
    /// Log body string.
    pub body: String,
    /// Optional 32-char hex TraceId for trace-log correlation.
    pub trace_id: Option<String>,
    /// Optional 16-char hex SpanId for trace-log correlation.
    pub span_id: Option<String>,
    /// Structured log attributes.
    pub attributes: Vec<KeyValue>,
}

/// Metric aggregation kind (`Gauge` or monotonic cumulative `Sum`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "lite", derive(serde::Serialize, serde::Deserialize))]
pub enum MetricKind {
    /// Instantaneous point-in-time measurement.
    Gauge,
    /// Monotonic cumulative counter.
    Sum,
}

/// Metric datapoint numeric value (`asInt` vs. `asDouble`).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "lite", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "lite", serde(untagged))]
pub enum MetricValue {
    /// Signed 64-bit integer datapoint (`asInt`).
    Int(i64),
    /// 64-bit floating-point datapoint (`asDouble`).
    Double(f64),
}

/// OTLP metric datapoint record.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "lite", derive(serde::Serialize, serde::Deserialize))]
pub struct MetricPoint {
    /// Monotonic ring sequence assigned on insert.
    pub seq: u64,
    /// Metric instrument name (e.g. `exert.node.duration_ms`).
    pub name: String,
    /// UCUM unit string (e.g. `ms`, `1`).
    pub unit: String,
    /// Gauge vs. Sum.
    pub kind: MetricKind,
    /// Timestamp in Unix nanoseconds.
    pub time_unix_nano: u64,
    /// Numeric value.
    pub value: MetricValue,
    /// Structured datapoint attributes.
    pub attributes: Vec<KeyValue>,
}

/// Unified signal enum used for streaming and local NDJSON persistence.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "lite", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "lite", serde(tag = "signal", rename_all = "snake_case"))]
pub enum OtelSignal {
    /// Completed trace span.
    Span(SpanData),
    /// Structured log entry.
    Log(LogData),
    /// Metric datapoint.
    Metric(MetricPoint),
}

/// Formats two 64-bit integers as a 32-char lowercase hex OTel TraceId (non-zero fallback).
pub fn format_trace_id(hi: u64, lo: u64) -> String {
    let lo_nz = if hi == 0 && lo == 0 { 1 } else { lo };
    format!("{hi:016x}{lo_nz:016x}")
}

/// Formats a 64-bit integer as a 16-char lowercase hex OTel SpanId (non-zero fallback).
pub fn format_span_id(v: u64) -> String {
    format!("{:016x}", if v == 0 { 1 } else { v })
}

/// Parsed W3C Trace Context (`traceparent`) header fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceContext {
    /// 32-char lowercase hex TraceId (non-zero).
    pub trace_id: String,
    /// 16-char lowercase hex parent SpanId (non-zero).
    pub span_id: String,
    /// 8-bit W3C trace flags (bit 0 = sampled).
    pub trace_flags: u8,
}

impl TraceContext {
    /// Formats this context as a W3C `traceparent` version-00 header value.
    pub fn to_traceparent(&self) -> String {
        format_traceparent(&self.trace_id, &self.span_id, self.trace_flags)
    }
}

fn is_lower_hex_len(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Parses a W3C `traceparent` value (`00-<32hex>-<16hex>-<2hex>`), rejecting invalid or all-zero IDs.
pub fn parse_traceparent(raw: &str) -> Option<TraceContext> {
    let mut parts = raw.trim().split('-');
    let version = parts.next()?;
    let trace_id = parts.next()?;
    let span_id = parts.next()?;
    let flags_hex = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if version != "00"
        || !is_lower_hex_len(trace_id, 32)
        || !is_lower_hex_len(span_id, 16)
        || !is_lower_hex_len(flags_hex, 2)
        || !trace_id.bytes().any(|b| b != b'0')
        || !span_id.bytes().any(|b| b != b'0')
    {
        return None;
    }
    let trace_flags = u8::from_str_radix(flags_hex, 16).ok()?;
    Some(TraceContext {
        trace_id: String::from(trace_id),
        span_id: String::from(span_id),
        trace_flags,
    })
}

/// Formats a W3C `traceparent` version-00 header value (`00-<trace_id>-<span_id>-<flags>`).
pub fn format_traceparent(trace_id: &str, span_id: &str, trace_flags: u8) -> String {
    format!("00-{trace_id}-{span_id}-{trace_flags:02x}")
}

#[cfg(feature = "otel")]
mod std_hub {
    use super::otlp::{OtlpHttpExporter, parse_kv_pairs};
    use super::ring::{OtelRing, RingStats};
    use super::{
        InstrumentationScope, KeyValue, LogData, MetricKind, MetricPoint, MetricValue, OtelSignal,
        ResourceInfo, SeverityNumber, SpanData, SpanKind, StatusCode, format_span_id,
        format_trace_id,
    };
    use std::fs::{self, OpenOptions};
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{SystemTime, UNIX_EPOCH};

    const MAX_PERSIST_BYTES: u64 = 1_048_576;

    static ID_COUNTER: AtomicU64 = AtomicU64::new(1);

    /// Returns current Unix wall-clock time in nanoseconds.
    pub fn now_ns() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos().min(u128::from(u64::MAX)) as u64)
            .unwrap_or(0)
    }

    fn splitmix64(mut x: u64) -> u64 {
        x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Generates a fresh 32-char lowercase hex TraceId.
    pub fn new_trace_id() -> String {
        let ctr = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
        let seed = now_ns() ^ (u64::from(std::process::id()) << 32) ^ ctr;
        let hi = splitmix64(seed);
        let lo = splitmix64(seed.wrapping_add(ctr.wrapping_mul(31)));
        format_trace_id(hi, lo)
    }

    /// Generates a fresh 16-char lowercase hex SpanId.
    pub fn new_span_id() -> String {
        let ctr = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
        let seed = now_ns() ^ ctr.rotate_left(17);
        format_span_id(splitmix64(seed))
    }

    /// Thread-safe OpenTelemetry hub teeing into an in-memory `OtelRing`, optional bounded NDJSON file, and optional OTLP/HTTP exporter.
    pub struct OtelHub {
        ring: Mutex<OtelRing>,
        resource: ResourceInfo,
        scope: InstrumentationScope,
        exporter: Option<OtlpHttpExporter>,
        file_path: Option<PathBuf>,
        file_lock: Mutex<()>,
    }

    impl OtelHub {
        /// Builds a hub from standard `OTEL_*` and `EXERT_OTEL_FILE` environment variables.
        pub fn from_env() -> Arc<Self> {
            let service_name =
                std::env::var("OTEL_SERVICE_NAME").unwrap_or_else(|_| String::from("exert"));
            let mut attributes = Vec::new();
            if let Ok(raw_attrs) = std::env::var("OTEL_RESOURCE_ATTRIBUTES") {
                for (k, v) in parse_kv_pairs(&raw_attrs) {
                    attributes.push(KeyValue::str(k, v));
                }
            }
            let resource = ResourceInfo {
                service_name,
                service_version: String::from(env!("CARGO_PKG_VERSION")),
                attributes,
            };
            let scope = InstrumentationScope::default();
            let exporter = OtlpHttpExporter::from_env(resource.clone(), scope.clone());
            let file_path = std::env::var("EXERT_OTEL_FILE")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .map(PathBuf::from);
            Self::build(2048, resource, scope, exporter, file_path)
        }

        /// Builds an in-memory hub with optional local NDJSON persistence and no remote OTLP exporter.
        pub fn local(capacity: usize, file_path: Option<PathBuf>) -> Arc<Self> {
            Self::build(
                capacity,
                ResourceInfo::default(),
                InstrumentationScope::default(),
                None,
                file_path,
            )
        }

        /// Builds a hub explicitly wired to a specific OTLP/HTTP endpoint and optional local NDJSON file.
        pub fn with_endpoint(
            capacity: usize,
            endpoint: &str,
            headers: Vec<(String, String)>,
            file_path: Option<PathBuf>,
        ) -> Arc<Self> {
            let resource = ResourceInfo::default();
            let scope = InstrumentationScope::default();
            let exporter =
                OtlpHttpExporter::new(endpoint, headers, resource.clone(), scope.clone());
            Self::build(capacity, resource, scope, exporter, file_path)
        }

        fn build(
            capacity: usize,
            resource: ResourceInfo,
            scope: InstrumentationScope,
            exporter: Option<OtlpHttpExporter>,
            file_path: Option<PathBuf>,
        ) -> Arc<Self> {
            let mut ring = OtelRing::with_capacity(capacity);
            if let Some(ref p) = file_path {
                hydrate_from_file(p, &mut ring);
            }
            Arc::new(Self {
                ring: Mutex::new(ring),
                resource,
                scope,
                exporter,
                file_path,
                file_lock: Mutex::new(()),
            })
        }

        /// Returns the configured OTLP `ResourceInfo`.
        pub fn resource(&self) -> &ResourceInfo {
            &self.resource
        }

        /// Returns the configured OTLP `InstrumentationScope`.
        pub fn scope(&self) -> &InstrumentationScope {
            &self.scope
        }

        /// Returns `true` when a background OTLP/HTTP exporter is active.
        pub fn has_exporter(&self) -> bool {
            self.exporter.is_some()
        }

        /// Records a completed span into the ring, optional local file, and optional OTLP exporter.
        pub fn record_span(&self, mut span: SpanData) -> u64 {
            let seq = {
                let mut g = self.ring.lock().expect("otel ring lock");
                g.push_span(span.clone())
            };
            span.seq = seq;
            self.persist_signal(&OtelSignal::Span(span.clone()));
            if let Some(ref exp) = self.exporter {
                exp.enqueue(OtelSignal::Span(span));
            }
            seq
        }

        /// Records a timed span bound to an explicit `(trace_id, span_id, parent_span_id)` tuple.
        pub fn emit_span_traced(
            &self,
            ids: (String, String, Option<String>),
            name: impl Into<String>,
            kind: SpanKind,
            times_ns: (u64, u64),
            status: (StatusCode, &str),
            attributes: Vec<KeyValue>,
        ) -> u64 {
            let (trace_id, span_id, parent_span_id) = ids;
            let (start_ns, end_ns) = times_ns;
            let (status_code, status_message) = status;
            self.record_span(SpanData {
                seq: 0,
                trace_id,
                span_id,
                parent_span_id,
                name: name.into(),
                kind,
                start_time_unix_nano: start_ns,
                end_time_unix_nano: end_ns.max(start_ns),
                status_code,
                status_message: status_message.to_string(),
                attributes,
            })
        }

        /// Convenience helper to record a timed span in one call.
        pub fn emit_span(
            &self,
            name: impl Into<String>,
            kind: SpanKind,
            times_ns: (u64, u64),
            status: (StatusCode, &str),
            attributes: Vec<KeyValue>,
        ) -> u64 {
            self.emit_span_traced(
                (new_trace_id(), new_span_id(), None),
                name,
                kind,
                times_ns,
                status,
                attributes,
            )
        }

        /// Records a structured log entry.
        pub fn record_log(&self, mut log: LogData) -> u64 {
            let seq = {
                let mut g = self.ring.lock().expect("otel ring lock");
                g.push_log(log.clone())
            };
            log.seq = seq;
            self.persist_signal(&OtelSignal::Log(log.clone()));
            if let Some(ref exp) = self.exporter {
                exp.enqueue(OtelSignal::Log(log));
            }
            seq
        }

        /// Convenience helper to emit a log entry stamped with `now_ns()`.
        pub fn emit_log(
            &self,
            severity: SeverityNumber,
            body: impl Into<String>,
            attributes: Vec<KeyValue>,
        ) -> u64 {
            self.record_log(LogData {
                seq: 0,
                time_unix_nano: now_ns(),
                severity_number: severity,
                severity_text: String::from(severity.as_str()),
                body: body.into(),
                trace_id: None,
                span_id: None,
                attributes,
            })
        }

        /// Records a metric datapoint.
        pub fn record_metric(&self, mut metric: MetricPoint) -> u64 {
            let seq = {
                let mut g = self.ring.lock().expect("otel ring lock");
                g.push_metric(metric.clone())
            };
            metric.seq = seq;
            self.persist_signal(&OtelSignal::Metric(metric.clone()));
            if let Some(ref exp) = self.exporter {
                exp.enqueue(OtelSignal::Metric(metric));
            }
            seq
        }

        /// Convenience helper to record a gauge or counter metric stamped with `now_ns()`.
        pub fn emit_metric(
            &self,
            name: impl Into<String>,
            unit: impl Into<String>,
            kind: MetricKind,
            value: MetricValue,
            attributes: Vec<KeyValue>,
        ) -> u64 {
            self.record_metric(MetricPoint {
                seq: 0,
                name: name.into(),
                unit: unit.into(),
                kind,
                time_unix_nano: now_ns(),
                value,
                attributes,
            })
        }

        /// Returns recent spans, logs, and metrics (capped to `limit` per channel) plus ring & exporter stats.
        pub fn snapshot_json(&self, limit: usize) -> serde_json::Value {
            let g = self.ring.lock().expect("otel ring lock");
            let cap = limit.clamp(1, 2048);
            let spans: Vec<&SpanData> = g
                .spans()
                .iter()
                .rev()
                .take(cap)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let logs: Vec<&LogData> = g
                .logs()
                .iter()
                .rev()
                .take(cap)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let metrics: Vec<&MetricPoint> = g
                .metrics()
                .iter()
                .rev()
                .take(cap)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let stats = g.stats();
            let (exp_enabled, exp_sent, exp_dropped, exp_errors) = self
                .exporter
                .as_ref()
                .map(|e| (true, e.sent(), e.dropped(), e.errors()))
                .unwrap_or((false, 0, 0, 0));
            serde_json::json!({
                "service": self.resource.service_name,
                "version": self.resource.service_version,
                "seq": stats.last_seq,
                "spans": spans,
                "logs": logs,
                "metrics": metrics,
                "stats": {
                    "spans_total": stats.spans_total,
                    "logs_total": stats.logs_total,
                    "metrics_total": stats.metrics_total,
                    "buffered_spans": stats.buffered_spans,
                    "buffered_logs": stats.buffered_logs,
                    "buffered_metrics": stats.buffered_metrics,
                    "exporter_enabled": exp_enabled,
                    "exporter_sent": exp_sent,
                    "exporter_dropped": exp_dropped,
                    "exporter_errors": exp_errors,
                }
            })
        }

        /// Returns all signals whose monotonic `seq > after_seq`, ordered ascending.
        pub fn signals_since(&self, after_seq: u64) -> Vec<OtelSignal> {
            let g = self.ring.lock().expect("otel ring lock");
            g.signals_since(after_seq)
        }

        /// Returns current ring stats.
        pub fn stats(&self) -> RingStats {
            self.ring.lock().expect("otel ring lock").stats()
        }

        /// Flushes any queued background OTLP batches.
        pub fn force_flush(&self) {
            if let Some(ref exp) = self.exporter {
                exp.force_flush();
            }
        }

        /// Flushes and cleanly shuts down the background OTLP exporter.
        pub fn shutdown(&self) {
            if let Some(ref exp) = self.exporter {
                exp.shutdown();
            }
        }

        fn persist_signal(&self, sig: &OtelSignal) {
            let Some(ref path) = self.file_path else {
                return;
            };
            let Ok(_guard) = self.file_lock.lock() else {
                return;
            };
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(line) = serde_json::to_string(sig)
                && let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path)
            {
                let _ = writeln!(f, "{line}");
            }
            if fs::metadata(path).is_ok_and(|m| m.len() > MAX_PERSIST_BYTES) {
                self.compact_file(path);
            }
        }

        fn compact_file(&self, path: &Path) {
            let signals = {
                let g = self.ring.lock().expect("otel ring lock");
                g.signals_since(0)
            };
            let mut buf = String::new();
            for sig in signals {
                if let Ok(line) = serde_json::to_string(&sig) {
                    buf.push_str(&line);
                    buf.push('\n');
                }
            }
            let tmp = path.with_extension("jsonl.tmp");
            if fs::write(&tmp, buf).is_ok() {
                let _ = fs::rename(&tmp, path);
            }
        }
    }

    fn hydrate_from_file(path: &Path, ring: &mut OtelRing) {
        let Ok(raw) = fs::read_to_string(path) else {
            return;
        };
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(sig) = serde_json::from_str::<OtelSignal>(trimmed) {
                match sig {
                    OtelSignal::Span(s) => {
                        ring.push_span(s);
                    }
                    OtelSignal::Log(l) => {
                        ring.push_log(l);
                    }
                    OtelSignal::Metric(m) => {
                        ring.push_metric(m);
                    }
                }
            }
        }
    }
}

#[cfg(feature = "otel")]
pub use std_hub::{OtelHub, new_span_id, new_trace_id, now_ns};
