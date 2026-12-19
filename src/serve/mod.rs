//! MCP 2025-11-25 server (`--stdio` / bounded `--http`), embedded Admin Workbench, and `exert auth` CLI.

pub mod admin_api;
pub mod auth;
pub mod env_store;
pub mod http;
pub mod mcp_rpc;
pub mod mcp_tools;
pub mod mcp_upstream;
pub mod session;
pub mod stdio;

use crate::model::{Envelope, ExertError};
use auth::{generate_agent_token, generate_session_key, hash_password, to_hex};
use env_store::{is_valid_env_key, upsert_env_file};
use http::{bind_http_listener, serve_http_loop};
use serde_json::{Value, json};
use session::SessionHub;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

/// Runtime configuration for `exert serve`.
#[derive(Debug, Clone)]
pub struct ServeConfig {
    /// Rule `.jsonl` files or directories to load.
    pub files: Vec<String>,
    /// Enable stdio JSON-RPC transport.
    pub stdio: bool,
    /// Enable loopback HTTP transport (`/mcp` + `/admin`).
    pub http: bool,
    /// Optional TCP port for HTTP transport (default `7437`).
    pub port: Option<u16>,
    /// Optional explicit `.exert.env` path.
    pub env_file: Option<String>,
}

/// Starts the configured `exert serve` transports.
pub fn run_serve(cfg: ServeConfig) -> Result<(), Vec<ExertError>> {
    let hub = SessionHub::open_with_env(cfg.files, cfg.env_file.map(PathBuf::from))?;

    if cfg.http && cfg.stdio {
        let (listener, addr) = bind_http_listener(cfg.port).map_err(|e| vec![e])?;
        eprintln!("exert admin & mcp http listening on http://{addr}/admin");
        let hub_http = Arc::clone(&hub);
        thread::spawn(move || serve_http_loop(hub_http, listener));
        stdio::serve_stdio_loop(&hub);
        hub.otel.shutdown();
        return Ok(());
    }

    if cfg.http {
        let (listener, addr) = bind_http_listener(cfg.port).map_err(|e| vec![e])?;
        eprintln!("exert admin & mcp http listening on http://{addr}/admin");
        serve_http_loop(Arc::clone(&hub), listener);
        hub.otel.shutdown();
        return Ok(());
    }

    stdio::serve_stdio_loop(&hub);
    hub.otel.shutdown();
    Ok(())
}

/// Returns `true` if `path` exists as a file on disk.
pub fn env_file_exists(path: &Path) -> bool {
    path.is_file()
}

/// Formats a `run_auth_cli` result into a JSON `{ data }` XOR `{ errors }` line and boolean success flag.
pub fn format_auth_envelope(res: Result<Value, Vec<ExertError>>) -> (String, bool) {
    match res {
        Ok(data) => (
            serde_json::to_string(&Envelope::ok(data)).unwrap_or_default(),
            true,
        ),
        Err(errs) => (
            serde_json::to_string(&Envelope::err(errs)).unwrap_or_default(),
            false,
        ),
    }
}

/// Executes `exert auth <session|passwd|token>` credential provisioning into `0600` `.exert.env`.
pub fn run_auth_cli(args: &[String]) -> Result<Value, Vec<ExertError>> {
    let Some(sub) = args.first().map(String::as_str) else {
        return Err(vec![ExertError::new(
            "E_CLI",
            None,
            "exert auth requires a subcommand: session | passwd | token",
        )]);
    };

    let mut env_key: Option<String> = None;
    let mut env_file = PathBuf::from(".exert.env");
    let mut password_stdin = false;
    let mut positional: Vec<String> = Vec::new();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--env" => {
                i += 1;
                env_key = args.get(i).cloned();
            }
            "--env-file" => {
                i += 1;
                if let Some(p) = args.get(i) {
                    env_file = PathBuf::from(p);
                }
            }
            "--password-stdin" => password_stdin = true,
            flag if flag.starts_with('-') => {
                return Err(vec![ExertError::new(
                    "E_CLI",
                    None,
                    format!("unknown auth flag '{flag}'"),
                )]);
            }
            val => positional.push(val.to_string()),
        }
        i += 1;
    }

    let Some(key) = env_key else {
        return Err(vec![ExertError::new(
            "E_CLI",
            None,
            "exert auth requires --env <UPPERCASE_ENV_KEY>",
        )]);
    };
    if !is_valid_env_key(&key) {
        return Err(vec![ExertError::new(
            "E_INVALID_ENV_KEY",
            Some(key.clone()),
            format!("env key '{key}' must match ^[A-Z_][A-Z0-9_]*$"),
        )]);
    }

    match sub {
        "session" => {
            let secret_hex = to_hex(&generate_session_key());
            upsert_env_file(&env_file, &key, &secret_hex).map_err(|e| vec![e])?;
            Ok(json!({
                "env_key": key,
                "env_file": env_file.display().to_string(),
                "mode": "0600"
            }))
        }
        "token" => {
            let Some(actor) = positional.first() else {
                return Err(vec![ExertError::new(
                    "E_CLI",
                    None,
                    "exert auth token requires <actor_id>",
                )]);
            };
            let (raw_tok, digest) = generate_agent_token();
            upsert_env_file(&env_file, &key, &digest).map_err(|e| vec![e])?;
            Ok(json!({
                "actor": actor,
                "env_key": key,
                "env_file": env_file.display().to_string(),
                "token": raw_tok,
                "sha256": digest
            }))
        }
        "passwd" => {
            let Some(actor) = positional.first() else {
                return Err(vec![ExertError::new(
                    "E_CLI",
                    None,
                    "exert auth passwd requires <actor_id>",
                )]);
            };
            if !password_stdin {
                return Err(vec![ExertError::new(
                    "E_CLI",
                    None,
                    "exert auth passwd requires --password-stdin in non-interactive mode",
                )]);
            }
            let mut raw = String::new();
            io::stdin().read_to_string(&mut raw).map_err(|e| {
                vec![ExertError::new(
                    "E_IO",
                    None,
                    format!("failed reading password from stdin: {e}"),
                )]
            })?;
            let pw = raw.trim_end_matches(['\r', '\n']);
            if pw.len() < 8 {
                return Err(vec![ExertError::new(
                    "E_AUTH_PASSWORD",
                    Some(actor.clone()),
                    "password must be at least 8 characters",
                )]);
            }
            let phc = hash_password(pw).map_err(|e| vec![e])?;
            upsert_env_file(&env_file, &key, &phc).map_err(|e| vec![e])?;
            Ok(json!({
                "actor": actor,
                "env_key": key,
                "env_file": env_file.display().to_string(),
                "algorithm": "argon2id"
            }))
        }
        other => Err(vec![ExertError::new(
            "E_CLI",
            None,
            format!("unknown auth subcommand '{other}' (expected session | passwd | token)"),
        )]),
    }
}
