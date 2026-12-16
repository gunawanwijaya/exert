//! Single-pass `.exert.jsonl` parser, hard `file:line` ID-collision guard, and FNV-1a fingerprinting.

use crate::model::{ExertError, Record};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use serde_json::Value;

/// One `.exert.jsonl` source buffer paired with its display filename and resolved base root.
#[derive(Debug, Clone, Copy)]
pub struct SourceDoc<'a> {
    /// Display filename used in `file:line` diagnostics.
    pub name: &'a str,
    /// Base directory containing this file (for resolving relative `meta.root`).
    pub root: &'a str,
    /// Raw UTF-8 `.jsonl` text.
    pub content: &'a str,
}

/// Compiled `fact` entry inside [`Canon`].
#[derive(Debug, Clone, PartialEq)]
pub struct FactNode {
    /// Unique identifier.
    pub id: String,
    /// Active toggle.
    pub enabled: bool,
    /// Optional default JSON value.
    pub default: Option<Value>,
    /// Source file coordinate.
    pub loc: String,
}

/// Compiled `tool` or `gate` executable node inside [`Canon`].
#[derive(Debug, Clone, PartialEq)]
pub struct ExecNode {
    /// Unique identifier.
    pub id: String,
    /// `true` for `gate`, `false` for `tool`.
    pub is_gate: bool,
    /// Active toggle.
    pub enabled: bool,
    /// Subprocess argv template if `cmd` handler.
    pub cmd: Option<Vec<String>>,
    /// Host op name if `op` handler.
    pub op: Option<String>,
    /// Host op arguments template.
    pub args: Option<Vec<Value>>,
    /// Optional `$id` payload for `stdin`.
    pub stdin: Option<String>,
    /// Optional timeout in milliseconds.
    pub timeout_ms: Option<u64>,
    /// Explicit global flag for gates (`None` = inferred).
    pub global: Option<bool>,
    /// Resolved working directory for `cmd` handlers.
    pub root: String,
    /// Source file coordinate.
    pub loc: String,
}

/// Compiled `edge` transition inside [`Canon`].
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeNode {
    /// Unique identifier.
    pub id: String,
    /// Active toggle.
    pub enabled: bool,
    /// Source state.
    pub from: String,
    /// Event trigger.
    pub on: String,
    /// Target state.
    pub to: String,
    /// Priority (higher runs first).
    pub priority: i32,
    /// Phase-1 guard gate IDs.
    pub gates: Vec<String>,
    /// Phase-2 effect tool IDs.
    pub effects: Vec<String>,
    /// Optional compensating target state.
    pub fault_to: Option<String>,
    /// Source file coordinate.
    pub loc: String,
}

/// Compiled `actor` principal inside [`Canon`].
#[derive(Debug, Clone, PartialEq)]
pub struct ActorNode {
    /// Unique identifier.
    pub id: String,
    /// Active toggle.
    pub enabled: bool,
    /// Assigned `acl` role IDs.
    pub roles: Vec<String>,
    /// Optional env var key holding the Argon2id PHC string.
    pub kdf_env: Option<String>,
    /// Optional env var key holding the lowercase hex SHA-256 bearer token digest.
    pub token_env: Option<String>,
    /// Source file coordinate.
    pub loc: String,
}

/// Immutable compiled rule & workflow canon parsed from one or more `.exert.jsonl` files.
#[derive(Debug, Clone)]
pub struct Canon {
    /// Optional initial FSA state from `meta`.
    pub initial: Option<String>,
    /// Optional env var key holding the 32-byte hex HMAC session secret from `meta`.
    pub session_env: Option<String>,
    /// Deterministic 64-bit FNV-1a hex fingerprint across all loaded sources.
    pub fingerprint: String,
    /// Indexed `fact` nodes by ID.
    pub facts: BTreeMap<String, FactNode>,
    /// Indexed `tool` and `gate` nodes by ID.
    pub execs: BTreeMap<String, ExecNode>,
    /// Ordered `edge` nodes.
    pub edges: Vec<EdgeNode>,
    /// Active `acl` role allowlists by role ID.
    pub acls: BTreeMap<String, Vec<String>>,
    /// Active `actor` principals by actor ID.
    pub actors: BTreeMap<String, ActorNode>,
    /// Active order of executable IDs as declared.
    pub exec_order: Vec<String>,
    /// All parsed records for inspection/serialization.
    pub records: Vec<(String, usize, Record)>,
}

fn fnv1a_hex(docs: &[SourceDoc<'_>]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for doc in docs {
        for b in doc
            .name
            .as_bytes()
            .iter()
            .chain(b":".iter())
            .chain(doc.content.as_bytes().iter())
        {
            hash ^= u64::from(*b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{hash:016x}")
}

fn join_rel_root(base: &str, rel: &str) -> String {
    if rel.starts_with('/') || base.is_empty() || base == "." {
        return rel.to_string();
    }
    let mut parts: Vec<&str> = base
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect();
    for seg in rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|p| *p != "..") {
                    parts.pop();
                } else {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        String::from(".")
    } else if base.starts_with('/') {
        format!("/{}", parts.join("/"))
    } else {
        parts.join("/")
    }
}

fn record_id_and_override(rec: &Record) -> Option<(&str, bool)> {
    match rec {
        Record::Meta { .. } => None,
        Record::Fact { id, r#override, .. }
        | Record::Tool { id, r#override, .. }
        | Record::Gate { id, r#override, .. }
        | Record::Edge { id, r#override, .. }
        | Record::Upstream { id, r#override, .. }
        | Record::Decision { id, r#override, .. }
        | Record::Acl { id, r#override, .. }
        | Record::Actor { id, r#override, .. } => Some((id.as_str(), *r#override)),
    }
}

fn validate_handler(
    id: &str,
    loc: &str,
    cmd: &Option<Vec<String>>,
    op: &Option<String>,
) -> Result<(), ExertError> {
    match (cmd, op) {
        (Some(argv), None) if !argv.is_empty() && !argv[0].trim().is_empty() => Ok(()),
        (None, Some(name)) if !name.trim().is_empty() => Ok(()),
        (Some(_), Some(_)) => Err(ExertError::new(
            "E_SCHEMA_HANDLER",
            Some(loc.to_string()),
            format!("record '{id}' cannot declare both 'cmd' and 'op'"),
        )),
        _ => Err(ExertError::new(
            "E_SCHEMA_HANDLER",
            Some(loc.to_string()),
            format!("record '{id}' must declare non-empty 'cmd' or 'op'"),
        )),
    }
}

impl Canon {
    /// Parses one or more `.exert.jsonl` sources into a compiled [`Canon`].
    ///
    /// Duplicate IDs across lines or files fail with `E_DUP_ID` citing both `file:line`
    /// coordinates unless the later record explicitly sets `"override": true`.
    pub fn parse_sources(docs: &[SourceDoc<'_>]) -> Result<Self, Vec<ExertError>> {
        let mut errors = Vec::new();
        let mut initial = None;
        let mut session_env = None;
        let mut facts = BTreeMap::new();
        let mut execs = BTreeMap::new();
        let mut edges = Vec::new();
        let mut acls = BTreeMap::new();
        let mut actors = BTreeMap::new();
        let mut exec_order = Vec::new();
        let mut records = Vec::new();
        let mut id_locs: BTreeMap<String, String> = BTreeMap::new();

        for doc in docs {
            let mut active_root = if doc.root.is_empty() {
                String::from(".")
            } else {
                doc.root.to_string()
            };
            let content = doc.content.strip_prefix('\u{feff}').unwrap_or(doc.content);

            for (idx, raw_line) in content.lines().enumerate() {
                let line_no = idx + 1;
                let trimmed = raw_line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let loc = format!("{}:{line_no}", doc.name);
                let rec: Record = match serde_json::from_str(trimmed) {
                    Ok(r) => r,
                    Err(e) => {
                        errors.push(ExertError::new(
                            "E_SCHEMA_JSON",
                            Some(loc),
                            format!("invalid record JSON: {e}"),
                        ));
                        continue;
                    }
                };

                if let Some((id, is_override)) = record_id_and_override(&rec) {
                    if id.trim().is_empty() {
                        errors.push(ExertError::new(
                            "E_SCHEMA_ID",
                            Some(loc.clone()),
                            "record 'id' must be non-empty",
                        ));
                        continue;
                    }
                    if let Some(prev_loc) = id_locs.get(id)
                        && !is_override
                    {
                        errors.push(ExertError::new(
                            "E_DUP_ID",
                            Some(id.to_string()),
                            format!(
                                "id '{id}' in {loc} conflicts with {prev_loc} (namespace the id or set \"override\": true)"
                            ),
                        ));
                        continue;
                    }
                    id_locs.insert(id.to_string(), loc.clone());
                }

                match &rec {
                    Record::Meta {
                        root,
                        initial: init,
                        session_env: s_env,
                        ..
                    } => {
                        if let Some(r) = root {
                            active_root = join_rel_root(doc.root, r);
                        }
                        if let Some(s) = init {
                            initial = Some(s.clone());
                        }
                        if let Some(se) = s_env {
                            session_env = Some(se.clone());
                        }
                    }
                    Record::Fact {
                        id,
                        enabled,
                        default,
                        ..
                    } => {
                        facts.insert(
                            id.clone(),
                            FactNode {
                                id: id.clone(),
                                enabled: *enabled,
                                default: default.clone(),
                                loc: loc.clone(),
                            },
                        );
                    }
                    Record::Tool {
                        id,
                        enabled,
                        cmd,
                        op,
                        args,
                        stdin,
                        timeout_ms,
                        ..
                    } => {
                        if let Err(e) = validate_handler(id, &loc, cmd, op) {
                            errors.push(e);
                            continue;
                        }
                        if !execs.contains_key(id) {
                            exec_order.push(id.clone());
                        }
                        execs.insert(
                            id.clone(),
                            ExecNode {
                                id: id.clone(),
                                is_gate: false,
                                enabled: *enabled,
                                cmd: cmd.clone(),
                                op: op.clone(),
                                args: args.clone(),
                                stdin: stdin.clone(),
                                timeout_ms: *timeout_ms,
                                global: Some(false),
                                root: active_root.clone(),
                                loc: loc.clone(),
                            },
                        );
                    }
                    Record::Gate {
                        id,
                        enabled,
                        cmd,
                        op,
                        args,
                        stdin,
                        timeout_ms,
                        global,
                        ..
                    } => {
                        if let Err(e) = validate_handler(id, &loc, cmd, op) {
                            errors.push(e);
                            continue;
                        }
                        if !execs.contains_key(id) {
                            exec_order.push(id.clone());
                        }
                        execs.insert(
                            id.clone(),
                            ExecNode {
                                id: id.clone(),
                                is_gate: true,
                                enabled: *enabled,
                                cmd: cmd.clone(),
                                op: op.clone(),
                                args: args.clone(),
                                stdin: stdin.clone(),
                                timeout_ms: *timeout_ms,
                                global: *global,
                                root: active_root.clone(),
                                loc: loc.clone(),
                            },
                        );
                    }
                    Record::Edge {
                        id,
                        enabled,
                        from,
                        on,
                        to,
                        priority,
                        gates,
                        effects,
                        fault_to,
                        ..
                    } => {
                        edges.retain(|e: &EdgeNode| e.id != *id);
                        edges.push(EdgeNode {
                            id: id.clone(),
                            enabled: *enabled,
                            from: from.clone(),
                            on: on.clone(),
                            to: to.clone(),
                            priority: *priority,
                            gates: gates.clone(),
                            effects: effects.clone(),
                            fault_to: fault_to.clone(),
                            loc: loc.clone(),
                        });
                    }
                    Record::Acl {
                        id, enabled, allow, ..
                    } => {
                        if *enabled {
                            acls.insert(id.clone(), allow.clone());
                        } else {
                            acls.remove(id);
                        }
                    }
                    Record::Actor {
                        id,
                        enabled,
                        roles,
                        kdf_env,
                        token_env,
                        ..
                    } => {
                        if *enabled {
                            actors.insert(
                                id.clone(),
                                ActorNode {
                                    id: id.clone(),
                                    enabled: *enabled,
                                    roles: roles.clone(),
                                    kdf_env: kdf_env.clone(),
                                    token_env: token_env.clone(),
                                    loc: loc.clone(),
                                },
                            );
                        } else {
                            actors.remove(id);
                        }
                    }
                    Record::Upstream { .. } | Record::Decision { .. } => {}
                }
                records.push((doc.name.to_string(), line_no, rec));
            }
        }

        if !errors.is_empty() {
            return Err(errors);
        }

        Ok(Self {
            initial,
            session_env,
            fingerprint: fnv1a_hex(docs),
            facts,
            execs,
            edges,
            acls,
            actors,
            exec_order,
            records,
        })
    }

    /// Returns whether a gate acts as a global invariant (default `true` when canon has no edges).
    pub fn is_global_gate(&self, node: &ExecNode) -> bool {
        node.is_gate && node.enabled && node.global.unwrap_or(self.edges.is_empty())
    }
}

/// Validates a single JSONL row string and forces `"enabled": false` for safe AI staging.
pub fn stage_disabled_row(raw: &str) -> Result<String, ExertError> {
    let mut val: Value = serde_json::from_str(raw.trim())
        .map_err(|e| ExertError::new("E_STAGE_JSON", None, format!("invalid JSON row: {e}")))?;
    let Some(obj) = val.as_object_mut() else {
        return Err(ExertError::new(
            "E_STAGE_JSON",
            None,
            "row must be a JSON object",
        ));
    };
    if obj.get("kind").and_then(Value::as_str) != Some("meta") {
        obj.insert(String::from("enabled"), Value::Bool(false));
    }
    let normalized = serde_json::to_string(&val)
        .map_err(|e| ExertError::new("E_STAGE_JSON", None, format!("serialize failed: {e}")))?;
    let _rec: Record = serde_json::from_str(&normalized)
        .map_err(|e| ExertError::new("E_STAGE_SCHEMA", None, format!("schema error: {e}")))?;
    Ok(normalized)
}
