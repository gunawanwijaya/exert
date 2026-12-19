//! Zero-dependency `#![no_std]` bounded OpenTelemetry ring buffer (`OtelRing`).

use super::{
    InstrumentationScope, LogData, MetricPoint, OtelSignal, ResourceInfo, SpanData,
    otlp::{encode_logs_json, encode_metrics_json, encode_traces_json},
};
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Cumulative and live buffer counts for [`OtelRing`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "lite", derive(serde::Serialize, serde::Deserialize))]
pub struct RingStats {
    /// Highest monotonic sequence number assigned so far.
    pub last_seq: u64,
    /// Total spans ever pushed.
    pub spans_total: u64,
    /// Total logs ever pushed.
    pub logs_total: u64,
    /// Total metrics ever pushed.
    pub metrics_total: u64,
    /// Current buffered span count.
    pub buffered_spans: usize,
    /// Current buffered log count.
    pub buffered_logs: usize,
    /// Current buffered metric count.
    pub buffered_metrics: usize,
}

/// Bounded Sans-I/O ring buffer for spans, logs, and metrics (`#![no_std]` + `alloc`).
#[derive(Debug, Clone)]
pub struct OtelRing {
    capacity: usize,
    next_seq: u64,
    spans_total: u64,
    logs_total: u64,
    metrics_total: u64,
    spans: VecDeque<SpanData>,
    logs: VecDeque<LogData>,
    metrics: VecDeque<MetricPoint>,
}

impl Default for OtelRing {
    fn default() -> Self {
        Self::with_capacity(2048)
    }
}

impl OtelRing {
    /// Creates a bounded ring retaining up to `capacity` records per signal channel.
    pub fn with_capacity(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            capacity: cap,
            next_seq: 1,
            spans_total: 0,
            logs_total: 0,
            metrics_total: 0,
            spans: VecDeque::with_capacity(cap.min(256)),
            logs: VecDeque::with_capacity(cap.min(256)),
            metrics: VecDeque::with_capacity(cap.min(256)),
        }
    }

    /// Pushes a completed span, evicting the oldest if at capacity, and returns its assigned sequence ID.
    pub fn push_span(&mut self, mut span: SpanData) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        span.seq = seq;
        if self.spans.len() >= self.capacity {
            self.spans.pop_front();
        }
        self.spans.push_back(span);
        self.spans_total += 1;
        seq
    }

    /// Pushes a structured log entry, evicting the oldest if at capacity, and returns its assigned sequence ID.
    pub fn push_log(&mut self, mut log: LogData) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        log.seq = seq;
        if self.logs.len() >= self.capacity {
            self.logs.pop_front();
        }
        self.logs.push_back(log);
        self.logs_total += 1;
        seq
    }

    /// Pushes a metric datapoint, evicting the oldest if at capacity, and returns its assigned sequence ID.
    pub fn push_metric(&mut self, mut metric: MetricPoint) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        metric.seq = seq;
        if self.metrics.len() >= self.capacity {
            self.metrics.pop_front();
        }
        self.metrics.push_back(metric);
        self.metrics_total += 1;
        seq
    }

    /// Returns buffered spans oldest-first.
    pub fn spans(&self) -> &VecDeque<SpanData> {
        &self.spans
    }

    /// Returns buffered logs oldest-first.
    pub fn logs(&self) -> &VecDeque<LogData> {
        &self.logs
    }

    /// Returns buffered metrics oldest-first.
    pub fn metrics(&self) -> &VecDeque<MetricPoint> {
        &self.metrics
    }

    /// Clears all buffered signals while preserving monotonic sequence numbers.
    pub fn clear(&mut self) {
        self.spans.clear();
        self.logs.clear();
        self.metrics.clear();
    }

    /// Returns all buffered signals with `seq > after_seq`, sorted ascending by `seq`.
    pub fn signals_since(&self, after_seq: u64) -> Vec<OtelSignal> {
        let mut tagged: Vec<(u64, OtelSignal)> = Vec::new();
        for s in &self.spans {
            if s.seq > after_seq {
                tagged.push((s.seq, OtelSignal::Span(s.clone())));
            }
        }
        for l in &self.logs {
            if l.seq > after_seq {
                tagged.push((l.seq, OtelSignal::Log(l.clone())));
            }
        }
        for m in &self.metrics {
            if m.seq > after_seq {
                tagged.push((m.seq, OtelSignal::Metric(m.clone())));
            }
        }
        tagged.sort_by_key(|(seq, _)| *seq);
        tagged.into_iter().map(|(_, s)| s).collect()
    }

    /// Returns current ring stats.
    pub fn stats(&self) -> RingStats {
        RingStats {
            last_seq: self.next_seq.saturating_sub(1),
            spans_total: self.spans_total,
            logs_total: self.logs_total,
            metrics_total: self.metrics_total,
            buffered_spans: self.spans.len(),
            buffered_logs: self.logs.len(),
            buffered_metrics: self.metrics.len(),
        }
    }

    /// Encodes all buffered spans as an OTLP/HTTP JSON `/v1/traces` batch.
    pub fn encode_otlp_traces(
        &self,
        resource: &ResourceInfo,
        scope: &InstrumentationScope,
    ) -> String {
        let slice: Vec<SpanData> = self.spans.iter().cloned().collect();
        encode_traces_json(&slice, resource, scope)
    }

    /// Encodes all buffered logs as an OTLP/HTTP JSON `/v1/logs` batch.
    pub fn encode_otlp_logs(
        &self,
        resource: &ResourceInfo,
        scope: &InstrumentationScope,
    ) -> String {
        let slice: Vec<LogData> = self.logs.iter().cloned().collect();
        encode_logs_json(&slice, resource, scope)
    }

    /// Encodes all buffered metrics as an OTLP/HTTP JSON `/v1/metrics` batch.
    pub fn encode_otlp_metrics(
        &self,
        resource: &ResourceInfo,
        scope: &InstrumentationScope,
    ) -> String {
        let slice: Vec<MetricPoint> = self.metrics.iter().cloned().collect();
        encode_metrics_json(&slice, resource, scope)
    }

    /// Encodes a zero-dependency bundle containing OTLP traces, logs, metrics, and ring stats (ideal for WASM host OPFS/D1 snapshots).
    pub fn encode_host_bundle_json(
        &self,
        resource: &ResourceInfo,
        scope: &InstrumentationScope,
    ) -> String {
        let st = self.stats();
        let traces = self.encode_otlp_traces(resource, scope);
        let logs = self.encode_otlp_logs(resource, scope);
        let metrics = self.encode_otlp_metrics(resource, scope);
        format!(
            "{{\"stats\":{{\"last_seq\":{},\"spans_total\":{},\"logs_total\":{},\"metrics_total\":{},\"buffered_spans\":{},\"buffered_logs\":{},\"buffered_metrics\":{}}},\"traces\":{traces},\"logs\":{logs},\"metrics\":{metrics}}}",
            st.last_seq,
            st.spans_total,
            st.logs_total,
            st.metrics_total,
            st.buffered_spans,
            st.buffered_logs,
            st.buffered_metrics,
        )
    }
}
