//! Subprocess runner with parallel Kahn wave execution (`-j`), ANSI stripping, cancellation, and OTel tracing.

use crate::fsa::Session;
use crate::model::{BatchOut, CallReq, Envelope, ExertError, Handler};
#[cfg(feature = "otel")]
use crate::otel::{KeyValue, MetricKind, MetricValue, OtelHub, SpanKind, StatusCode, now_ns};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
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
}

fn exec_timed(call: &CallReq, cancel: Option<&AtomicBool>) -> CallOutcome {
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

/// Drives a Sans-I/O [`Session`] across parallel Kahn waves honoring `meta.tag_limits`.
pub fn run_session_jobs(sess: Session, jobs: usize, cancel: Option<&AtomicBool>) -> Envelope {
    run_session_jobs_with_limits(sess, jobs, &BTreeMap::new(), cancel)
}

/// Drives a Sans-I/O [`Session`] across parallel Kahn waves with runtime `tag_limits` overrides.
pub fn run_session_jobs_with_limits(
    mut sess: Session,
    jobs: usize,
    overrides: &BTreeMap<String, usize>,
    cancel: Option<&AtomicBool>,
) -> Envelope {
    let max_workers = jobs.max(1);
    let resolved_limits = match prepare_limits(&sess, overrides) {
        Ok(l) => l,
        Err(errs) => return Envelope::err(errs),
    };
    let wall_t0 = Instant::now();
    loop {
        match sess.next_ready_batch() {
            BatchOut::Calls { calls } => {
                let call_limits = build_call_limits(&sess, &calls, &resolved_limits);
                let outcomes =
                    execute_wave(&calls, max_workers, &resolved_limits, &call_limits, cancel);
                for outcome in outcomes {
                    if let Err(e) =
                        sess.resume_timed(&outcome.id, outcome.env, Some(outcome.elapsed_ms))
                    {
                        return Envelope::err(vec![e]);
                    }
                }
            }
            BatchOut::Done { result } => {
                return stamp_elapsed_ms(result, wall_t0.elapsed().as_millis() as u64);
            }
        }
    }
}

/// Drives a Sans-I/O [`Session`] across parallel Kahn waves honoring `meta.tag_limits` and emits OTel telemetry.
#[cfg(feature = "otel")]
pub fn run_session_traced(
    sess: Session,
    jobs: usize,
    cancel: Option<&AtomicBool>,
    otel: &OtelHub,
) -> Envelope {
    run_session_traced_with_limits(sess, jobs, &BTreeMap::new(), cancel, otel)
}

/// Drives a Sans-I/O [`Session`] with runtime `tag_limits` overrides and records real `exec.node` spans & metrics.
#[cfg(feature = "otel")]
pub fn run_session_traced_with_limits(
    mut sess: Session,
    jobs: usize,
    overrides: &BTreeMap<String, usize>,
    cancel: Option<&AtomicBool>,
    otel: &OtelHub,
) -> Envelope {
    let max_workers = jobs.max(1);
    let resolved_limits = match prepare_limits(&sess, overrides) {
        Ok(l) => l,
        Err(errs) => return Envelope::err(errs),
    };
    let wall_t0 = Instant::now();
    loop {
        match sess.next_ready_batch() {
            BatchOut::Calls { calls } => {
                let call_limits = build_call_limits(&sess, &calls, &resolved_limits);
                let outcomes =
                    execute_wave(&calls, max_workers, &resolved_limits, &call_limits, cancel);
                for outcome in outcomes {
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
                    otel.emit_span(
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
                    if let Err(e) =
                        sess.resume_timed(&outcome.id, outcome.env, Some(outcome.elapsed_ms))
                    {
                        return Envelope::err(vec![e]);
                    }
                }
            }
            BatchOut::Done { result } => {
                return stamp_elapsed_ms(result, wall_t0.elapsed().as_millis() as u64);
            }
        }
    }
}

struct LimitedState {
    pending: Vec<usize>,
    active_counts: Vec<usize>,
}

fn execute_wave(
    calls: &[CallReq],
    max_workers: usize,
    resolved_limits: &[(usize, usize)],
    call_limits: &[Vec<usize>],
    cancel: Option<&AtomicBool>,
) -> Vec<CallOutcome> {
    if max_workers <= 1 || calls.len() <= 1 {
        return calls.iter().map(|c| exec_timed(c, cancel)).collect();
    }

    let workers = max_workers.min(calls.len());
    let mut indexed: Vec<(usize, CallOutcome)> = if resolved_limits.is_empty() {
        let next = AtomicUsize::new(0);
        thread::scope(|scope| {
            let handles: Vec<_> = (0..workers)
                .map(|_| {
                    scope.spawn(|| {
                        let mut local = Vec::new();
                        loop {
                            let idx = next.fetch_add(1, Ordering::Relaxed);
                            if idx >= calls.len() {
                                break;
                            }
                            local.push((idx, exec_timed(&calls[idx], cancel)));
                        }
                        local
                    })
                })
                .collect();
            let mut all = Vec::with_capacity(calls.len());
            for h in handles {
                all.extend(h.join().expect("wave worker thread panicked"));
            }
            all
        })
    } else {
        let state = Mutex::new(LimitedState {
            pending: (0..calls.len()).collect(),
            active_counts: vec![0; resolved_limits.len()],
        });
        let cvar = Condvar::new();
        thread::scope(|scope| {
            let handles: Vec<_> = (0..workers)
                .map(|_| {
                    scope.spawn(|| {
                        let mut local = Vec::new();
                        loop {
                            let pick = {
                                let mut st = state.lock().expect("wave scheduler lock");
                                loop {
                                    if let Some(pos) = st.pending.iter().position(|&idx| {
                                        call_limits[idx].iter().all(|&lim_idx| {
                                            st.active_counts[lim_idx] < resolved_limits[lim_idx].1
                                        })
                                    }) {
                                        let idx = st.pending.remove(pos);
                                        for &lim_idx in &call_limits[idx] {
                                            st.active_counts[lim_idx] += 1;
                                        }
                                        break Some(idx);
                                    }
                                    if st.pending.is_empty() {
                                        break None;
                                    }
                                    st = cvar.wait(st).expect("wave scheduler wait");
                                }
                            };
                            let Some(idx) = pick else { break };
                            let outcome = exec_timed(&calls[idx], cancel);
                            {
                                let mut st = state.lock().expect("wave scheduler lock");
                                for &lim_idx in &call_limits[idx] {
                                    st.active_counts[lim_idx] =
                                        st.active_counts[lim_idx].saturating_sub(1);
                                }
                                cvar.notify_all();
                            }
                            local.push((idx, outcome));
                        }
                        local
                    })
                })
                .collect();
            let mut all = Vec::with_capacity(calls.len());
            for h in handles {
                all.extend(h.join().expect("wave worker thread panicked"));
            }
            all
        })
    };
    indexed.sort_unstable_by_key(|(idx, _)| *idx);
    indexed.into_iter().map(|(_, out)| out).collect()
}
