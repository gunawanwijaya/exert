//! Subprocess runner with continuous `Check` ready-queue dispatch, tag limits, live observers, and OTel tracing.

use crate::fsa::Session;
use crate::model::{BatchOut, CallReq, Envelope, ExertError, Handler};
#[cfg(feature = "otel")]
use crate::otel::{
    KeyValue, MetricKind, MetricValue, OtelHub, SeverityNumber, SpanKind, StatusCode, TraceContext,
    format_traceparent, new_span_id, new_trace_id, now_ns,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

fn strip_ansi(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0x1b && i + 1 < bytes.len() {
            match bytes[i + 1] {
                b'[' => {
                    i += 2;
                    while i < bytes.len() && !(0x40..=0x7e).contains(&bytes[i]) {
                        i += 1;
                    }
                    if i < bytes.len() {
                        i += 1;
                    }
                    continue;
                }
                b'(' => {
                    i = (i + 3).min(bytes.len());
                    continue;
                }
                _ => {}
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn split_lines(raw: &str) -> Vec<String> {
    strip_ansi(raw)
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect()
}

/// Executes a single [`CallReq`] subprocess with optional cooperative cancellation.
pub fn exec_call_cancellable(req: &CallReq, cancel: Option<&AtomicBool>) -> Envelope {
    let t0 = Instant::now();
    let (argv, cwd, env) = match &req.handler {
        Handler::Cmd { argv, cwd, env } => (argv, cwd, env),
        Handler::Op { op, .. } => {
            return Envelope::err(vec![ExertError::new(
                "E_HOST_OP_REQUIRED",
                Some(req.id.clone()),
                format!(
                    "node '{}' uses op '{op}', which must be handled by a host library/WASM runtime",
                    req.id
                ),
            )]);
        }
    };

    if argv.is_empty() {
        return Envelope::err(vec![ExertError::new(
            "E_EXEC_EMPTY",
            Some(req.id.clone()),
            "empty cmd argv",
        )]);
    }

    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Envelope::err(vec![ExertError::new(
            "E_CANCELLED",
            Some(req.id.clone()),
            format!("node '{}' cancelled before spawn", req.id),
        )]);
    }

    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..])
        .current_dir(cwd)
        .envs(env)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(if req.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return Envelope::err(vec![ExertError {
                code: String::from("E_EXEC_SPAWN"),
                id: Some(req.id.clone()),
                msg: vec![format!("failed to spawn '{}': {e}", argv[0])],
                detail: Some(Box::new(json!({
                    "argv": argv,
                    "cwd": cwd,
                    "elapsed_ms": t0.elapsed().as_millis() as u64,
                }))),
                hint: Some(format!(
                    "verify '{}' is installed and executable on PATH (or check cwd '{}')",
                    argv[0], cwd
                )),
            }]);
        }
    };

    if let Some(payload) = &req.stdin
        && let Some(mut stdin) = child.stdin.take()
    {
        let body = match payload {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        let _ = stdin.write_all(body.as_bytes());
    }

    let mut out_pipe = child.stdout.take();
    let mut err_pipe = child.stderr.take();
    let out_reader = thread::spawn(move || {
        let mut s = String::new();
        if let Some(mut p) = out_pipe.take() {
            let _ = p.read_to_string(&mut s);
        }
        s
    });
    let err_reader = thread::spawn(move || {
        let mut s = String::new();
        if let Some(mut p) = err_pipe.take() {
            let _ = p.read_to_string(&mut s);
        }
        s
    });

    let deadline = req.timeout_ms.map(|ms| t0 + Duration::from_millis(ms));
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_reader.join();
                    let _ = err_reader.join();
                    return Envelope::err(vec![ExertError::new(
                        "E_CANCELLED",
                        Some(req.id.clone()),
                        format!("node '{}' cancelled during execution", req.id),
                    )]);
                }
                if let Some(dl) = deadline
                    && Instant::now() >= dl
                {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_reader.join();
                    let _ = err_reader.join();
                    return Envelope::err(vec![ExertError {
                        code: String::from("E_EXEC_TIMEOUT"),
                        id: Some(req.id.clone()),
                        msg: vec![format!(
                            "command '{}' exceeded {}ms",
                            argv[0],
                            req.timeout_ms.unwrap_or(0)
                        )],
                        detail: Some(Box::new(json!({
                            "argv": argv,
                            "cwd": cwd,
                            "timeout_ms": req.timeout_ms,
                            "elapsed_ms": t0.elapsed().as_millis() as u64,
                        }))),
                        hint: Some(
                            "raise timeout_ms on the node or cap concurrency with meta.tag_limits / --limit".to_string(),
                        ),
                    }]);
                }
                thread::sleep(Duration::from_millis(2));
            }
            Err(e) => {
                let _ = out_reader.join();
                let _ = err_reader.join();
                return Envelope::err(vec![ExertError::new(
                    "E_EXEC_WAIT",
                    Some(req.id.clone()),
                    format!("wait failed: {e}"),
                )]);
            }
        }
    };

    let stdout_raw = out_reader.join().unwrap_or_default();
    let stderr_raw = err_reader.join().unwrap_or_default();
    let stdout_trim = stdout_raw.trim();

    if status.success() {
        if stdout_trim.is_empty() {
            return Envelope::ok(Value::Bool(true));
        }
        if let Ok(env) = serde_json::from_str::<Envelope>(stdout_trim) {
            return env;
        }
        if let Ok(val) = serde_json::from_str::<Value>(stdout_trim) {
            return Envelope::ok(val);
        }
        return Envelope::ok(Value::Array(
            split_lines(&stdout_raw)
                .into_iter()
                .map(Value::String)
                .collect(),
        ));
    }

    if let Ok(Envelope::Errors { errors }) = serde_json::from_str::<Envelope>(stdout_trim) {
        return Envelope::err(errors);
    }

    let mut lines = split_lines(&stderr_raw);
    lines.extend(split_lines(&stdout_raw));
    if lines.is_empty() {
        lines.push(format!(
            "command '{}' exited with status {}",
            argv[0],
            status.code().unwrap_or(-1)
        ));
    }
    Envelope::err(vec![ExertError {
        code: String::from("E_GATE_FAILED"),
        id: Some(req.id.clone()),
        msg: lines,
        detail: Some(Box::new(json!({
            "argv": argv,
            "cwd": cwd,
            "exit_code": status.code().unwrap_or(-1),
            "elapsed_ms": t0.elapsed().as_millis() as u64,
        }))),
        hint: None,
    }])
}

/// Executes a single [`CallReq`] subprocess.
pub fn exec_call(req: &CallReq) -> Envelope {
    exec_call_cancellable(req, None)
}

/// Drives a Sans-I/O [`Session`] sequentially via local subprocesses.
pub fn run_session(sess: Session) -> Envelope {
    run_session_jobs(sess, 1, None)
}

struct CallOutcome {
    id: String,
    env: Envelope,
    elapsed_ms: u64,
    #[cfg(feature = "otel")]
    start_ns: u64,
    #[cfg(feature = "otel")]
    end_ns: u64,
    #[cfg(feature = "otel")]
    span_id: String,
}

fn exec_timed(
    call: &CallReq,
    cancel: Option<&AtomicBool>,
    #[cfg(feature = "otel")] span_id: String,
) -> CallOutcome {
    #[cfg(feature = "otel")]
    let start_ns = now_ns();
    let t0 = Instant::now();
    let env = exec_call_cancellable(call, cancel);
    let elapsed_ms = t0.elapsed().as_millis() as u64;
    #[cfg(feature = "otel")]
    let end_ns = now_ns().max(start_ns);
    CallOutcome {
        id: call.id.clone(),
        env,
        elapsed_ms,
        #[cfg(feature = "otel")]
        start_ns,
        #[cfg(feature = "otel")]
        end_ns,
        #[cfg(feature = "otel")]
        span_id,
    }
}

fn stamp_elapsed_ms(mut env: Envelope, wall_ms: u64) -> Envelope {
    if let Envelope::Data {
        data: Value::Object(ref mut map),
    } = env
    {
        map.insert("elapsed_ms".to_string(), json!(wall_ms));
    }
    env
}

/// Maximum explicit worker threads allowed across CLI, HTTP, and MCP (`0` auto-sizes within `1..=MAX_JOBS`).
pub const MAX_JOBS: usize = 32;

/// Validates and resolves `jobs` (`0` = host CPU cores capped to `MAX_JOBS`, `1..=MAX_JOBS` = explicit, `> MAX_JOBS` = error).
pub fn resolve_jobs(raw: usize) -> Result<usize, ExertError> {
    if raw == 0 {
        Ok(thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(1)
            .clamp(1, MAX_JOBS))
    } else if raw <= MAX_JOBS {
        Ok(raw)
    } else {
        Err(
            ExertError::new("E_JOBS", None, format!("jobs={raw} exceeds max {MAX_JOBS}"))
                .with_hint(format!(
                    "pass 0 for CPU-core auto-sizing or an integer in 1..={MAX_JOBS}"
                )),
        )
    }
}

/// Parses a CLI `--limit <key>=<value>:<N>` override (`N` in `1..=MAX_JOBS`).
pub fn parse_tag_limit_arg(raw: &str) -> Result<(String, usize), ExertError> {
    let Some((key_val, raw_cap)) = raw.rsplit_once(':') else {
        return Err(ExertError::new(
            "E_TAG_LIMIT",
            None,
            format!("invalid --limit '{raw}': expected '<key>=<value>:<N>'"),
        )
        .with_hint("example: --limit speed=slow:1"));
    };
    let cap = raw_cap.parse::<usize>().map_err(|_| {
        ExertError::new(
            "E_TAG_LIMIT",
            None,
            format!("invalid --limit cap '{raw_cap}' in '{raw}': expected integer 1..={MAX_JOBS}"),
        )
        .with_hint("example: --limit speed=slow:1")
    })?;
    if !(1..=MAX_JOBS).contains(&cap) {
        return Err(ExertError::new(
            "E_TAG_LIMIT",
            None,
            format!("invalid --limit cap {cap} for '{key_val}': must be in 1..={MAX_JOBS}"),
        )
        .with_hint(format!(
            "pass an integer in 1..={MAX_JOBS}, e.g. --limit {key_val}:1"
        )));
    }
    if !key_val.contains('=') {
        return Err(ExertError::new(
            "E_TAG_LIMIT",
            None,
            format!("invalid --limit tag '{key_val}' in '{raw}': expected '<key>=<value>:<N>'"),
        )
        .with_hint("example: --limit speed=slow:1"));
    }
    Ok((key_val.to_string(), cap))
}

fn prepare_limits(
    sess: &Session,
    overrides: &BTreeMap<String, usize>,
) -> Result<Vec<(usize, usize)>, Vec<ExertError>> {
    let mut merged = sess.canon().tag_limits.clone();
    for (k, &v) in overrides {
        merged.insert(k.clone(), v);
    }
    if merged.is_empty() {
        return Ok(Vec::new());
    }
    sess.canon().resolve_tag_limits(&merged)
}

fn build_call_limits(
    sess: &Session,
    calls: &[CallReq],
    resolved_limits: &[(usize, usize)],
) -> Vec<Vec<usize>> {
    if resolved_limits.is_empty() {
        return Vec::new();
    }
    calls
        .iter()
        .map(|call| {
            let Some(bits) = sess.canon().record_tag_bits.get(&call.id) else {
                return Vec::new();
            };
            resolved_limits
                .iter()
                .enumerate()
                .filter_map(|(lim_idx, (bit, _))| bits.contains(*bit).then_some(lim_idx))
                .collect()
        })
        .collect()
}

/// Active running node snapshot emitted in lifecycle and heartbeat events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveNode {
    /// Executable node ID currently running.
    pub id: String,
    /// Wall-clock duration elapsed for this node in milliseconds.
    pub elapsed_ms: u64,
}

/// Real-time lifecycle event emitted by [`run_session_observed`] and [`run_session_traced_observed`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunEvent {
    /// Emitted before dispatching any calls.
    RunStart {
        /// Total executable nodes in `Check` mode (`None` for `Probe`/`Step`).
        total: Option<usize>,
        /// Maximum concurrent worker threads.
        max_workers: usize,
    },
    /// Emitted when a worker begins executing a node.
    NodeStart {
        /// Executable node ID.
        id: String,
        /// Count of completed node calls so far.
        done: usize,
        /// Total planned nodes in `Check` mode (`None` for `Probe`/`Step`).
        total: Option<usize>,
        /// Currently active nodes ordered by ID.
        active: Vec<ActiveNode>,
    },
    /// Emitted immediately when a node finishes (before waiting for other nodes).
    NodeDone {
        /// Executable node ID.
        id: String,
        /// True if the node returned `{ "data": ... }`.
        ok: bool,
        /// Node execution wall time in milliseconds.
        elapsed_ms: u64,
        /// Count of completed node calls including this one.
        done: usize,
        /// Total planned nodes in `Check` mode (`None` for `Probe`/`Step`).
        total: Option<usize>,
        /// Remaining active nodes ordered by ID.
        active: Vec<ActiveNode>,
        /// First error code when `ok == false`.
        error_code: Option<String>,
    },
    /// Emitted periodically while nodes remain in flight beyond the quiet threshold.
    Heartbeat {
        /// Total run elapsed wall time in milliseconds.
        elapsed_ms: u64,
        /// Count of completed node calls so far.
        done: usize,
        /// Total planned nodes in `Check` mode (`None` for `Probe`/`Step`).
        total: Option<usize>,
        /// Currently active nodes ordered by ID.
        active: Vec<ActiveNode>,
        /// Number of ready calls waiting on `max_workers` or `tag_limits`.
        waiting: usize,
    },
    /// Emitted once right before returning the final envelope.
    RunDone {
        /// True if the run envelope is `{ "data": ... }`.
        ok: bool,
        /// Total run elapsed wall time in milliseconds.
        elapsed_ms: u64,
        /// Count of completed node calls.
        done: usize,
        /// Total planned nodes in `Check` mode (`None` for `Probe`/`Step`).
        total: Option<usize>,
    },
}

/// Formats active nodes as a compact comma-separated status string (`x04_fuzz 12.0s, x04_cov 3.1s`).
pub fn format_active_nodes(active: &[ActiveNode]) -> String {
    active
        .iter()
        .map(|n| format!("{} {:.1}s", n.id, n.elapsed_ms as f64 / 1000.0))
        .collect::<Vec<_>>()
        .join(", ")
}

const QUIET_THRESHOLD: Duration = Duration::from_millis(500);
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(2);
const RECV_POLL_INTERVAL: Duration = Duration::from_millis(250);

fn active_snapshot(in_flight: &BTreeMap<String, Instant>) -> Vec<ActiveNode> {
    in_flight
        .iter()
        .map(|(id, started)| ActiveNode {
            id: id.clone(),
            elapsed_ms: started.elapsed().as_millis() as u64,
        })
        .collect()
}

#[cfg(feature = "otel")]
fn emit_node_telemetry(
    otel: &OtelHub,
    outcome: &CallOutcome,
    ids: (String, String, Option<String>),
) {
    let ok = outcome.env.is_ok();
    let status_msg = match &outcome.env {
        Envelope::Data { .. } => String::new(),
        Envelope::Errors { errors } => errors
            .first()
            .map(|e| format!("{}: {}", e.code, e.msg.join("; ")))
            .unwrap_or_default(),
    };
    let attrs = vec![
        KeyValue::str("exert.node_id", outcome.id.clone()),
        KeyValue::bool("exert.ok", ok),
        KeyValue::int("exert.elapsed_ms", outcome.elapsed_ms as i64),
    ];
    otel.emit_span_traced(
        ids,
        format!("exec.node.{}", outcome.id),
        SpanKind::Internal,
        (outcome.start_ns, outcome.end_ns),
        (
            if ok {
                StatusCode::Ok
            } else {
                StatusCode::Error
            },
            &status_msg,
        ),
        attrs.clone(),
    );
    otel.emit_metric(
        "exert.node.duration_ms",
        "ms",
        MetricKind::Gauge,
        MetricValue::Double(outcome.elapsed_ms as f64),
        attrs,
    );
}

/// Drives a Sans-I/O [`Session`] honoring `meta.tag_limits`.
pub fn run_session_jobs(sess: Session, jobs: usize, cancel: Option<&AtomicBool>) -> Envelope {
    run_session_observed(sess, jobs, &BTreeMap::new(), cancel, None)
}

/// Drives a Sans-I/O [`Session`] with continuous `Check` dispatch, `tag_limits`, and a live [`RunEvent`] observer.
pub fn run_session_observed(
    sess: Session,
    jobs: usize,
    overrides: &BTreeMap<String, usize>,
    cancel: Option<&AtomicBool>,
    observer: Option<&mut dyn FnMut(RunEvent)>,
) -> Envelope {
    #[cfg(feature = "otel")]
    {
        run_session_inner(sess, jobs, overrides, cancel, None, observer)
    }
    #[cfg(not(feature = "otel"))]
    {
        run_session_inner(sess, jobs, overrides, cancel, observer)
    }
}

/// Drives a Sans-I/O [`Session`] honoring `meta.tag_limits` and emits live per-node OTel telemetry.
#[cfg(feature = "otel")]
pub fn run_session_traced(
    sess: Session,
    jobs: usize,
    cancel: Option<&AtomicBool>,
    otel: &OtelHub,
) -> Envelope {
    run_session_traced_observed(sess, jobs, &BTreeMap::new(), cancel, otel, None)
}

/// Drives a Sans-I/O [`Session`] with continuous `Check` dispatch, `tag_limits`, live OTel emission, and a [`RunEvent`] observer.
#[cfg(feature = "otel")]
pub fn run_session_traced_observed(
    sess: Session,
    jobs: usize,
    overrides: &BTreeMap<String, usize>,
    cancel: Option<&AtomicBool>,
    otel: &OtelHub,
    observer: Option<&mut dyn FnMut(RunEvent)>,
) -> Envelope {
    run_session_traced_with_parent(sess, jobs, overrides, cancel, (otel, None), observer)
}

/// Drives a Sans-I/O [`Session`] with continuous `Check` dispatch, `tag_limits`, live OTel emission correlated to an optional W3C parent trace, and a [`RunEvent`] observer.
#[cfg(feature = "otel")]
pub fn run_session_traced_with_parent(
    sess: Session,
    jobs: usize,
    overrides: &BTreeMap<String, usize>,
    cancel: Option<&AtomicBool>,
    trace: (&OtelHub, Option<&TraceContext>),
    observer: Option<&mut dyn FnMut(RunEvent)>,
) -> Envelope {
    run_session_inner(sess, jobs, overrides, cancel, Some(trace), observer)
}

fn run_session_inner(
    mut sess: Session,
    jobs: usize,
    overrides: &BTreeMap<String, usize>,
    cancel: Option<&AtomicBool>,
    #[cfg(feature = "otel")] otel_ctx: Option<(&OtelHub, Option<&TraceContext>)>,
    mut observer: Option<&mut dyn FnMut(RunEvent)>,
) -> Envelope {
    #[cfg(feature = "otel")]
    let (otel, run_trace) = match otel_ctx {
        Some((hub, parent)) => {
            let (trace_id, parent_span_id, trace_flags) = match parent {
                Some(ctx) => (
                    ctx.trace_id.clone(),
                    Some(ctx.span_id.clone()),
                    ctx.trace_flags,
                ),
                None => (new_trace_id(), None, 0x01),
            };
            (Some(hub), Some((trace_id, parent_span_id, trace_flags)))
        }
        None => (None, None),
    };
    let max_workers = jobs.max(1);
    let resolved_limits = match prepare_limits(&sess, overrides) {
        Ok(l) => l,
        Err(errs) => return Envelope::err(errs),
    };
    let total_count = sess.check_total_nodes();
    let wall_t0 = Instant::now();
    let mut last_heartbeat = wall_t0;
    let mut done_count = 0usize;
    let mut ready: Vec<(CallReq, Vec<usize>)> = Vec::new();
    let mut in_flight: BTreeMap<String, Instant> = BTreeMap::new();
    let mut active_counts = vec![0usize; resolved_limits.len()];

    if let Some(obs) = observer.as_mut() {
        (**obs)(RunEvent::RunStart {
            total: total_count,
            max_workers,
        });
    }

    let final_env = thread::scope(|scope| {
        enum WorkerMsg {
            Done(Vec<usize>, CallOutcome),
            Panicked(Vec<usize>, String),
        }
        let (tx, rx) = mpsc::channel::<WorkerMsg>();
        loop {
            match sess.next_ready_calls() {
                BatchOut::Calls { calls } => {
                    if !calls.is_empty() {
                        let lims = build_call_limits(&sess, &calls, &resolved_limits);
                        if lims.is_empty() {
                            ready.extend(calls.into_iter().map(|c| (c, Vec::new())));
                        } else {
                            ready.extend(calls.into_iter().zip(lims));
                        }
                    }
                }
                BatchOut::Done { result } => break result,
            }

            let mut idx = 0usize;
            while in_flight.len() < max_workers && idx < ready.len() {
                let can_run = ready[idx]
                    .1
                    .iter()
                    .all(|&lim_idx| active_counts[lim_idx] < resolved_limits[lim_idx].1);
                if !can_run {
                    idx += 1;
                    continue;
                }
                #[allow(unused_mut)]
                let (mut call, lim_indices) = ready.remove(idx);
                for &lim_idx in &lim_indices {
                    active_counts[lim_idx] += 1;
                }
                #[cfg(feature = "otel")]
                let node_span_id = if let Some((ref trace_id, _, trace_flags)) = run_trace {
                    let sid = new_span_id();
                    if let Handler::Cmd { env, .. } = &mut call.handler {
                        env.entry(String::from("TRACEPARENT"))
                            .or_insert_with(|| format_traceparent(trace_id, &sid, trace_flags));
                    }
                    sid
                } else {
                    String::new()
                };
                let id = call.id.clone();
                in_flight.insert(id.clone(), Instant::now());
                if let Some(obs) = observer.as_mut() {
                    (**obs)(RunEvent::NodeStart {
                        id,
                        done: done_count,
                        total: total_count,
                        active: active_snapshot(&in_flight),
                    });
                }
                let tx_w = tx.clone();
                scope.spawn(move || {
                    let node_id = call.id.clone();
                    let msg = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        exec_timed(
                            &call,
                            cancel,
                            #[cfg(feature = "otel")]
                            node_span_id,
                        )
                    })) {
                        Ok(outcome) => WorkerMsg::Done(lim_indices, outcome),
                        Err(_) => WorkerMsg::Panicked(lim_indices, node_id),
                    };
                    let _ = tx_w.send(msg);
                });
            }

            if in_flight.is_empty() {
                break Envelope::err(vec![ExertError::new(
                    "E_SCHEDULER_STALL",
                    None,
                    "ready calls remain queued with zero active workers",
                )]);
            }

            loop {
                match rx.recv_timeout(RECV_POLL_INTERVAL) {
                    Ok(WorkerMsg::Panicked(lim_indices, id)) => {
                        in_flight.remove(&id);
                        for lim_idx in lim_indices {
                            active_counts[lim_idx] = active_counts[lim_idx].saturating_sub(1);
                        }
                        done_count += 1;
                        return Envelope::err(vec![ExertError::new(
                            "E_WORKER_PANIC",
                            Some(id.clone()),
                            format!("worker panicked while executing '{id}'"),
                        )]);
                    }
                    Ok(WorkerMsg::Done(lim_indices, outcome)) => {
                        in_flight.remove(&outcome.id);
                        for lim_idx in lim_indices {
                            active_counts[lim_idx] = active_counts[lim_idx].saturating_sub(1);
                        }
                        done_count += 1;
                        #[cfg(feature = "otel")]
                        if let (Some(hub), Some((trace_id, parent_span_id, _))) =
                            (otel, run_trace.as_ref())
                        {
                            emit_node_telemetry(
                                hub,
                                &outcome,
                                (
                                    trace_id.clone(),
                                    outcome.span_id.clone(),
                                    parent_span_id.clone(),
                                ),
                            );
                        }
                        let ok = outcome.env.is_ok();
                        let error_code = match &outcome.env {
                            Envelope::Data { .. } => None,
                            Envelope::Errors { errors } => errors.first().map(|e| e.code.clone()),
                        };
                        if let Some(obs) = observer.as_mut() {
                            (**obs)(RunEvent::NodeDone {
                                id: outcome.id.clone(),
                                ok,
                                elapsed_ms: outcome.elapsed_ms,
                                done: done_count,
                                total: total_count,
                                active: active_snapshot(&in_flight),
                                error_code,
                            });
                        }
                        if let Err(e) =
                            sess.resume_timed(&outcome.id, outcome.env, Some(outcome.elapsed_ms))
                        {
                            return Envelope::err(vec![e]);
                        }
                        last_heartbeat = Instant::now();
                        break;
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        if wall_t0.elapsed() >= QUIET_THRESHOLD
                            && last_heartbeat.elapsed() >= HEARTBEAT_INTERVAL
                        {
                            let active = active_snapshot(&in_flight);
                            let elapsed_ms = wall_t0.elapsed().as_millis() as u64;
                            #[cfg(feature = "otel")]
                            if let Some(hub) = otel {
                                let summary = format_active_nodes(&active);
                                hub.emit_log(
                                    SeverityNumber::Info,
                                    format!("running: {summary}"),
                                    vec![
                                        KeyValue::int("exert.elapsed_ms", elapsed_ms as i64),
                                        KeyValue::int("exert.done", done_count as i64),
                                        KeyValue::int("exert.waiting", ready.len() as i64),
                                    ],
                                );
                            }
                            if let Some(obs) = observer.as_mut() {
                                (**obs)(RunEvent::Heartbeat {
                                    elapsed_ms,
                                    done: done_count,
                                    total: total_count,
                                    active,
                                    waiting: ready.len(),
                                });
                            }
                            last_heartbeat = Instant::now();
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => {
                        return Envelope::err(vec![ExertError::new(
                            "E_WORKER_PANIC",
                            None,
                            "worker channel disconnected before run completed",
                        )]);
                    }
                }
            }
        }
    });

    let wall_ms = wall_t0.elapsed().as_millis() as u64;
    if let Some(obs) = observer.as_mut() {
        (**obs)(RunEvent::RunDone {
            ok: final_env.is_ok(),
            elapsed_ms: wall_ms,
            done: done_count,
            total: total_count,
        });
    }
    stamp_elapsed_ms(final_env, wall_ms)
}
