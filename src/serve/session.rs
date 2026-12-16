//! Shared session state, log severity filtering, cancellation registry, and SSE ring buffer.

use crate::canon::{Canon, SourceDoc};
use crate::model::ExertError;
use crate::serve::env_store::EnvStore;
use crate::serve::mcp_upstream::UpstreamPool;
use crate::telemetry::TelemetryHub;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// RFC 5424 syslog severity levels supported by MCP `logging/setLevel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    /// Detailed debug telemetry.
    Debug = 0,
    /// Normal operational info.
    Info = 1,
    /// Significant normal events.
    Notice = 2,
    /// Warning conditions.
    Warning = 3,
    /// Error conditions.
    Error = 4,
    /// Critical conditions.
    Critical = 5,
    /// Immediate action required.
    Alert = 6,
    /// System unusable.
    Emergency = 7,
}

impl LogLevel {
    /// Parses an MCP log level string.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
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

/// Per-client MCP session metadata.
#[derive(Debug, Clone)]
pub struct ClientSession {
    /// Unique session identifier (`Mcp-Session-Id`).
    pub id: String,
    /// Minimum log severity to emit to this client.
    pub log_level: LogLevel,
    /// Subscribed resource URIs for `notifications/resources/updated`.
    pub subscribed: BTreeSet<String>,
}

/// One SSE event retained in the replay ring buffer.
#[derive(Debug, Clone)]
pub struct SseEvent {
    /// Monotonic event ID (`Last-Event-ID`).
    pub id: u64,
    /// JSON-RPC notification payload.
    pub payload: Value,
}

/// Shared state across `--stdio` and `--http` MCP transports.
pub struct SessionHub {
    /// Input file/folder specs used to load or reload the canon.
    pub file_specs: Vec<String>,
    /// Primary writable `.exert.jsonl` file path for `exert_stage_rows` and `/admin/save`.
    pub primary_file: PathBuf,
    /// Sibling `.exert.env` path verified on load and reload.
    pub env_file: PathBuf,
    env_store: RwLock<Arc<EnvStore>>,
    /// Active compiled canon.
    pub canon: RwLock<Canon>,
    /// Loaded raw file snapshots (`path -> content`).
    pub raw_files: RwLock<BTreeMap<String, String>>,
    /// Per-process CSRF token for `POST /admin/save`.
    pub csrf_token: String,
    /// Upstream federated MCP servers declared in the active canon.
    pub upstreams: RwLock<UpstreamPool>,
    /// Active request cancellation tokens keyed by JSON-RPC request ID string.
    cancels: Mutex<BTreeMap<String, Arc<AtomicBool>>>,
    /// Active HTTP/stdio client sessions.
    sessions: Mutex<BTreeMap<String, ClientSession>>,
    /// Bounded SSE replay ring buffer (last 64 notifications).
    events: Mutex<VecDeque<SseEvent>>,
    next_event_id: AtomicU64,
    next_session_id: AtomicU64,
    /// Zero-dependency telemetry tee (local ring buffer + optional OTLP/HTTP sink).
    pub telemetry: Arc<TelemetryHub>,
}

/// Loaded `.jsonl` source tuples `(display_name, base_root, raw_content)` paired with the primary writable file path.
#[doc(hidden)]
pub type LoadedFiles = (Vec<(String, String, String)>, PathBuf);

/// Loads all `.jsonl` files from CLI `-f` specs (files or directories).
#[doc(hidden)]
pub fn load_files_from_specs(specs: &[String]) -> Result<LoadedFiles, Vec<ExertError>> {
    let mut loaded = Vec::new();
    let mut primary = PathBuf::from(".exert.jsonl");
    let mut found_primary = false;

    for spec in specs {
        let path = Path::new(spec);
        if path.is_dir() {
            let mut entries: Vec<PathBuf> = fs::read_dir(path)
                .map_err(|e| vec![ExertError::new("E_IO", Some(spec.clone()), e.to_string())])?
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("jsonl"))
                .collect();
            entries.sort();
            for p in entries {
                if !found_primary {
                    primary = p.clone();
                    found_primary = true;
                }
                let text = fs::read_to_string(&p).map_err(|e| {
                    vec![ExertError::new(
                        "E_IO",
                        Some(p.display().to_string()),
                        e.to_string(),
                    )]
                })?;
                let root = p
                    .parent()
                    .filter(|d| !d.as_os_str().is_empty())
                    .unwrap_or_else(|| Path::new("."))
                    .to_string_lossy()
                    .into_owned();
                loaded.push((p.display().to_string(), root, text));
            }
        } else {
            if !found_primary {
                primary = path.to_path_buf();
                found_primary = true;
            }
            let text = fs::read_to_string(path)
                .map_err(|e| vec![ExertError::new("E_IO", Some(spec.clone()), e.to_string())])?;
            let root = path
                .parent()
                .filter(|d| !d.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."))
                .to_string_lossy()
                .into_owned();
            loaded.push((spec.clone(), root, text));
        }
    }

    Ok((loaded, primary))
}

impl SessionHub {
    /// Initializes a [`SessionHub`] from the given `-f` file/folder specs (using default sibling `.exert.env`).
    pub fn open(file_specs: Vec<String>) -> Result<Arc<Self>, Vec<ExertError>> {
        Self::open_with_env(file_specs, None)
    }

    /// Initializes a [`SessionHub`] with an optional explicit `--env-file` path override.
    pub fn open_with_env(
        file_specs: Vec<String>,
        env_override: Option<PathBuf>,
    ) -> Result<Arc<Self>, Vec<ExertError>> {
        let specs = if file_specs.is_empty() {
            vec![String::from(".exert.jsonl")]
        } else {
            file_specs
        };
        let (loaded, primary_file) = load_files_from_specs(&specs)?;
        let doc_refs: Vec<SourceDoc<'_>> = loaded
            .iter()
            .map(|(name, root, content)| SourceDoc {
                name,
                root,
                content,
            })
            .collect();
        let canon = Canon::parse_sources(&doc_refs)?;
        canon.validate()?;

        let env_file = env_override.unwrap_or_else(|| EnvStore::default_path_for(&primary_file));
        let verified_env = EnvStore::load_for_canon(&env_file, &canon)?;

        let mut raw_files = BTreeMap::new();
        for (name, _, content) in loaded {
            raw_files.insert(name, content);
        }

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let upstreams = UpstreamPool::from_canon(&canon);
        let csrf_token = format!("exert-{:x}-{:x}", std::process::id(), nanos);

        let hub = Arc::new(Self {
            file_specs: specs,
            primary_file,
            env_file,
            env_store: RwLock::new(Arc::new(verified_env)),
            canon: RwLock::new(canon),
            raw_files: RwLock::new(raw_files),
            upstreams: RwLock::new(upstreams),
            csrf_token,
            cancels: Mutex::new(BTreeMap::new()),
            sessions: Mutex::new(BTreeMap::new()),
            events: Mutex::new(VecDeque::with_capacity(64)),
            next_event_id: AtomicU64::new(1),
            next_session_id: AtomicU64::new(1),
            telemetry: Arc::new(TelemetryHub::from_env()),
        });
        hub.ensure_session("stdio");
        Ok(hub)
    }

    /// Returns an atomic snapshot of the verified credential store.
    pub fn env_snapshot(&self) -> Arc<EnvStore> {
        Arc::clone(&self.env_store.read().expect("env_store read"))
    }

    /// Validates a candidate [`Canon`] against `self.env_file` without mutating live hub state.
    pub fn verify_env_for(&self, candidate: &Canon) -> Result<EnvStore, Vec<ExertError>> {
        EnvStore::load_for_canon(&self.env_file, candidate)
    }

    /// Returns a cloned snapshot of the active [`Canon`].
    pub fn canon_snapshot(&self) -> Canon {
        self.canon.read().expect("canon lock").clone()
    }

    /// Reloads all configured files + `.exert.env` from disk and broadcasts MCP update notifications.
    pub fn reload(&self) -> Result<String, Vec<ExertError>> {
        let (loaded, _) = load_files_from_specs(&self.file_specs)?;
        let doc_refs: Vec<SourceDoc<'_>> = loaded
            .iter()
            .map(|(name, root, content)| SourceDoc {
                name,
                root,
                content,
            })
            .collect();
        let next = Canon::parse_sources(&doc_refs)?;
        next.validate()?;
        let next_env = EnvStore::load_for_canon(&self.env_file, &next)?;
        let fp = next.fingerprint.clone();
        *self.env_store.write().expect("env_store write") = Arc::new(next_env);
        *self.upstreams.write().expect("upstreams write") = UpstreamPool::from_canon(&next);
        *self.canon.write().expect("canon write") = next;
        let mut map = self.raw_files.write().expect("raw_files write");
        map.clear();
        for (name, _, content) in loaded {
            map.insert(name, content);
        }
        drop(map);

        self.push_event(json!({
            "jsonrpc": "2.0",
            "method": "notifications/tools/list_changed"
        }));
        self.push_event(json!({
            "jsonrpc": "2.0",
            "method": "notifications/resources/list_changed"
        }));
        let primary_uri = format!("exert://file/{}", self.primary_file.display());
        self.push_event(json!({
            "jsonrpc": "2.0",
            "method": "notifications/resources/updated",
            "params": { "uri": primary_uri }
        }));
        Ok(fp)
    }

    /// Allocates a new unique HTTP session ID.
    pub fn create_session(&self) -> String {
        let n = self.next_session_id.fetch_add(1, Ordering::Relaxed);
        let id = format!("sess-{}-{n}", std::process::id());
        self.ensure_session(&id);
        id
    }

    /// Ensures a session entry exists for `id`.
    pub fn ensure_session(&self, id: &str) {
        let mut map = self.sessions.lock().expect("sessions lock");
        map.entry(id.to_string()).or_insert_with(|| ClientSession {
            id: id.to_string(),
            log_level: LogLevel::Info,
            subscribed: BTreeSet::new(),
        });
    }

    /// Removes a session on `DELETE /mcp`, returning `true` if it existed.
    pub fn remove_session(&self, id: &str) -> bool {
        self.sessions
            .lock()
            .expect("sessions lock")
            .remove(id)
            .is_some()
    }

    /// Updates a session's minimum log severity.
    pub fn set_log_level(&self, session_id: &str, level: LogLevel) {
        self.ensure_session(session_id);
        if let Some(s) = self
            .sessions
            .lock()
            .expect("sessions lock")
            .get_mut(session_id)
        {
            s.log_level = level;
        }
    }

    /// Returns whether a log message at `level` should be sent to `session_id`.
    pub fn allows_log(&self, session_id: &str, level: LogLevel) -> bool {
        self.sessions
            .lock()
            .expect("sessions lock")
            .get(session_id)
            .is_none_or(|s| level >= s.log_level)
    }

    /// Subscribes `session_id` to `uri`.
    pub fn subscribe(&self, session_id: &str, uri: String) {
        self.ensure_session(session_id);
        if let Some(s) = self
            .sessions
            .lock()
            .expect("sessions lock")
            .get_mut(session_id)
        {
            s.subscribed.insert(uri);
        }
    }

    /// Unsubscribes `session_id` from `uri`.
    pub fn unsubscribe(&self, session_id: &str, uri: &str) {
        if let Some(s) = self
            .sessions
            .lock()
            .expect("sessions lock")
            .get_mut(session_id)
        {
            s.subscribed.remove(uri);
        }
    }

    /// Registers a cancellation flag for an in-flight JSON-RPC request ID.
    pub fn register_cancel(&self, req_id: &str) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        self.cancels
            .lock()
            .expect("cancels lock")
            .insert(req_id.to_string(), flag.clone());
        flag
    }

    /// Removes a completed request from the cancellation registry.
    pub fn clear_cancel(&self, req_id: &str) {
        self.cancels.lock().expect("cancels lock").remove(req_id);
    }

    /// Signals cancellation for `req_id` (triggered by `notifications/cancelled`).
    pub fn trigger_cancel(&self, req_id: &str) -> bool {
        if let Some(flag) = self.cancels.lock().expect("cancels lock").get(req_id) {
            flag.store(true, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    /// Appends a notification to the 64-item SSE replay ring buffer.
    pub fn push_event(&self, payload: Value) -> u64 {
        let id = self.next_event_id.fetch_add(1, Ordering::Relaxed);
        let mut ring = self.events.lock().expect("events lock");
        if ring.len() >= 64 {
            ring.pop_front();
        }
        ring.push_back(SseEvent { id, payload });
        id
    }

    /// Returns all buffered SSE events with `id > after_id`.
    pub fn events_after(&self, after_id: u64) -> Vec<SseEvent> {
        self.events
            .lock()
            .expect("events lock")
            .iter()
            .filter(|e| e.id > after_id)
            .cloned()
            .collect()
    }
}
