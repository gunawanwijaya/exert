use std::collections::VecDeque;
use std::sync::Mutex;

use serde::Serialize;

use super::{
    LogData, LogProcessor, MetricPoint, MetricProcessor, OtlpStatus, SpanData, SpanProcessor,
    TelemetryQuery,
};

/// Delta snapshot of buffered telemetry signals and OTLP exporter status.
#[derive(Clone, Debug, Serialize)]
pub struct RingSnapshot {
    pub cursor_ns: u64,
    pub otlp: OtlpStatus,
    pub metrics: Vec<MetricPoint>,
    pub spans: Vec<SpanData>,
    pub logs: Vec<LogData>,
}

/// Bounded in-memory ring buffer backing `/admin/sse` and `/admin/telemetry/buffer`.
pub struct RingTelemetry {
    max_metrics: usize,
    max_spans: usize,
    max_logs: usize,
    metrics: Mutex<VecDeque<MetricPoint>>,
    spans: Mutex<VecDeque<SpanData>>,
    logs: Mutex<VecDeque<LogData>>,
}

impl Default for RingTelemetry {
    fn default() -> Self {
        Self::with_capacities(2048, 512, 512)
    }
}

impl RingTelemetry {
    pub fn with_capacities(max_metrics: usize, max_spans: usize, max_logs: usize) -> Self {
        Self {
            max_metrics: max_metrics.max(1),
            max_spans: max_spans.max(1),
            max_logs: max_logs.max(1),
            metrics: Mutex::new(VecDeque::with_capacity(max_metrics.min(256))),
            spans: Mutex::new(VecDeque::with_capacity(max_spans.min(128))),
            logs: Mutex::new(VecDeque::with_capacity(max_logs.min(128))),
        }
    }

    pub fn snapshot(&self, since_ns: u64, otlp: OtlpStatus) -> RingSnapshot {
        let metrics = self.query_metrics(since_ns);
        let spans = self.query_spans(since_ns);
        let logs = self.query_logs(since_ns);

        let mut cursor_ns = since_ns;
        for m in &metrics {
            cursor_ns = cursor_ns.max(m.ts_ns);
        }
        for s in &spans {
            cursor_ns = cursor_ns.max(s.end_ns);
        }
        for l in &logs {
            cursor_ns = cursor_ns.max(l.ts_ns);
        }

        RingSnapshot {
            cursor_ns,
            otlp,
            metrics,
            spans,
            logs,
        }
    }
}

fn push_bounded<T>(q: &Mutex<VecDeque<T>>, cap: usize, item: T) {
    if let Ok(mut guard) = q.lock() {
        if guard.len() >= cap {
            guard.pop_front();
        }
        guard.push_back(item);
    }
}

impl SpanProcessor for RingTelemetry {
    fn on_end(&self, span: &SpanData) {
        push_bounded(&self.spans, self.max_spans, span.clone());
    }
}

impl LogProcessor for RingTelemetry {
    fn emit(&self, record: &LogData) {
        push_bounded(&self.logs, self.max_logs, record.clone());
    }
}

impl MetricProcessor for RingTelemetry {
    fn record(&self, point: &MetricPoint) {
        push_bounded(&self.metrics, self.max_metrics, point.clone());
    }
}

impl TelemetryQuery for RingTelemetry {
    fn query_metrics(&self, since_ns: u64) -> Vec<MetricPoint> {
        self.metrics
            .lock()
            .map(|g| g.iter().filter(|m| m.ts_ns > since_ns).cloned().collect())
            .unwrap_or_default()
    }

    fn query_spans(&self, since_ns: u64) -> Vec<SpanData> {
        self.spans
            .lock()
            .map(|g| g.iter().filter(|s| s.end_ns > since_ns).cloned().collect())
            .unwrap_or_default()
    }

    fn query_logs(&self, since_ns: u64) -> Vec<LogData> {
        self.logs
            .lock()
            .map(|g| g.iter().filter(|l| l.ts_ns > since_ns).cloned().collect())
            .unwrap_or_default()
    }
}
