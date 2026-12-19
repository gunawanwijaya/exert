//! Subprocess runner with parallel Kahn wave execution (`-j`), ANSI stripping, cancellation, and OTel tracing.

use crate::fsa::Session;
use crate::model::{BatchOut, CallReq, Envelope, ExertError, Handler};
#[cfg(feature = "otel")]
use crate::otel::{KeyValue, MetricKind, MetricValue, OtelHub, SpanKind, StatusCode, now_ns};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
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
                detail: Some(json!({
                    "argv": argv,
                    "cwd": cwd,
                    "elapsed_ms": t0.elapsed().as_millis() as u64,
                })),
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
                        detail: Some(json!({
                            "argv": argv,
                            "cwd": cwd,
                            "timeout_ms": req.timeout_ms,
                            "elapsed_ms": t0.elapsed().as_millis() as u64,
                        })),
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
        detail: Some(json!({
            "argv": argv,
            "cwd": cwd,
            "exit_code": status.code().unwrap_or(-1),
            "elapsed_ms": t0.elapsed().as_millis() as u64,
        })),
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

/// Drives a Sans-I/O [`Session`] across parallel Kahn waves with up to `jobs` concurrent subprocesses.
pub fn run_session_jobs(mut sess: Session, jobs: usize, cancel: Option<&AtomicBool>) -> Envelope {
    let max_workers = jobs.max(1);
    loop {
        match sess.next_ready_batch() {
            BatchOut::Calls { calls } => {
                let outcomes = execute_wave(&calls, max_workers, cancel);
                for (id, env, elapsed_ms) in outcomes {
                    if let Err(e) = sess.resume_timed(&id, env, Some(elapsed_ms)) {
                        return Envelope::err(vec![e]);
                    }
                }
            }
            BatchOut::Done { result } => return result,
        }
    }
}

/// Drives a Sans-I/O [`Session`] across parallel Kahn waves and records real `exec.node` spans & metrics into `otel`.
#[cfg(feature = "otel")]
pub fn run_session_traced(
    mut sess: Session,
    jobs: usize,
    cancel: Option<&AtomicBool>,
    otel: &OtelHub,
) -> Envelope {
    let max_workers = jobs.max(1);
    loop {
        match sess.next_ready_batch() {
            BatchOut::Calls { calls } => {
                let wave_start_ns = now_ns();
                let outcomes = execute_wave(&calls, max_workers, cancel);
                for (id, env, elapsed_ms) in outcomes {
                    let end_ns = now_ns();
                    let start_ns = end_ns
                        .saturating_sub(elapsed_ms.saturating_mul(1_000_000))
                        .max(wave_start_ns.min(end_ns));
                    let ok = env.is_ok();
                    let status_msg = match &env {
                        Envelope::Data { .. } => String::new(),
                        Envelope::Errors { errors } => errors
                            .first()
                            .map(|e| format!("{}: {}", e.code, e.msg.join("; ")))
                            .unwrap_or_default(),
                    };
                    let attrs = vec![
                        KeyValue::str("exert.node_id", id.clone()),
                        KeyValue::bool("exert.ok", ok),
                        KeyValue::int("exert.elapsed_ms", elapsed_ms as i64),
                    ];
                    otel.emit_span(
                        format!("exec.node.{id}"),
                        SpanKind::Internal,
                        (start_ns, end_ns),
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
                        MetricValue::Double(elapsed_ms as f64),
                        attrs,
                    );
                    if let Err(e) = sess.resume_timed(&id, env, Some(elapsed_ms)) {
                        return Envelope::err(vec![e]);
                    }
                }
            }
            BatchOut::Done { result } => return result,
        }
    }
}

fn execute_wave(
    calls: &[CallReq],
    max_workers: usize,
    cancel: Option<&AtomicBool>,
) -> Vec<(String, Envelope, u64)> {
    if max_workers <= 1 || calls.len() <= 1 {
        return calls
            .iter()
            .map(|c| {
                let t0 = Instant::now();
                let env = exec_call_cancellable(c, cancel);
                (c.id.clone(), env, t0.elapsed().as_millis() as u64)
            })
            .collect();
    }

    let mut out = Vec::with_capacity(calls.len());
    for chunk in calls.chunks(max_workers) {
        let mut results: Vec<(String, Envelope, u64)> = thread::scope(|scope| {
            let handles: Vec<_> = chunk
                .iter()
                .map(|call| {
                    scope.spawn(move || {
                        let t0 = Instant::now();
                        let env = exec_call_cancellable(call, cancel);
                        (call.id.clone(), env, t0.elapsed().as_millis() as u64)
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("wave worker thread panicked"))
                .collect()
        });
        out.append(&mut results);
    }
    out
}
