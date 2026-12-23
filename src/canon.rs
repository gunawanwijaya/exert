//! Single-pass `.exert.jsonl` parser, `file:line` ID-collision guard, tag/ACL bitset compilation, and FNV-1a fingerprinting.

use crate::bitset::{FilterExpr, NodeFlags, SmallBitSet, TagInterner, glob_matches};
use crate::model::{ExertError, NodeStatus, OnDisabled, Record, TagMap};
use alloc::collections::{BTreeMap, BTreeSet};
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

/// Compiled optional explicit `state` circuit-breaker inside [`Canon`].
#[derive(Debug, Clone, PartialEq)]
pub struct StateNode {
    /// Unique state identifier.
    pub id: String,
    /// Packed VM execution flags (`ENABLED`, `OVERRIDE`).
    pub flags: NodeFlags,
    /// Declared lowercase tag map.
    pub tags: TagMap,
    /// Interned bitmask for fast tag filtering.
    pub tag_bits: SmallBitSet,
    /// Source file coordinate.
    pub loc: String,
}

/// Compiled `fact` entry inside [`Canon`].
#[derive(Debug, Clone, PartialEq)]
pub struct FactNode {
    /// Unique identifier.
    pub id: String,
    /// Packed VM execution flags.
    pub flags: NodeFlags,
    /// Optional default JSON value.
    pub default: Option<Value>,
    /// Declared lowercase tag map.
    pub tags: TagMap,
    /// Interned bitmask for fast tag filtering.
    pub tag_bits: SmallBitSet,
    /// Source file coordinate.
    pub loc: String,
}

impl FactNode {
    /// Returns `true` if this fact is enabled.
    pub const fn is_enabled(&self) -> bool {
        self.flags.is_enabled()
    }
}

/// Compiled `tool` or `gate` executable node inside [`Canon`].
#[derive(Debug, Clone, PartialEq)]
pub struct ExecNode {
    /// Unique identifier.
    pub id: String,
    /// Packed VM execution flags (`ENABLED`, `WAIVE_ON_DISABLE`, `IS_GATE`, etc.).
    pub flags: NodeFlags,
    /// Subprocess argv template if `cmd` handler.
    pub cmd: Option<Vec<String>>,
    /// Host op name if `op` handler.
    pub op: Option<String>,
    /// Host op arguments template.
    pub args: Option<Vec<Value>>,
    /// Optional `$id` payload for `stdin`.
    pub stdin: Option<String>,
    /// Optional whole-token `$id` or literal environment bindings.
    pub env: BTreeMap<String, String>,
    /// Optional ordering-only prerequisite tool/gate IDs.
    pub needs: Vec<String>,
    /// Optional timeout in milliseconds.
    pub timeout_ms: Option<u64>,
    /// Resolved working directory for `cmd` handlers.
    pub root: String,
    /// Declared lowercase tag map.
    pub tags: TagMap,
    /// Interned bitmask for fast tag filtering.
    pub tag_bits: SmallBitSet,
    /// Source file coordinate.
    pub loc: String,
}

impl ExecNode {
    /// Returns `true` when this node is a `gate`.
    pub const fn is_gate(&self) -> bool {
        self.flags.is_gate()
    }

    /// Returns `true` when this node is enabled.
    pub const fn is_enabled(&self) -> bool {
        self.flags.is_enabled()
    }

    /// Returns `true` when disabling this node auto-passes as waived.
    pub const fn waives_on_disable(&self) -> bool {
        self.flags.waives_on_disable()
    }

    /// Returns the runtime resolution status of this declared node.
    pub const fn status(&self) -> NodeStatus {
        if self.flags.is_enabled() {
            NodeStatus::Enabled
        } else if self.flags.waives_on_disable() {
            NodeStatus::DisabledPass
        } else {
            NodeStatus::DisabledReject
        }
    }
}

/// Compiled `edge` transition inside [`Canon`].
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeNode {
    /// Unique identifier.
    pub id: String,
    /// Packed VM execution flags.
    pub flags: NodeFlags,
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
    /// Declared lowercase tag map.
    pub tags: TagMap,
    /// Interned bitmask for fast tag filtering.
    pub tag_bits: SmallBitSet,
    /// Source file coordinate.
    pub loc: String,
}

impl EdgeNode {
    /// Returns `true` when this edge is enabled.
    pub const fn is_enabled(&self) -> bool {
        self.flags.is_enabled()
    }
}

/// Compiled `actor` principal inside [`Canon`].
#[derive(Debug, Clone, PartialEq)]
pub struct ActorNode {
    /// Unique identifier.
    pub id: String,
    /// Packed VM execution flags.
    pub flags: NodeFlags,
    /// Assigned `acl` role IDs.
    pub roles: Vec<String>,
    /// Optional env var key holding the Argon2id PHC string.
    pub kdf_env: Option<String>,
    /// Optional env var key holding the lowercase hex SHA-256 bearer token digest.
    pub token_env: Option<String>,
    /// Declared lowercase tag map.
    pub tags: TagMap,
    /// Interned bitmask for fast tag filtering.
    pub tag_bits: SmallBitSet,
    /// Source file coordinate.
    pub loc: String,
}

impl ActorNode {
    /// Returns `true` when this actor is enabled.
    pub const fn is_enabled(&self) -> bool {
        self.flags.is_enabled()
    }
}

/// Precompiled per-actor permission bitset and wildcard fallback patterns.
#[derive(Debug, Clone, Default)]
pub struct CompiledActorAcl {
    /// Bitmask over all concrete interned actions permitted for this actor.
    pub exact_bits: SmallBitSet,
    /// Wildcard patterns (`*`, `admin:*`, `mcp:call:exert_*`, etc.) attached to this actor's roles.
    pub wildcards: Vec<String>,
    /// Non-interned exact action strings attached to this actor's roles.
    pub extra_exact: BTreeSet<String>,
}

/// Precompiled O(1) bitset RBAC index over all active `acl` and `actor` records in a [`Canon`].
#[derive(Debug, Clone, Default)]
pub struct CompiledAclIndex {
    /// Concrete action string -> dense bit index.
    pub action_to_bit: BTreeMap<String, usize>,
    /// Active upstream IDs (for validating `mcp:call:<upstream>__<tool>` patterns).
    pub upstream_ids: BTreeSet<String>,
    /// Precompiled permission masks keyed by active `actor_id`.
    pub actors: BTreeMap<String, CompiledActorAcl>,
}

const BUILTIN_ACTIONS: &[&str] = &[
    "admin:read",
    "admin:save",
    "admin:check",
    "mcp:rpc",
    "mcp:sse",
    "mcp:session",
    "mcp:call:exert_check",
    "mcp:call:exert_probe",
    "mcp:call:exert_step",
    "mcp:call:exert_query",
    "mcp:call:exert_dry_run",
    "mcp:call:exert_stage_rows",
];

impl CompiledAclIndex {
    /// Compiles concrete action bit indices and per-actor bitmasks from the parsed canon tables.
    pub fn build(
        states: &BTreeMap<String, StateNode>,
        execs: &BTreeMap<String, ExecNode>,
        edges: &[EdgeNode],
        acls: &BTreeMap<String, Vec<String>>,
        actors: &BTreeMap<String, ActorNode>,
        records: &[(String, usize, Record)],
    ) -> Self {
        let mut idx = Self::default();
        let mut next_bit = 0_usize;
        let mut intern = |act: String| {
            if let alloc::collections::btree_map::Entry::Vacant(e) = idx.action_to_bit.entry(act) {
                e.insert(next_bit);
                next_bit += 1;
            }
        };

        for &act in BUILTIN_ACTIONS {
            intern(act.to_string());
        }
        for (id, node) in execs {
            if !node.is_gate() {
                intern(format!("mcp:call:{id}"));
            }
        }
        let mut all_states = BTreeSet::new();
        for st in states.keys() {
            all_states.insert(st.clone());
        }
        for edge in edges {
            all_states.insert(edge.from.clone());
            all_states.insert(edge.to.clone());
            if let Some(ft) = &edge.fault_to {
                all_states.insert(ft.clone());
            }
            intern(format!("step:{}:{}", edge.from, edge.on));
        }
        for st in all_states {
            intern(format!("probe:{st}"));
        }
        for (_, _, rec) in records {
            if let Record::Upstream {
                id, enabled: true, ..
            } = rec
            {
                idx.upstream_ids.insert(id.clone());
            }
        }

        for (actor_id, actor) in actors {
            if !actor.is_enabled() {
                continue;
            }
            let mut compiled = CompiledActorAcl::default();
            for role in &actor.roles {
                let Some(patterns) = acls.get(role) else {
                    continue;
                };
                for pat in patterns {
                    if pat.contains('*') {
                        compiled.wildcards.push(pat.clone());
                        for (act, &bit) in &idx.action_to_bit {
                            if glob_matches(pat, act) {
                                compiled.exact_bits.set(bit);
                            }
                        }
                    } else if let Some(&bit) = idx.action_to_bit.get(pat) {
                        compiled.exact_bits.set(bit);
                    } else {
                        compiled.extra_exact.insert(pat.clone());
                    }
                }
            }
            idx.actors.insert(actor_id.clone(), compiled);
        }
        idx
    }

    /// Checks whether `actor_id` is allowed to execute `action` via O(1) bitset lookup + wildcard fallback.
    pub fn allows(&self, actor_id: &str, action: &str) -> bool {
        let Some(entry) = self.actors.get(actor_id) else {
            return false;
        };
        if let Some(&bit) = self.action_to_bit.get(action) {
            return entry.exact_bits.contains(bit);
        }
        if entry.extra_exact.contains(action) {
            return true;
        }
        entry.wildcards.iter().any(|pat| glob_matches(pat, action))
    }

    /// Validates that non-wildcard `probe:`, `step:`, and `mcp:call:` targets reference real canon entities.
    pub fn validate_patterns(&self, acls: &BTreeMap<String, Vec<String>>) -> Vec<ExertError> {
        let mut errors = Vec::new();
        for (role_id, patterns) in acls {
            for pat in patterns {
                if pat.contains('*') {
                    continue;
                }
                let scoped = pat.starts_with("probe:")
                    || pat.starts_with("step:")
                    || pat.starts_with("mcp:call:");
                if !scoped || self.action_to_bit.contains_key(pat) {
                    continue;
                }
                if let Some(tool) = pat.strip_prefix("mcp:call:")
                    && let Some((up_id, _)) = tool.split_once("__")
                    && self.upstream_ids.contains(up_id)
                {
                    continue;
                }
                errors.push(ExertError::new(
                    "E_ACL_UNKNOWN_TARGET",
                    Some(role_id.clone()),
                    format!("acl '{role_id}' references unknown target action '{pat}'"),
                ));
            }
        }
        errors
    }
}

/// Immutable compiled rule & workflow canon parsed from one or more `.exert.jsonl` files.
#[derive(Debug, Clone)]
pub struct Canon {
    /// Optional initial FSA state from `meta`.
    pub initial: Option<String>,
    /// Optional env var key holding the 32-byte hex HMAC session secret from `meta`.
    pub session_env: Option<String>,
    /// Optional per-tag concurrency caps declared across `meta.tag_limits` (`"key=val" -> 1..=32`).
    pub tag_limits: BTreeMap<String, usize>,
    /// Deterministic 64-bit FNV-1a hex fingerprint across all loaded sources.
    pub fingerprint: String,
    /// Optional explicit `state` circuit-breakers by ID.
    pub states: BTreeMap<String, StateNode>,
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
    /// Interned lowercase tag axis table and bit indices.
    pub tag_interner: TagInterner,
    /// Interned tag bitmasks keyed by record ID (for all `id`-bearing records).
    pub record_tag_bits: BTreeMap<String, SmallBitSet>,
    /// Precompiled bitset RBAC lookup table.
    pub acl_index: CompiledAclIndex,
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

fn validate_tag_limit_entry(
    raw_key: &str,
    cap: usize,
    id: Option<String>,
) -> Result<(), ExertError> {
    let Some((axis, val)) = raw_key.split_once('=') else {
        return Err(ExertError::new(
            "E_TAG_LIMIT",
            id,
            format!("invalid tag limit key '{raw_key}': expected 'key=value'"),
        )
        .with_hint(
            "use lowercase '<key>=<value>' matching ^[a-z][a-z0-9_-]*$, e.g. 'speed=slow'",
        ));
    };
    if val.contains('=')
        || !crate::bitset::is_valid_tag_slug(axis)
        || !crate::bitset::is_valid_tag_slug(val)
    {
        return Err(ExertError::new(
            "E_TAG_LIMIT",
            id,
            format!(
                "invalid tag limit key '{raw_key}': key and value must match ^[a-z][a-z0-9_-]*$"
            ),
        )
        .with_hint("use lowercase slugs separated by a single '=', e.g. 'speed=slow'"));
    }
    if !(1..=32).contains(&cap) {
        return Err(ExertError::new(
            "E_TAG_LIMIT",
            id,
            format!("invalid tag limit value {cap} for '{raw_key}': must be in 1..=32"),
        )
        .with_hint(format!(
            "set '{raw_key}' to an integer between 1 and 32, or remove it"
        )));
    }
    Ok(())
}

/// Returns `true` if `raw` matches the canonical record ID `^[a-zA-Z][a-zA-Z0-9_-]{0,31}$`.
pub fn is_valid_record_id(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    if bytes.is_empty() || bytes.len() > 32 {
        return false;
    }
    bytes[0].is_ascii_alphabetic()
        && bytes[1..]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
}

fn record_meta(rec: &Record) -> Option<(&str, &'static str, bool, &TagMap)> {
    match rec {
        Record::Meta { .. } => None,
        Record::State {
            id,
            r#override,
            tags,
            ..
        } => Some((id.as_str(), "state", *r#override, tags)),
        Record::Fact {
            id,
            r#override,
            tags,
            ..
        } => Some((id.as_str(), "fact", *r#override, tags)),
        Record::Tool {
            id,
            r#override,
            tags,
            ..
        } => Some((id.as_str(), "tool", *r#override, tags)),
        Record::Gate {
            id,
            r#override,
            tags,
            ..
        } => Some((id.as_str(), "gate", *r#override, tags)),
        Record::Edge {
            id,
            r#override,
            tags,
            ..
        } => Some((id.as_str(), "edge", *r#override, tags)),
        Record::Upstream {
            id,
            r#override,
            tags,
            ..
        } => Some((id.as_str(), "upstream", *r#override, tags)),
        Record::Decision {
            id,
            r#override,
            tags,
            ..
        } => Some((id.as_str(), "decision", *r#override, tags)),
        Record::Acl {
            id,
            r#override,
            tags,
            ..
        } => Some((id.as_str(), "acl", *r#override, tags)),
        Record::Actor {
            id,
            r#override,
            tags,
            ..
        } => Some((id.as_str(), "actor", *r#override, tags)),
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

fn build_exec_flags(
    is_gate: bool,
    enabled: bool,
    on_disabled: OnDisabled,
    is_override: bool,
    has_stdin: bool,
    has_env: bool,
) -> NodeFlags {
    let mut f = NodeFlags::new(0);
    if enabled {
        f = f.with(NodeFlags::ENABLED);
    }
    if matches!(on_disabled, OnDisabled::Pass) {
        f = f.with(NodeFlags::WAIVE_ON_DISABLE);
    }
    if is_override {
        f = f.with(NodeFlags::OVERRIDE);
    }
    if is_gate {
        f = f.with(NodeFlags::IS_GATE);
    }
    if has_stdin {
        f = f.with(NodeFlags::HAS_STDIN);
    }
    if has_env {
        f = f.with(NodeFlags::HAS_ENV);
    }
    f
}

fn build_simple_flags(enabled: bool, is_override: bool) -> NodeFlags {
    let mut f = NodeFlags::new(0);
    if enabled {
        f = f.with(NodeFlags::ENABLED);
    }
    if is_override {
        f = f.with(NodeFlags::OVERRIDE);
    }
    f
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
        let mut tag_limits: BTreeMap<String, usize> = BTreeMap::new();
        let mut states = BTreeMap::new();
        let mut facts = BTreeMap::new();
        let mut execs = BTreeMap::new();
        let mut edges = Vec::new();
        let mut acls = BTreeMap::new();
        let mut actors = BTreeMap::new();
        let mut exec_order = Vec::new();
        let mut records = Vec::new();
        let mut id_locs: BTreeMap<String, (String, &'static str)> = BTreeMap::new();
        let mut tag_interner = TagInterner::new();
        let mut record_tag_bits = BTreeMap::new();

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
                        let msg = e.to_string();
                        if msg.contains("unknown field") {
                            errors.push(
                                ExertError::new(
                                    "E_UNKNOWN_FIELD",
                                    Some(loc),
                                    format!("unknown field in record JSON: {msg}"),
                                )
                                .with_hint(
                                    "remove or rename the unknown field to an allowed key (see schemas/exert.v1.json), then run 'exert -n'",
                                ),
                            );
                        } else {
                            errors.push(
                                ExertError::new(
                                    "E_SCHEMA_JSON",
                                    Some(loc),
                                    format!("invalid record JSON: {msg}"),
                                )
                                .with_hint(
                                    "fix the record JSON against schemas/exert.v1.json and re-run 'exert -n'",
                                ),
                            );
                        }
                        continue;
                    }
                };

                let mut tag_bits = SmallBitSet::new();
                if let Some((id, kind_name, is_override, tags)) = record_meta(&rec) {
                    if !is_valid_record_id(id) {
                        errors.push(
                            ExertError::new(
                                "E_SCHEMA_ID",
                                Some(loc.clone()),
                                format!(
                                    "invalid record id '{id}': must match ^[a-zA-Z][a-zA-Z0-9_-]{{0,31}}$"
                                ),
                            )
                            .with_hint(
                                "use 1..=32 ASCII chars starting with a letter using only letters, digits, '_' or '-' (e.g. 'x03_size', 'x08-living_docs')",
                            ),
                        );
                        continue;
                    }
                    if let Some((prev_loc, prev_kind)) = id_locs.get(id) {
                        if !is_override {
                            errors.push(ExertError::new(
                                "E_DUP_ID",
                                Some(id.to_string()),
                                format!(
                                    "id '{id}' in {loc} conflicts with {prev_loc} (namespace the id or set \"override\": true)"
                                ),
                            ));
                            continue;
                        }
                        if *prev_kind != kind_name {
                            errors.push(
                                ExertError::new(
                                    "E_OVERLAY_KIND",
                                    Some(id.to_string()),
                                    format!(
                                        "cannot override {prev_kind} '{id}' in {prev_loc} with {kind_name} in {loc}"
                                    ),
                                )
                                .with_hint(format!(
                                    "keep kind '{prev_kind}' when overriding '{id}', or choose a distinct id"
                                )),
                            );
                            continue;
                        }
                    }
                    match tag_interner.register_tags(tags, &loc, id) {
                        Ok(bits) => {
                            tag_bits = bits;
                            record_tag_bits.insert(id.to_string(), tag_bits.clone());
                        }
                        Err(tag_errs) => {
                            errors.extend(tag_errs);
                            continue;
                        }
                    }
                    id_locs.insert(id.to_string(), (loc.clone(), kind_name));
                }

                match &rec {
                    Record::Meta {
                        root,
                        initial: init,
                        session_env: s_env,
                        tag_limits: meta_limits,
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
                        for (k, &cap) in meta_limits {
                            if let Err(err) = validate_tag_limit_entry(k, cap, Some(loc.clone())) {
                                errors.push(err);
                                continue;
                            }
                            if let Some(prev) = tag_limits.get(k) {
                                errors.push(
                                    ExertError::new(
                                        "E_TAG_LIMIT",
                                        Some(loc.clone()),
                                        format!("duplicate meta.tag_limits key '{k}' (already set to {prev})"),
                                    )
                                    .with_hint(format!(
                                        "keep only one '{k}' entry in meta.tag_limits (override at runtime with --limit {k}:<N>)"
                                    )),
                                );
                                continue;
                            }
                            tag_limits.insert(k.clone(), cap);
                        }
                    }
                    Record::State {
                        id,
                        enabled,
                        r#override,
                        tags,
                        ..
                    } => {
                        states.insert(
                            id.clone(),
                            StateNode {
                                id: id.clone(),
                                flags: build_simple_flags(*enabled, *r#override),
                                tags: tags.clone(),
                                tag_bits,
                                loc: loc.clone(),
                            },
                        );
                    }
                    Record::Fact {
                        id,
                        enabled,
                        r#override,
                        default,
                        tags,
                        ..
                    } => {
                        facts.insert(
                            id.clone(),
                            FactNode {
                                id: id.clone(),
                                flags: build_simple_flags(*enabled, *r#override),
                                default: default.clone(),
                                tags: tags.clone(),
                                tag_bits,
                                loc: loc.clone(),
                            },
                        );
                    }
                    Record::Tool {
                        id,
                        enabled,
                        on_disabled,
                        r#override,
                        cmd,
                        op,
                        args,
                        stdin,
                        env,
                        needs,
                        timeout_ms,
                        tags,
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
                                flags: build_exec_flags(
                                    false,
                                    *enabled,
                                    *on_disabled,
                                    *r#override,
                                    stdin.is_some(),
                                    !env.is_empty(),
                                ),
                                cmd: cmd.clone(),
                                op: op.clone(),
                                args: args.clone(),
                                stdin: stdin.clone(),
                                env: env.clone(),
                                needs: needs.clone(),
                                timeout_ms: *timeout_ms,
                                root: active_root.clone(),
                                tags: tags.clone(),
                                tag_bits,
                                loc: loc.clone(),
                            },
                        );
                    }
                    Record::Gate {
                        id,
                        enabled,
                        on_disabled,
                        r#override,
                        cmd,
                        op,
                        args,
                        stdin,
                        env,
                        needs,
                        timeout_ms,
                        tags,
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
                                flags: build_exec_flags(
                                    true,
                                    *enabled,
                                    *on_disabled,
                                    *r#override,
                                    stdin.is_some(),
                                    !env.is_empty(),
                                ),
                                cmd: cmd.clone(),
                                op: op.clone(),
                                args: args.clone(),
                                stdin: stdin.clone(),
                                env: env.clone(),
                                needs: needs.clone(),
                                timeout_ms: *timeout_ms,
                                root: active_root.clone(),
                                tags: tags.clone(),
                                tag_bits,
                                loc: loc.clone(),
                            },
                        );
                    }
                    Record::Edge {
                        id,
                        enabled,
                        r#override,
                        from,
                        on,
                        to,
                        priority,
                        gates,
                        effects,
                        fault_to,
                        tags,
                        ..
                    } => {
                        edges.retain(|e: &EdgeNode| e.id != *id);
                        edges.push(EdgeNode {
                            id: id.clone(),
                            flags: build_simple_flags(*enabled, *r#override),
                            from: from.clone(),
                            on: on.clone(),
                            to: to.clone(),
                            priority: *priority,
                            gates: gates.clone(),
                            effects: effects.clone(),
                            fault_to: fault_to.clone(),
                            tags: tags.clone(),
                            tag_bits,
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
                        r#override,
                        roles,
                        kdf_env,
                        token_env,
                        tags,
                        ..
                    } => {
                        if *enabled {
                            actors.insert(
                                id.clone(),
                                ActorNode {
                                    id: id.clone(),
                                    flags: build_simple_flags(*enabled, *r#override),
                                    roles: roles.clone(),
                                    kdf_env: kdf_env.clone(),
                                    token_env: token_env.clone(),
                                    tags: tags.clone(),
                                    tag_bits,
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

        for (k, &cap) in &tag_limits {
            if let Some((axis, val)) = k.split_once('=')
                && tag_interner.bit_of(axis, val).is_none()
            {
                errors.push(
                    ExertError::new(
                        "E_TAG_LIMIT",
                        Some(k.clone()),
                        format!(
                            "meta.tag_limits key '{k}' (limit {cap}) is not declared on any node"
                        ),
                    )
                    .with_hint(format!(
                        "add tag '{axis}: \"{val}\"' to the target node(s) or remove '{k}' from meta.tag_limits, then run 'exert -n'"
                    )),
                );
            }
        }

        if !errors.is_empty() {
            return Err(errors);
        }

        let acl_index = CompiledAclIndex::build(&states, &execs, &edges, &acls, &actors, &records);

        Ok(Self {
            initial,
            session_env,
            tag_limits,
            fingerprint: fnv1a_hex(docs),
            states,
            facts,
            execs,
            edges,
            acls,
            actors,
            exec_order,
            records,
            tag_interner,
            record_tag_bits,
            acl_index,
        })
    }

    /// Returns the four-state resolution status for an executable node ID.
    pub fn node_status(&self, id: &str) -> NodeStatus {
        match self.execs.get(id) {
            Some(node) => node.status(),
            None => NodeStatus::Undefined,
        }
    }

    /// Returns `true` if `state` has an explicit `kind: "state"` circuit-breaker with `enabled: false`.
    pub fn is_state_disabled(&self, state: &str) -> bool {
        self.states
            .get(state)
            .is_some_and(|s| !s.flags.is_enabled())
    }

    /// Returns `true` if a record matches all provided `filters` (AND semantics).
    pub fn matches_filters(
        &self,
        id: &str,
        kind: &str,
        enabled: bool,
        tag_bits: &SmallBitSet,
        filters: &[FilterExpr],
    ) -> bool {
        filters
            .iter()
            .all(|f| f.matches(id, kind, enabled, tag_bits, &self.tag_interner))
    }

    /// Validates and resolves `key=val -> limit` concurrency caps into `(tag_bit_index, max_conc)`.
    pub fn resolve_tag_limits(
        &self,
        limits: &BTreeMap<String, usize>,
    ) -> Result<Vec<(usize, usize)>, Vec<ExertError>> {
        let mut out = Vec::with_capacity(limits.len());
        let mut errs = Vec::new();
        for (k, &cap) in limits {
            if let Err(e) = validate_tag_limit_entry(k, cap, Some(k.clone())) {
                errs.push(e);
                continue;
            }
            let (axis, val) = k.split_once('=').expect("validated '='");
            match self.tag_interner.bit_of(axis, val) {
                Some(bit) => out.push((bit, cap)),
                None => errs.push(
                    ExertError::new(
                        "E_TAG_LIMIT",
                        Some(k.clone()),
                        format!("tag limit '{k}' is not declared on any node in this canon"),
                    )
                    .with_hint(format!(
                        "declare tag '{axis}: \"{val}\"' on a node or fix/remove '{k}' (run 'exert -n' to verify)"
                    )),
                ),
            }
        }
        if errs.is_empty() { Ok(out) } else { Err(errs) }
    }

    /// Computes effective tag bitmask for an edge (its own tags unioned with referenced gates/effects).
    pub fn edge_effective_tag_bits(&self, edge: &EdgeNode) -> SmallBitSet {
        let mut bits = edge.tag_bits.clone();
        for id in edge.gates.iter().chain(edge.effects.iter()) {
            if let Some(node) = self.execs.get(id) {
                bits.union_with(&node.tag_bits);
            }
        }
        bits
    }
}

/// Validates a single JSONL row string, forces `"enabled": false`, and strips any `"on_disabled"` waiver for safe AI staging.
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
        obj.remove("on_disabled");
    }
    let normalized = serde_json::to_string(&val)
        .map_err(|e| ExertError::new("E_STAGE_JSON", None, format!("serialize failed: {e}")))?;
    let _rec: Record = serde_json::from_str(&normalized)
        .map_err(|e| ExertError::new("E_STAGE_SCHEMA", None, format!("schema error: {e}")))?;
    Ok(normalized)
}
