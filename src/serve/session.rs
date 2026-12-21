//! Shared `SessionHub` coordinating canon hot-reload, multi-file CAS saves, OTel ring, RBAC, and SSE replay.

use crate::canon::{Canon, SourceDoc, stage_disabled_row};
use crate::model::ExertError;
use crate::otel::{KeyValue, OtelHub, SeverityNumber};
use crate::runner::RunEvent;
use crate::serve::auth::{
    actor_allows, actor_allows_probe, actor_allows_step, actor_allows_tool, generate_session_key,
    now_unix_secs, sign_session, to_hex, verify_password, verify_session, verify_token,
};
use crate::serve::env_store::EnvStore;
use crate::serve::mcp_upstream::UpstreamPool;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::Duration;

const SESSION_TTL_SECS: u64 = 12 * 3600;
const MAX_SSE_REPLAY: usize = 256;

struct RunRing {
    next_seq: u64,
    events: VecDeque<(u64, String)>,
}

/// RFC 5424 / MCP logging severity levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    /// Debug messages.
    Debug = 0,
    /// Informational messages.
    Info = 1,
    /// Normal but significant conditions.
    Notice = 2,
    /// Warning conditions.
    Warning = 3,
    /// Error conditions.
    Error = 4,
    /// Critical conditions.
    Critical = 5,
    /// Action must be taken immediately.
    Alert = 6,
    /// System is unusable.
    Emergency = 7,
}

impl LogLevel {
    /// Parses an MCP `logging/setLevel` string.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "debug" => Some(Self::Debug),
            "info" => Some(Self::Info),
            "notice" => Some(Self::Notice),
            "warning" => Some(Self::Warning),
            "error" => Some(Self::Error),
            "critical" => Some(Self::Critical),
            "alert" => Some(Self::Alert),
            "emergency" => Some(Self::Emergency),
            _ => None,
        }
    }
}

fn collect_jsonl_files(path: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if path.is_file() {
        out.push(path.to_path_buf());
        return Ok(());
    }
    if path.is_dir() {
        let mut entries: Vec<PathBuf> = fs::read_dir(path)
            .map_err(|e| format!("cannot read dir '{}': {e}", path.display()))?
            .filter_map(|e| e.ok().map(|d| d.path()))
            .collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                collect_jsonl_files(&p, out)?;
            } else if p.extension().is_some_and(|e| e == "jsonl") {
                out.push(p);
            }
        }
        return Ok(());
    }
    Err(format!("rule path '{}' not found", path.display()))
}

fn file_root_str(path: &Path) -> String {
    path.parent()
        .map(|d| {
            let s = d.to_string_lossy().to_string();
            if s.is_empty() { String::from(".") } else { s }
        })
        .unwrap_or_else(|| String::from("."))
}

fn parse_raw_files(raw_files: &[(String, String)]) -> Result<Canon, Vec<ExertError>> {
    let owned_roots: Vec<String> = raw_files
        .iter()
        .map(|(p, _)| file_root_str(Path::new(p)))
        .collect();
    let docs: Vec<SourceDoc<'_>> = raw_files
        .iter()
        .zip(owned_roots.iter())
        .map(|((name, content), root)| SourceDoc {
            name: name.as_str(),
            root: root.as_str(),
            content: content.as_str(),
        })
        .collect();
    Canon::parse_sources(&docs)
}

/// Thread-safe server state shared across stdio, HTTP, MCP, and Admin Workbench handlers.
pub struct SessionHub {
    /// Per-process CSRF token required on mutating `/admin/*` requests.
    pub csrf_token: String,
    /// OpenTelemetry ring & exporter hub.
    pub otel: Arc<OtelHub>,
    /// Active HTTP worker connection count (bounded by `http.rs`).
    pub active_conns: AtomicUsize,
    /// Active SSE stream count (bounded by `http.rs`).
    pub active_sse: AtomicUsize,
    canon: RwLock<Canon>,
    raw_files: RwLock<Vec<(String, String)>>,
    root_dir: PathBuf,
    env_path: PathBuf,
    explicit_env: bool,
    env_store: RwLock<EnvStore>,
    upstreams: RwLock<UpstreamPool>,
    log_levels: Mutex<BTreeMap<String, LogLevel>>,
    subscriptions: Mutex<BTreeMap<String, BTreeSet<String>>>,
    cancels: Mutex<BTreeMap<String, Arc<AtomicBool>>>,
    sse_events: Mutex<VecDeque<(u64, String)>>,
    next_event_id: AtomicU64,
    sse_notify: Condvar,
    closed_sessions: Mutex<VecDeque<String>>,
    run_ring: Mutex<RunRing>,
    run_notify: Condvar,
}

impl SessionHub {
    /// Opens one or more `.jsonl` files or directories using default `.exert.env` alongside the primary file.
    pub fn open(files: Vec<String>) -> Result<Arc<Self>, Vec<ExertError>> {
        Self::open_with_env(files, None)
    }

    /// Opens one or more `.jsonl` files or directories with an optional explicit `.exert.env` path.
    pub fn open_with_env(
        files: Vec<String>,
        env_file: Option<PathBuf>,
    ) -> Result<Arc<Self>, Vec<ExertError>> {
        let specs = if files.is_empty() {
            vec![String::from(".exert.jsonl")]
        } else {
            files
        };

        let mut paths = Vec::new();
        for spec in &specs {
            let mut found = Vec::new();
            collect_jsonl_files(Path::new(spec), &mut found)
                .map_err(|e| vec![ExertError::new("E_IO", Some(spec.clone()), e)])?;
            if found.is_empty() {
                return Err(vec![ExertError::new(
                    "E_IO",
                    Some(spec.clone()),
                    "no .jsonl files found",
                )]);
            }
            paths.extend(found);
        }

        let mut raw_files = Vec::with_capacity(paths.len());
        for p in &paths {
            let content = fs::read_to_string(p).map_err(|e| {
                vec![ExertError::new(
                    "E_IO",
                    Some(p.display().to_string()),
                    format!("failed reading '{}': {e}", p.display()),
                )]
            })?;
            raw_files.push((p.display().to_string(), content));
        }

        let canon = parse_raw_files(&raw_files)?;
        canon.validate()?;

        let first_path = &paths[0];
        let root_dir = first_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let explicit_env = env_file.is_some();
        let env_path = env_file.unwrap_or_else(|| root_dir.join(".exert.env"));
        if explicit_env && canon.actors.is_empty() {
            return Err(vec![
                ExertError::new(
                    "E_AUTH_INIT",
                    Some(env_path.display().to_string()),
                    format!(
                        "explicit --env-file '{}' supplied, but canon declares zero actors; refusing silent anonymous mode",
                        env_path.display()
                    ),
                )
                .with_hint(
                    "declare at least one active 'actor' row (with token_env or kdf_env) or omit --env-file",
                ),
            ]);
        }
        let env_store = EnvStore::load_for_canon(&env_path, &canon)?;
        let upstreams = UpstreamPool::from_canon(&canon);

        let csrf_bytes = generate_session_key();
        let csrf_token = to_hex(&csrf_bytes[..16]);
        let otel = OtelHub::from_env();
        otel.emit_log(
            SeverityNumber::Info,
            "exert session hub initialized",
            vec![
                KeyValue::str("exert.fingerprint", canon.fingerprint.clone()),
                KeyValue::int("exert.files", raw_files.len() as i64),
            ],
        );

        Ok(Arc::new(Self {
            csrf_token,
            otel,
            active_conns: AtomicUsize::new(0),
            active_sse: AtomicUsize::new(0),
            canon: RwLock::new(canon),
            raw_files: RwLock::new(raw_files),
            root_dir,
            env_path,
            explicit_env,
            env_store: RwLock::new(env_store),
            upstreams: RwLock::new(upstreams),
            log_levels: Mutex::new(BTreeMap::new()),
            subscriptions: Mutex::new(BTreeMap::new()),
            cancels: Mutex::new(BTreeMap::new()),
            sse_events: Mutex::new(VecDeque::with_capacity(MAX_SSE_REPLAY)),
            next_event_id: AtomicU64::new(1),
            sse_notify: Condvar::new(),
            closed_sessions: Mutex::new(VecDeque::new()),
            run_ring: Mutex::new(RunRing {
                next_seq: 0,
                events: VecDeque::with_capacity(MAX_SSE_REPLAY),
            }),
            run_notify: Condvar::new(),
        }))
    }

    /// Returns a cloned snapshot of the active compiled [`Canon`].
    pub fn canon_snapshot(&self) -> Canon {
        self.canon.read().expect("canon read").clone()
    }

    /// Returns all loaded `(path, raw_content)` pairs.
    pub fn raw_files_snapshot(&self) -> Vec<(String, String)> {
        self.raw_files.read().expect("raw_files read").clone()
    }

    /// Returns the root directory used for `/admin/fs` sandboxing.
    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    /// Returns `true` when at least one `actor` is declared in the canon or `--env-file` was explicitly supplied.
    pub fn auth_enabled(&self) -> bool {
        self.explicit_env || !self.canon.read().expect("canon read").actors.is_empty()
    }

    /// Checks whether `actor` (or anonymous when auth is disabled) is permitted to perform `action`.
    pub fn allows_actor(&self, actor: Option<&str>, action: &str) -> bool {
        let canon = self.canon.read().expect("canon read");
        if canon.actors.is_empty() {
            return !self.explicit_env;
        }
        actor.is_some_and(|a| actor_allows(&canon, a, action))
    }

    /// Checks whether `actor` may invoke MCP tool `tool` (`mcp:call:<tool>`).
    pub fn allows_tool(&self, actor: Option<&str>, tool: &str) -> bool {
        let canon = self.canon.read().expect("canon read");
        if canon.actors.is_empty() {
            return !self.explicit_env;
        }
        actor.is_some_and(|a| actor_allows_tool(&canon, a, tool))
    }

    /// Checks whether `actor` may probe FSA `state` (`probe:<state>`).
    pub fn allows_probe(&self, actor: Option<&str>, state: &str) -> bool {
        let canon = self.canon.read().expect("canon read");
        if canon.actors.is_empty() {
            return !self.explicit_env;
        }
        actor.is_some_and(|a| actor_allows_probe(&canon, a, state))
    }

    /// Checks whether `actor` may step FSA `(state, event)` (`step:<state>:<event>`).
    pub fn allows_step(&self, actor: Option<&str>, state: &str, event: &str) -> bool {
        let canon = self.canon.read().expect("canon read");
        if canon.actors.is_empty() {
            return !self.explicit_env;
        }
        actor.is_some_and(|a| actor_allows_step(&canon, a, state, event))
    }

    /// Verifies human `actor_id` + `password` via Argon2id and returns `(signed_cookie, roles)`.
    pub fn authenticate_password(
        &self,
        actor_id: &str,
        password: &str,
    ) -> Option<(String, Vec<String>)> {
        let canon = self.canon.read().expect("canon read");
        let actor = canon.actors.get(actor_id)?;
        if !actor.is_enabled() {
            return None;
        }
        let kdf_key = actor.kdf_env.as_deref()?;
        let store = self.env_store.read().expect("env_store read");
        let phc = store.get(kdf_key)?;
        if !verify_password(password, phc) {
            return None;
        }
        let sess_key = store.session_key()?;
        let exp = now_unix_secs().saturating_add(SESSION_TTL_SECS);
        let signed = sign_session(sess_key, actor_id, exp);
        Some((signed, actor.roles.clone()))
    }

    /// Verifies an HMAC session cookie, returning the authenticated `actor_id` if active.
    pub fn verify_session_cookie(&self, cookie_val: &str) -> Option<String> {
        let store = self.env_store.read().expect("env_store read");
        let key = store.session_key()?;
        let actor_id = verify_session(key, cookie_val, now_unix_secs())?;
        let canon = self.canon.read().expect("canon read");
        canon
            .actors
            .get(&actor_id)
            .is_some_and(|a| a.is_enabled())
            .then_some(actor_id)
    }

    /// Verifies an `Authorization: Bearer <token>` header against active `token_env` actors.
    pub fn authenticate_bearer(&self, raw_token: &str) -> Option<String> {
        let canon = self.canon.read().expect("canon read");
        let store = self.env_store.read().expect("env_store read");
        for actor in canon.actors.values().filter(|a| a.is_enabled()) {
            if let Some(ref env_key) = actor.token_env
                && let Some(digest) = store.get(env_key)
                && verify_token(raw_token, digest)
            {
                return Some(actor.id.clone());
            }
        }
        None
    }

    /// Returns assigned roles for `actor_id` if present.
    pub fn actor_roles(&self, actor_id: &str) -> Vec<String> {
        self.canon
            .read()
            .expect("canon read")
            .actors
            .get(actor_id)
            .map(|a| a.roles.clone())
            .unwrap_or_default()
    }

    /// Lists all upstream MCP tools across configured `upstream` rows.
    pub fn list_upstream_tools(&self) -> Vec<Value> {
        self.upstreams.read().expect("upstreams read").list_tools()
    }

    /// Attempts to route a `<up_id>__<tool>` invocation to a configured upstream.
    pub fn try_call_upstream(
        &self,
        full_name: &str,
        args: &Value,
    ) -> Option<Result<Value, ExertError>> {
        self.upstreams
            .read()
            .expect("upstreams read")
            .try_call(full_name, args)
    }

    /// Atomic CAS multi-file save: validates edited file alongside all sibling `.jsonl` files and `.exert.env` before writing.
    pub fn save_canon(
        &self,
        expected_fp: &str,
        file_opt: Option<&str>,
        new_content: &str,
    ) -> Result<Canon, (u16, Vec<ExertError>)> {
        let mut raw_guard = self.raw_files.write().expect("raw_files write");
        let current_fp = self.canon.read().expect("canon read").fingerprint.clone();
        if expected_fp != current_fp {
            return Err((
                409,
                vec![ExertError::new(
                    "E_STALE_FINGERPRINT",
                    None,
                    format!("fingerprint mismatch: expected '{current_fp}', got '{expected_fp}'"),
                )],
            ));
        }

        let target_idx = match file_opt {
            None => 0,
            Some(req_file) => raw_guard
                .iter()
                .position(|(p, _)| p == req_file)
                .ok_or_else(|| {
                    (
                        400,
                        vec![ExertError::new(
                            "E_UNKNOWN_FILE",
                            Some(req_file.to_string()),
                            format!("file '{req_file}' is not loaded in this canon"),
                        )],
                    )
                })?,
        };

        let mut candidate = raw_guard.clone();
        candidate[target_idx].1 = new_content.to_string();

        let new_canon = parse_raw_files(&candidate).map_err(|errs| (422, errs))?;
        new_canon.validate().map_err(|errs| (422, errs))?;
        let new_env =
            EnvStore::load_for_canon(&self.env_path, &new_canon).map_err(|errs| (422, errs))?;

        let target_path = candidate[target_idx].0.clone();
        fs::write(&target_path, new_content).map_err(|e| {
            (
                500,
                vec![ExertError::new(
                    "E_IO",
                    Some(target_path.clone()),
                    format!("failed writing '{target_path}': {e}"),
                )],
            )
        })?;

        let new_fp = new_canon.fingerprint.clone();
        let new_upstreams = UpstreamPool::from_canon(&new_canon);

        *raw_guard = candidate;
        *self.canon.write().expect("canon write") = new_canon.clone();
        *self.env_store.write().expect("env_store write") = new_env;
        *self.upstreams.write().expect("upstreams write") = new_upstreams;
        drop(raw_guard);

        self.push_sse_event(
            json!({ "jsonrpc": "2.0", "method": "notifications/tools/list_changed" }).to_string(),
        );
        self.push_sse_event(
            json!({
                "jsonrpc": "2.0",
                "method": "notifications/resources/updated",
                "params": { "uri": format!("exert://file/{target_path}") }
            })
            .to_string(),
        );
        self.otel.emit_log(
            SeverityNumber::Info,
            "canon saved and reloaded",
            vec![
                KeyValue::str("exert.file", target_path),
                KeyValue::str("exert.fingerprint", new_fp),
            ],
        );

        Ok(new_canon)
    }

    /// Safely stages AI-authored JSONL rows with `"enabled": false` and strips any `"on_disabled"` waiver.
    pub fn stage_rows(&self, rows: &[String]) -> Result<(usize, String), Vec<ExertError>> {
        let mut normalized = Vec::with_capacity(rows.len());
        let mut errors = Vec::new();
        for row in rows {
            match stage_disabled_row(row) {
                Ok(n) => normalized.push(n),
                Err(e) => errors.push(e),
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }

        let (fp, existing_content) = {
            let fp = self.canon_snapshot().fingerprint;
            let raw = self.raw_files.read().expect("raw_files read");
            let first = raw.first().map(|(_, c)| c.clone()).unwrap_or_default();
            (fp, first)
        };

        let mut next = existing_content;
        if !next.is_empty() && !next.ends_with('\n') {
            next.push('\n');
        }
        for row in &normalized {
            next.push_str(row);
            next.push('\n');
        }

        let saved = self.save_canon(&fp, None, &next).map_err(|(_, e)| e)?;
        Ok((normalized.len(), saved.fingerprint))
    }

    /// Sets the MCP log level threshold for `session_id`.
    pub fn set_log_level(&self, session_id: &str, level: LogLevel) {
        self.log_levels
            .lock()
            .expect("log_levels lock")
            .insert(session_id.to_string(), level);
    }

    /// Returns `true` if `level` meets or exceeds `session_id`'s configured log threshold.
    pub fn allows_log(&self, session_id: &str, level: LogLevel) -> bool {
        let map = self.log_levels.lock().expect("log_levels lock");
        let min = map.get(session_id).copied().unwrap_or(LogLevel::Info);
        level >= min
    }

    /// Subscribes `session_id` to resource URI updates.
    pub fn subscribe(&self, session_id: &str, uri: &str) {
        self.subscriptions
            .lock()
            .expect("subs lock")
            .entry(session_id.to_string())
            .or_default()
            .insert(uri.to_string());
    }

    /// Unsubscribes `session_id` from resource URI updates.
    pub fn unsubscribe(&self, session_id: &str, uri: &str) {
        if let Some(set) = self
            .subscriptions
            .lock()
            .expect("subs lock")
            .get_mut(session_id)
        {
            set.remove(uri);
        }
    }

    /// Registers a cooperative cancellation flag for an in-flight JSON-RPC request ID.
    pub fn register_cancel(&self, req_key: &str) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        self.cancels
            .lock()
            .expect("cancels lock")
            .insert(req_key.to_string(), Arc::clone(&flag));
        flag
    }

    /// Removes a completed request ID from the cancellation table.
    pub fn clear_cancel(&self, req_key: &str) {
        self.cancels.lock().expect("cancels lock").remove(req_key);
    }

    /// Signals cancellation on `req_key`, returning `true` if an active request matched.
    pub fn trigger_cancel(&self, req_key: &str) -> bool {
        if let Some(flag) = self.cancels.lock().expect("cancels lock").get(req_key) {
            flag.store(true, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    /// Appends a JSON event payload to the bounded SSE replay ring and wakes waiting streams.
    pub fn push_sse_event(&self, data: String) -> u64 {
        let mut ring = self.sse_events.lock().expect("sse_events lock");
        let id = self.next_event_id.fetch_add(1, Ordering::Relaxed);
        if ring.len() >= MAX_SSE_REPLAY {
            ring.pop_front();
        }
        ring.push_back((id, data));
        drop(ring);
        self.sse_notify.notify_all();
        id
    }

    /// Returns all buffered SSE `(id, payload)` events with `id > after_id`.
    pub fn replay_sse_since(&self, after_id: u64) -> Vec<(u64, String)> {
        self.sse_events
            .lock()
            .expect("sse_events lock")
            .iter()
            .filter(|(id, _)| *id > after_id)
            .cloned()
            .collect()
    }

    /// Atomically replays buffered SSE events with `id > after_id`, or allocates a fresh monotonic
    /// priming event ID when no replay events match (or `after_id` is `None`).
    pub fn open_sse_stream(&self, after_id: Option<u64>) -> (u64, Vec<(u64, String)>) {
        let ring = self.sse_events.lock().expect("sse_events lock");
        if let Some(after) = after_id {
            let replayed: Vec<(u64, String)> =
                ring.iter().filter(|(id, _)| *id > after).cloned().collect();
            if let Some((last_id, _)) = replayed.last() {
                return (*last_id, replayed);
            }
        }
        let priming_id = self.next_event_id.fetch_add(1, Ordering::Relaxed);
        (priming_id, Vec::new())
    }

    /// Waits up to `timeout` for a new SSE event (`id > after_id`) or session termination.
    pub fn wait_sse_events(&self, after_id: u64, session_id: Option<&str>, timeout: Duration) {
        let ring = self.sse_events.lock().expect("sse_events lock");
        let ready = |r: &VecDeque<(u64, String)>| {
            r.back().is_some_and(|(id, _)| *id > after_id)
                || session_id.is_some_and(|sid| self.is_mcp_session_closed(sid))
        };
        if ready(&ring) {
            return;
        }
        let _ = self
            .sse_notify
            .wait_timeout_while(ring, timeout, |r| !ready(r));
    }

    /// Marks an MCP `Mcp-Session-Id` as closed and wakes any standalone `GET /mcp` SSE stream for it.
    pub fn close_mcp_session(&self, session_id: &str) {
        let mut closed = self.closed_sessions.lock().expect("closed_sessions lock");
        if !closed.iter().any(|s| s == session_id) {
            if closed.len() >= MAX_SSE_REPLAY {
                closed.pop_front();
            }
            closed.push_back(session_id.to_string());
        }
        drop(closed);
        {
            let _ring = self.sse_events.lock().expect("sse_events lock");
        }
        self.sse_notify.notify_all();
    }

    /// Returns `true` if `session_id` was explicitly terminated via `DELETE /mcp`.
    pub fn is_mcp_session_closed(&self, session_id: &str) -> bool {
        self.closed_sessions
            .lock()
            .expect("closed_sessions lock")
            .iter()
            .any(|s| s == session_id)
    }

    /// Returns the latest monotonic sequence number in the bounded live run-event ring.
    pub fn latest_run_seq(&self) -> u64 {
        self.run_ring.lock().expect("run_ring lock").next_seq
    }

    /// Appends a live [`RunEvent`] into the bounded `/admin/sse` ring and wakes waiting streams.
    pub fn push_run_event(&self, ev: &RunEvent) -> u64 {
        let payload = match ev {
            RunEvent::RunStart { total, max_workers } => json!({
                "kind": "run_start",
                "total": total,
                "max_workers": max_workers,
            }),
            RunEvent::NodeStart {
                id, done, total, ..
            } => json!({
                "kind": "node_start",
                "id": id,
                "done": done,
                "total": total,
            }),
            RunEvent::NodeDone {
                id,
                ok,
                elapsed_ms,
                done,
                total,
                ..
            } => json!({
                "kind": "node_done",
                "id": id,
                "ok": ok,
                "elapsed_ms": elapsed_ms,
                "done": done,
                "total": total,
            }),
            RunEvent::Heartbeat {
                elapsed_ms,
                done,
                total,
                waiting,
                ..
            } => json!({
                "kind": "heartbeat",
                "elapsed_ms": elapsed_ms,
                "done": done,
                "total": total,
                "waiting": waiting,
            }),
            RunEvent::RunDone { .. } => json!({
                "kind": "run_done",
            }),
        };
        let mut ring = self.run_ring.lock().expect("run_ring lock");
        ring.next_seq = ring.next_seq.saturating_add(1);
        let seq = ring.next_seq;
        if ring.events.len() >= MAX_SSE_REPLAY {
            ring.events.pop_front();
        }
        ring.events.push_back((seq, payload.to_string()));
        drop(ring);
        self.run_notify.notify_all();
        seq
    }

    /// Returns buffered `(seq, json)` live run events with `seq > after_seq`.
    pub fn run_events_since(&self, after_seq: u64) -> Vec<(u64, String)> {
        self.run_ring
            .lock()
            .expect("run_ring lock")
            .events
            .iter()
            .filter(|(seq, _)| *seq > after_seq)
            .cloned()
            .collect()
    }

    /// Waits up to `timeout` for a new run event (`seq > after_seq`) to arrive.
    pub fn wait_run_events(&self, after_seq: u64, timeout: Duration) {
        let ring = self.run_ring.lock().expect("run_ring lock");
        if ring.next_seq > after_seq {
            return;
        }
        let _ = self
            .run_notify
            .wait_timeout_while(ring, timeout, |r| r.next_seq <= after_seq);
    }
}
