//! MCP server (`exert serve`): cancel-aware `--stdio` and Streamable HTTP (`--http`).

pub mod admin_api;
pub mod auth;
pub mod env_store;
pub mod http;
pub mod mcp_rpc;
pub mod mcp_tools;
pub mod mcp_upstream;
pub mod session;

use crate::model::{Envelope, ExertError};
use crate::serve::http::{bind_http_listener, serve_http_loop};
use crate::serve::mcp_rpc::{dispatch_rpc, req_id_key};
use crate::serve::session::SessionHub;
use serde_json::{Value, json};
use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;

/// Configuration for `exert serve`.
#[derive(Debug, Clone, Default)]
pub struct ServeConfig {
    /// Canon file/folder specs from `-f`.
    pub files: Vec<String>,
    /// Optional explicit `.exert.env` path override from `--env-file`.
    pub env_file: Option<PathBuf>,
    /// Force HTTP+SSE mode.
    pub http: bool,
    /// Force stdio JSON-RPC 2.0 mode.
    pub stdio: bool,
    /// Optional explicit loopback port (`0` = ephemeral).
    pub port: Option<u16>,
}

fn is_valid_env_key(k: &str) -> bool {
    let mut chars = k.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_uppercase() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Executes `exert auth <session|passwd|token>` subcommands and returns a JSON [`Envelope`].
pub fn run_auth_cli(args: &[String]) -> Result<Value, ExertError> {
    let Some(sub) = args.first().map(String::as_str) else {
        return Err(ExertError::new(
            "E_CLI",
            None,
            "expected auth subcommand: session | passwd | token",
        ));
    };

    let mut actor: Option<String> = None;
    let mut env_key: Option<String> = None;
    let mut env_file = PathBuf::from(".exert.env");
    let mut password_stdin = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--env" => {
                i += 1;
                env_key =
                    Some(args.get(i).cloned().ok_or_else(|| {
                        ExertError::new("E_CLI", None, "expected KEY after --env")
                    })?);
            }
            "--env-file" => {
                i += 1;
                let p = args.get(i).ok_or_else(|| {
                    ExertError::new("E_CLI", None, "expected PATH after --env-file")
                })?;
                env_file = PathBuf::from(p);
            }
            "--password-stdin" => {
                password_stdin = true;
            }
            flag if flag.starts_with('-') => {
                return Err(ExertError::new(
                    "E_CLI",
                    None,
                    format!("unknown auth flag '{flag}'"),
                ));
            }
            pos if actor.is_none() && (sub == "passwd" || sub == "token") => {
                actor = Some(pos.to_string());
            }
            extra => {
                return Err(ExertError::new(
                    "E_CLI",
                    None,
                    format!("unexpected positional argument '{extra}'"),
                ));
            }
        }
        i += 1;
    }

    let Some(key) = env_key else {
        return Err(ExertError::new(
            "E_CLI",
            None,
            "explicit --env <ENV_KEY> is required (no implicit env names)",
        ));
    };
    if !is_valid_env_key(&key) {
        return Err(ExertError::new(
            "E_INVALID_ENV_KEY",
            Some(key.clone()),
            format!("env key '{key}' must match ^[A-Z_][A-Z0-9_]*$"),
        ));
    }

    match sub {
        "session" => {
            let raw_key = auth::generate_session_key();
            let hex_key = hex_encode(&raw_key);
            env_store::upsert_env_file(&env_file, &key, &hex_key)
                .map_err(|m| ExertError::new("E_IO", Some(env_file.display().to_string()), m))?;
            Ok(json!({
                "subcommand": "session",
                "env_file": env_file.display().to_string(),
                "env_key": key,
                "mode": "0600",
                "jsonl_hint": { "kind": "meta", "session_env": key }
            }))
        }
        "passwd" => {
            let Some(actor_id) = actor else {
                return Err(ExertError::new(
                    "E_CLI",
                    None,
                    "exert auth passwd requires <ACTOR_ID> and --env <ENV_KEY>",
                ));
            };
            let password = if password_stdin {
                let mut buf = String::new();
                io::stdin()
                    .read_to_string(&mut buf)
                    .map_err(|e| ExertError::new("E_IO", Some("stdin".into()), e.to_string()))?;
                buf.trim_end_matches(['\r', '\n']).to_string()
            } else if let Ok(pw) = std::env::var("EXERT_NEW_PASSWORD") {
                pw
            } else {
                return Err(ExertError::new(
                    "E_CLI",
                    Some(actor_id),
                    "provide password via --password-stdin or EXERT_NEW_PASSWORD env var",
                ));
            };
            if password.len() < 8 {
                return Err(ExertError::new(
                    "E_AUTH_WEAK_PASSWORD",
                    Some(actor_id),
                    "password must be at least 8 characters",
                ));
            }
            let phc = auth::hash_password(&password)
                .map_err(|m| ExertError::new("E_AUTH_KDF", Some(actor_id.clone()), m))?;
            env_store::upsert_env_file(&env_file, &key, &phc)
                .map_err(|m| ExertError::new("E_IO", Some(env_file.display().to_string()), m))?;
            Ok(json!({
                "subcommand": "passwd",
                "actor": actor_id,
                "env_file": env_file.display().to_string(),
                "env_key": key,
                "mode": "0600",
                "jsonl_hint": {
                    "kind": "actor",
                    "id": actor_id,
                    "roles": ["role.admin"],
                    "kdf_env": key
                }
            }))
        }
        "token" => {
            let Some(actor_id) = actor else {
                return Err(ExertError::new(
                    "E_CLI",
                    None,
                    "exert auth token requires <ACTOR_ID> and --env <ENV_KEY>",
                ));
            };
            let (plain_token, sha256_hex) = auth::generate_agent_token();
            env_store::upsert_env_file(&env_file, &key, &sha256_hex)
                .map_err(|m| ExertError::new("E_IO", Some(env_file.display().to_string()), m))?;
            Ok(json!({
                "subcommand": "token",
                "actor": actor_id,
                "token": plain_token,
                "env_file": env_file.display().to_string(),
                "env_key": key,
                "mode": "0600",
                "jsonl_hint": {
                    "kind": "actor",
                    "id": actor_id,
                    "roles": ["role.agent"],
                    "token_env": key
                }
            }))
        }
        other => Err(ExertError::new(
            "E_CLI",
            None,
            format!("unknown auth subcommand '{other}' (expected session | passwd | token)"),
        )),
    }
}

/// Formats an [`Envelope`] JSON line for CLI output.
#[doc(hidden)]
pub fn format_auth_envelope(res: Result<Value, ExertError>) -> (String, bool) {
    match res {
        Ok(val) => (
            serde_json::to_string(&Envelope::ok(val)).unwrap_or_default(),
            true,
        ),
        Err(err) => (
            serde_json::to_string(&Envelope::err(vec![err])).unwrap_or_default(),
            false,
        ),
    }
}

/// Helper to check whether `env_file` exists on disk.
#[doc(hidden)]
pub fn env_file_exists(p: &Path) -> bool {
    p.is_file()
}

/// Runs the cancel-aware sequential `--stdio` JSON-RPC 2.0 loop.
#[doc(hidden)]
pub fn run_stdio_loop(hub: Arc<SessionHub>) -> Result<(), String> {
    let (tx, rx) = mpsc::channel::<Value>();
    let hub_reader = Arc::clone(&hub);

    let reader = thread::spawn(move || {
        let stdin = io::stdin();
        for line in stdin.lock().lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            if msg.get("method").and_then(Value::as_str) == Some("notifications/cancelled") {
                if let Some(target_id) = msg.get("params").and_then(|p| p.get("requestId")) {
                    hub_reader.trigger_cancel(&req_id_key(target_id));
                }
                continue;
            }
            if tx.send(msg).is_err() {
                break;
            }
        }
    });

    let stdout = io::stdout();
    for msg in rx {
        let outcome = dispatch_rpc(&hub, "stdio", &msg);
        let mut out = stdout.lock();
        for n in outcome.notifications {
            if let Ok(line) = serde_json::to_string(&n) {
                let _ = writeln!(out, "{line}");
            }
        }
        if let Some(resp) = outcome.response
            && let Ok(line) = serde_json::to_string(&resp)
        {
            let _ = writeln!(out, "{line}");
        }
        let _ = out.flush();
    }

    let _ = reader.join();
    Ok(())
}

/// Entry point for `exert serve`.
pub fn run_serve(cfg: ServeConfig) -> Result<(), String> {
    let hub = SessionHub::open_with_env(cfg.files, cfg.env_file).map_err(|errs| {
        serde_json::to_string(&json!({ "errors": errs })).unwrap_or_else(|_| "open failed".into())
    })?;

    let use_stdio = cfg.stdio || (!cfg.http && !io::stdin().is_terminal());
    if use_stdio {
        return run_stdio_loop(hub);
    }

    let port = cfg.port.or_else(|| {
        std::env::var("EXERT_PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
    });
    let (listener, addr) = bind_http_listener(port)?;
    let canon = hub.canon_snapshot();
    println!(
        "{}",
        json!({
            "data": {
                "transport": "http",
                "url": format!("http://{addr}"),
                "admin": format!("http://{addr}/admin"),
                "mcp": format!("http://{addr}/mcp"),
                "auth_required": !canon.actors.is_empty(),
                "actors": canon.actors.len(),
                "env_file": hub.env_file.display().to_string(),
                "fingerprint": canon.fingerprint
            }
        })
    );
    serve_http_loop(hub, listener);
    Ok(())
}
