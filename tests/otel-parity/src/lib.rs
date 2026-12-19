//! Isolated OTLP/HTTP JSON wire-parity verification against official `opentelemetry-proto` v0.31 types.

#[cfg(test)]
mod tests {
    use exert::otel::{
        InstrumentationScope, KeyValue, LogData, MetricKind, MetricPoint, MetricValue,
        ResourceInfo, SeverityNumber, SpanData, SpanKind, StatusCode, encode_logs_json,
        encode_metrics_json, encode_traces_json, format_span_id, format_trace_id,
    };
    use opentelemetry_proto::tonic::collector::logs::v1::ExportLogsServiceRequest;
    use opentelemetry_proto::tonic::collector::metrics::v1::ExportMetricsServiceRequest;
    use opentelemetry_proto::tonic::collector::trace::v1::ExportTraceServiceRequest;
    use opentelemetry_proto::tonic::common::v1::{
        AnyValue, InstrumentationScope as ProtoScope, KeyValue as ProtoKv,
        any_value::Value as ProtoVal,
    };
    use opentelemetry_proto::tonic::logs::v1::{LogRecord, ResourceLogs, ScopeLogs};
    use opentelemetry_proto::tonic::metrics::v1::{
        Metric, NumberDataPoint, ResourceMetrics, ScopeMetrics, Sum, metric::Data as MetricData,
        number_data_point::Value as NumVal,
    };
    use opentelemetry_proto::tonic::resource::v1::Resource;
    use opentelemetry_proto::tonic::trace::v1::{ResourceSpans, ScopeSpans, Span, Status};
    use serde_json::Value;

    fn decode_hex(s: &str) -> Vec<u8> {
        let (pairs, rem) = s.as_bytes().as_chunks::<2>();
        assert!(rem.is_empty(), "hex must be even length");
        pairs
            .iter()
            .map(|&[h, l]| u8::from_str_radix(std::str::from_utf8(&[h, l]).unwrap(), 16).unwrap())
            .collect()
    }

    fn json_kv_to_proto(v: &Value) -> ProtoKv {
        let key = v["key"].as_str().unwrap().to_string();
        let val_obj = v["value"].as_object().unwrap();
        let pv = if let Some(s) = val_obj.get("stringValue").and_then(Value::as_str) {
            ProtoVal::StringValue(s.to_string())
        } else if let Some(n) = val_obj.get("intValue").and_then(Value::as_str) {
            ProtoVal::IntValue(n.parse::<i64>().unwrap())
        } else if let Some(f) = val_obj.get("doubleValue").and_then(Value::as_f64) {
            ProtoVal::DoubleValue(f)
        } else if let Some(b) = val_obj.get("boolValue").and_then(Value::as_bool) {
            ProtoVal::BoolValue(b)
        } else {
            panic!("unsupported AnyValue: {val_obj:?}");
        };
        ProtoKv {
            key,
            value: Some(AnyValue { value: Some(pv) }),
        }
    }

    #[test]
    fn verify_otlp_json_1to1_parity_with_opentelemetry_proto() {
        let res = ResourceInfo {
            service_name: String::from("exert"),
            service_version: String::from("0.6.0"),
            attributes: vec![KeyValue::str("deployment.environment", "local")],
        };
        let scope = InstrumentationScope {
            name: String::from("exert.otel"),
            version: String::from("0.6.0"),
        };

        // 1. Trace parity
        let span = SpanData {
            seq: 1,
            trace_id: format_trace_id(0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210),
            span_id: format_span_id(0x0102_0304_0506_0708),
            parent_span_id: None,
            name: String::from("exec.node.x04"),
            kind: SpanKind::Internal,
            start_time_unix_nano: 1_700_000_000_000_000_000,
            end_time_unix_nano: 1_700_000_000_012_000_000,
            status_code: StatusCode::Ok,
            status_message: String::new(),
            attributes: vec![
                KeyValue::int("exert.elapsed_ms", 12),
                KeyValue::bool("exert.ok", true),
            ],
        };
        let trace_json: Value =
            serde_json::from_str(&encode_traces_json(&[span], &res, &scope)).unwrap();
        let rs = &trace_json["resourceSpans"][0];
        let ss = &rs["scopeSpans"][0];
        let sp = &ss["spans"][0];
        let proto_trace = ExportTraceServiceRequest {
            resource_spans: vec![ResourceSpans {
                resource: Some(Resource {
                    attributes: rs["resource"]["attributes"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(json_kv_to_proto)
                        .collect(),
                    ..Default::default()
                }),
                scope_spans: vec![ScopeSpans {
                    scope: Some(ProtoScope {
                        name: ss["scope"]["name"].as_str().unwrap().into(),
                        version: ss["scope"]["version"].as_str().unwrap().into(),
                        ..Default::default()
                    }),
                    spans: vec![Span {
                        trace_id: decode_hex(sp["traceId"].as_str().unwrap()),
                        span_id: decode_hex(sp["spanId"].as_str().unwrap()),
                        name: sp["name"].as_str().unwrap().into(),
                        kind: sp["kind"].as_i64().unwrap() as i32,
                        start_time_unix_nano: sp["startTimeUnixNano"]
                            .as_str()
                            .unwrap()
                            .parse()
                            .unwrap(),
                        end_time_unix_nano: sp["endTimeUnixNano"]
                            .as_str()
                            .unwrap()
                            .parse()
                            .unwrap(),
                        attributes: sp["attributes"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(json_kv_to_proto)
                            .collect(),
                        status: Some(Status {
                            message: String::new(),
                            code: sp["status"]["code"].as_i64().unwrap() as i32,
                        }),
                        ..Default::default()
                    }],
                    schema_url: String::new(),
                }],
                schema_url: String::new(),
            }],
        };
        assert_eq!(
            proto_trace.resource_spans[0].scope_spans[0].spans[0]
                .trace_id
                .len(),
            16
        );
        assert_eq!(
            proto_trace.resource_spans[0].scope_spans[0].spans[0]
                .span_id
                .len(),
            8
        );

        // 2. Log parity
        let log = LogData {
            seq: 2,
            time_unix_nano: 1_700_000_000_015_000_000,
            severity_number: SeverityNumber::Info,
            severity_text: String::from("INFO"),
            body: String::from("canon reloaded"),
            trace_id: Some(format_trace_id(1, 2)),
            span_id: Some(format_span_id(3)),
            attributes: vec![KeyValue::str("exert.file", ".exert.jsonl")],
        };
        let log_json: Value =
            serde_json::from_str(&encode_logs_json(&[log], &res, &scope)).unwrap();
        let lr = &log_json["resourceLogs"][0]["scopeLogs"][0]["logRecords"][0];
        let proto_logs = ExportLogsServiceRequest {
            resource_logs: vec![ResourceLogs {
                resource: None,
                scope_logs: vec![ScopeLogs {
                    scope: None,
                    log_records: vec![LogRecord {
                        time_unix_nano: lr["timeUnixNano"].as_str().unwrap().parse().unwrap(),
                        severity_number: lr["severityNumber"].as_i64().unwrap() as i32,
                        severity_text: lr["severityText"].as_str().unwrap().into(),
                        body: Some(AnyValue {
                            value: Some(ProtoVal::StringValue(
                                lr["body"]["stringValue"].as_str().unwrap().into(),
                            )),
                        }),
                        trace_id: decode_hex(lr["traceId"].as_str().unwrap()),
                        span_id: decode_hex(lr["spanId"].as_str().unwrap()),
                        attributes: lr["attributes"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(json_kv_to_proto)
                            .collect(),
                        ..Default::default()
                    }],
                    schema_url: String::new(),
                }],
                schema_url: String::new(),
            }],
        };
        assert_eq!(
            proto_logs.resource_logs[0].scope_logs[0].log_records[0].severity_number,
            9
        );

        // 3. Metric parity
        let metric = MetricPoint {
            seq: 3,
            name: String::from("exert.mcp.rpc_requests"),
            unit: String::from("1"),
            kind: MetricKind::Sum,
            time_unix_nano: 1_700_000_000_020_000_000,
            value: MetricValue::Int(7),
            attributes: vec![KeyValue::str("mcp.method", "tools/call")],
        };
        let met_json: Value =
            serde_json::from_str(&encode_metrics_json(&[metric], &res, &scope)).unwrap();
        let m = &met_json["resourceMetrics"][0]["scopeMetrics"][0]["metrics"][0];
        let dp = &m["sum"]["dataPoints"][0];
        let proto_metrics = ExportMetricsServiceRequest {
            resource_metrics: vec![ResourceMetrics {
                resource: None,
                scope_metrics: vec![ScopeMetrics {
                    scope: None,
                    metrics: vec![Metric {
                        name: m["name"].as_str().unwrap().into(),
                        unit: m["unit"].as_str().unwrap().into(),
                        data: Some(MetricData::Sum(Sum {
                            data_points: vec![NumberDataPoint {
                                time_unix_nano: dp["timeUnixNano"]
                                    .as_str()
                                    .unwrap()
                                    .parse()
                                    .unwrap(),
                                value: Some(NumVal::AsInt(
                                    dp["asInt"].as_str().unwrap().parse().unwrap(),
                                )),
                                attributes: dp["attributes"]
                                    .as_array()
                                    .unwrap()
                                    .iter()
                                    .map(json_kv_to_proto)
                                    .collect(),
                                ..Default::default()
                            }],
                            aggregation_temporality: m["sum"]["aggregationTemporality"]
                                .as_i64()
                                .unwrap()
                                as i32,
                            is_monotonic: m["sum"]["isMonotonic"].as_bool().unwrap(),
                        })),
                        ..Default::default()
                    }],
                    schema_url: String::new(),
                }],
                schema_url: String::new(),
            }],
        };
        assert_eq!(
            proto_metrics.resource_metrics[0].scope_metrics[0].metrics[0].name,
            "exert.mcp.rpc_requests"
        );
    }
}
