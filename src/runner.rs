//! Native subprocess executor driving [`crate::Session`] for `cmd` handlers.

use crate::fsa::Session;
use crate::model::{CallReq, Envelope, ExertError, Handler, StepOut};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    for next in chars.by_ref() {
                        if ('@'..='~').contains(&next) {
                            break;
                        }
                    }
                }
                Some('(' | ')') => {
                    chars.next();
                    chars.next();
                }
                _ => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn split_clean_lines(raw: &[u8]) -> Vec<String> {
    strip_ansi(&String::from_utf8_lossy(raw))
        .lines()
        .map(|l| l.trim_end_matches('\r').to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// Executes a single [`CallReq`] natively via `std::process::Command`.
pub fn exec_call(call: &CallReq) -> Envelope {
    exec_call_cancellable(call, &AtomicBool::new(false))
}

/// Executes a single [`CallReq`] natively, terminating the child if `cancel` flips to `true`.
pub fn exec_call_cancellable(call: &CallReq, cancel: &AtomicBool) -> Envelope {
    if cancel.load(Ordering::Relaxed) {
        return Envelope::err(vec![ExertError::new(
            "E_CANCELLED",
            Some(call.id.clone()),
            "execution cancelled before spawn",
        )]);
    }
    let Handler::Cmd { argv, cwd } = &call.handler else {
        return Envelope::err(vec![ExertError::new(
            "E_HOST_OP_REQUIRED",
            Some(call.id.clone()),
            "node uses host 'op' handler; run via Rust lib, FFI, or WASM host",
        )]);
    };

    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..])
        .current_dir(cwd)
        .env("NO_COLOR", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if call.stdin.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return Envelope::err(vec![ExertError::new(
                "E_EXEC_SPAWN",
                Some(call.id.clone()),
                format!("failed to spawn '{}': {e}", argv[0]),
            )]);
        }
    };

    if let Some(payload) = &call.stdin
        && let Some(mut stdin) = child.stdin.take()
    {
        let bytes = match payload {
            Value::String(s) => s.as_bytes().to_vec(),
            other => serde_json::to_vec(other).unwrap_or_default(),
        };
        let _ = stdin.write_all(&bytes);
    }

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let deadline = call
        .timeout_ms
        .map(|ms| Instant::now() + Duration::from_millis(ms));

    let (wait_res, out_bytes, err_bytes) = std::thread::scope(|s| {
        let out_t = s.spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut r) = stdout_pipe.take() {
                let _ = r.read_to_end(&mut buf);
            }
            buf
        });
        let err_t = s.spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut r) = stderr_pipe.take() {
                let _ = r.read_to_end(&mut buf);
            }
            buf
        });

        let wait_res = loop {
            match child.try_wait() {
                Ok(Some(st)) => break Ok(st),
                Ok(None) => {
                    if cancel.load(Ordering::Relaxed) {
                        let _ = child.kill();
                        let _ = child.wait();
                        break Err(ExertError::new(
                            "E_CANCELLED",
                            Some(call.id.clone()),
                            "execution cancelled by client",
                        ));
                    }
                    if deadline.is_some_and(|d| Instant::now() >= d) {
                        let _ = child.kill();
                        let _ = child.wait();
                        break Err(ExertError::new(
                            "E_EXEC_TIMEOUT",
                            Some(call.id.clone()),
                            format!("timed out after {} ms", call.timeout_ms.unwrap_or(0)),
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) => {
                    break Err(ExertError::new(
                        "E_EXEC_WAIT",
                        Some(call.id.clone()),
                        format!("wait failed: {e}"),
                    ));
                }
            }
        };

        let out_bytes = out_t.join().unwrap_or_default();
        let err_bytes = err_t.join().unwrap_or_default();
        (wait_res, out_bytes, err_bytes)
    });

    let exit = match wait_res {
        Ok(st) => st,
        Err(err) => return Envelope::err(vec![err]),
    };

    let out_str = strip_ansi(&String::from_utf8_lossy(&out_bytes));
    let trimmed = out_str.trim();

    if exit.success() {
        if let Ok(env) = serde_json::from_str::<Envelope>(trimmed) {
            return env;
        }
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            return Envelope::ok(val);
        }
        let lines = split_clean_lines(&out_bytes);
        return Envelope::ok(json!(lines));
    }

    if let Ok(env @ Envelope::Errors { .. }) = serde_json::from_str::<Envelope>(trimmed) {
        return env;
    }

    let mut msg = split_clean_lines(&err_bytes);
    msg.extend(split_clean_lines(&out_bytes));
    if msg.is_empty() {
        msg.push(format!(
            "command '{}' exited with {:?}",
            argv.join(" "),
            exit.code()
        ));
    }
    Envelope::err(vec![ExertError {
        code: String::from("E_GATE_FAILED"),
        id: Some(call.id.clone()),
        msg,
        detail: Some(json!({ "exit_code": exit.code() })),
    }])
}

/// Drives a [`Session`] to completion using [`exec_call`].
pub fn run_session(session: Session) -> Envelope {
    run_session_with_hooks(session, &AtomicBool::new(false), |_, _| {})
}

/// Drives a [`Session`] with cancellation checks and per-node progress callbacks.
pub fn run_session_with_hooks<F>(
    mut session: Session,
    cancel: &AtomicBool,
    mut on_step: F,
) -> Envelope
where
    F: FnMut(usize, &str),
{
    let mut done_count = 0usize;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Envelope::err(vec![ExertError::new(
                "E_CANCELLED",
                None,
                "session cancelled by client",
            )]);
        }
        match session.next_action() {
            StepOut::Call { call } => {
                let env = exec_call_cancellable(&call, cancel);
                done_count += 1;
                on_step(done_count, &call.id);
                if let Err(err) = session.resume(&call.id, env) {
                    return Envelope::err(vec![err]);
                }
            }
            StepOut::Done { result } => return result,
        }
    }
}
