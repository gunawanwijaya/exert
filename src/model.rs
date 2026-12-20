//! Core data types for `.exert.jsonl` records, Sans-I/O calls, tags, and `{ data }` XOR `{ errors }` envelopes.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};
use serde_json::Value;

fn default_true() -> bool {
    true
}

/// Policy applied when a demanded `gate` or `tool` has `"enabled": false`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnDisabled {
    /// Fail closed with `E_NODE_DISABLED` whenever this node is demanded (default).
    #[default]
    Reject,
    /// Auto-pass without executing and record the node ID in `waived`.
    Pass,
}

impl OnDisabled {
    /// Returns `true` for the default `Reject` policy (used to omit default fields on serialize).
    pub fn is_reject(&self) -> bool {
        matches!(self, Self::Reject)
    }
}

/// Four-state resolution status for an executable node ID inside a compiled canon.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeStatus {
    /// ID is not declared in the canon (always fails closed with `E_UNKNOWN_NODE`).
    Undefined = 0,
    /// Declared with `"enabled": true` (executes normally).
    Enabled = 1,
    /// Declared with `"enabled": false` and `"on_disabled": "reject"` (fails closed when demanded).
    DisabledReject = 2,
    /// Declared with `"enabled": false` and `"on_disabled": "pass"` (waived when demanded).
    DisabledPass = 3,
}

/// Tag value encoding structural cardinality: scalar string = mutex category, array = composite set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TagValue {
    /// Mutually exclusive category value (`1-of-N`).
    Scalar(String),
    /// Overlapping composite set membership (`1..N`).
    Set(Vec<String>),
}

/// Row-level lowercase tag map (`{ "speed": "fast", "stack": ["rust", "web"] }`).
pub type TagMap = BTreeMap<String, TagValue>;

/// Tagged `.exert.jsonl` record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Record {
    /// File-level metadata header declaring schema, relative working root, and optional initial FSA state.
    Meta {
        /// Optional JSON Schema URI or local path.
        #[serde(rename = "$schema", skip_serializing_if = "Option::is_none")]
        schema: Option<String>,
        /// Working directory relative to this `.jsonl` file for its `cmd` handlers.
        #[serde(skip_serializing_if = "Option::is_none")]
        root: Option<String>,
        /// Optional initial state for FSA workflows.
        #[serde(skip_serializing_if = "Option::is_none")]
        initial: Option<String>,
        /// Optional env var key holding the 64-hex-char HMAC-SHA256 session cookie secret.
        #[serde(skip_serializing_if = "Option::is_none")]
        session_env: Option<String>,
        /// Optional per-tag concurrency limits (`{ "speed=slow": 1 }`, values in `1..=32`).
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        tag_limits: BTreeMap<String, usize>,
    },
    /// Optional explicit FSA state declaration acting as a runtime circuit-breaker when `enabled: false`.
    State {
        /// Globally unique state identifier.
        id: String,
        /// Whether transitions entering or leaving this state are allowed (`true` by default).
        #[serde(default = "default_true")]
        enabled: bool,
        /// Explicit opt-in to override an earlier state record with the same `id`.
        #[serde(rename = "override", default)]
        r#override: bool,
        /// Optional lowercase tag map.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        tags: TagMap,
        /// Optional human/agent description.
        #[serde(skip_serializing_if = "Option::is_none")]
        desc: Option<String>,
    },
    /// Runtime input binding slot supplied via `-d`, `stdin`, or host API.
    Fact {
        /// Globally unique record identifier.
        id: String,
        /// Whether this record is active (`true` by default).
        #[serde(default = "default_true")]
        enabled: bool,
        /// Explicit opt-in to override an earlier record with the same `id`.
        #[serde(rename = "override", default)]
        r#override: bool,
        /// Optional default JSON value used when caller omits this fact.
        #[serde(skip_serializing_if = "Option::is_none")]
        default: Option<Value>,
        /// Optional lowercase tag map.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        tags: TagMap,
        /// Optional human/agent description.
        #[serde(skip_serializing_if = "Option::is_none")]
        desc: Option<String>,
    },
    /// External data producer or Phase-2 transition effect.
    Tool {
        /// Globally unique record identifier.
        id: String,
        /// Whether this tool is active.
        #[serde(default = "default_true")]
        enabled: bool,
        /// Policy when `enabled: false` (`"reject"` default, or `"pass"` explicit waiver).
        #[serde(default, skip_serializing_if = "OnDisabled::is_reject")]
        on_disabled: OnDisabled,
        /// Explicit opt-in to override an earlier record with the same `id`.
        #[serde(rename = "override", default)]
        r#override: bool,
        /// Subprocess argv template (`$id`, `$id.path`, `...$id`).
        #[serde(skip_serializing_if = "Option::is_none")]
        cmd: Option<Vec<String>>,
        /// Host-bound operation name (for `lib`, `ffi`, and `wasm32` hosts).
        #[serde(skip_serializing_if = "Option::is_none")]
        op: Option<String>,
        /// Structured JSON arguments template for `op` handlers.
        #[serde(skip_serializing_if = "Option::is_none")]
        args: Option<Vec<Value>>,
        /// Optional `$id` reference serialized to subprocess `stdin`.
        #[serde(skip_serializing_if = "Option::is_none")]
        stdin: Option<String>,
        /// Optional subprocess environment bindings (whole-token `$id.path` or literal values).
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        env: BTreeMap<String, String>,
        /// Optional ordering-only prerequisite tool/gate IDs for deterministic parallel waves.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        needs: Vec<String>,
        /// Optional execution timeout in milliseconds.
        #[serde(skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u64>,
        /// Optional lowercase tag map.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        tags: TagMap,
        /// Optional human/agent description.
        #[serde(skip_serializing_if = "Option::is_none")]
        desc: Option<String>,
    },
    /// Predicate node returning `{ data }` (pass) XOR `{ errors }` (fail).
    Gate {
        /// Globally unique record identifier.
        id: String,
        /// Whether this gate is active.
        #[serde(default = "default_true")]
        enabled: bool,
        /// Policy when `enabled: false` (`"reject"` default, or `"pass"` explicit waiver).
        #[serde(default, skip_serializing_if = "OnDisabled::is_reject")]
        on_disabled: OnDisabled,
        /// Explicit opt-in to override an earlier record with the same `id`.
        #[serde(rename = "override", default)]
        r#override: bool,
        /// Subprocess argv template (`$id`, `$id.path`, `...$id`).
        #[serde(skip_serializing_if = "Option::is_none")]
        cmd: Option<Vec<String>>,
        /// Host-bound operation name (for `lib`, `ffi`, and `wasm32` hosts).
        #[serde(skip_serializing_if = "Option::is_none")]
        op: Option<String>,
        /// Structured JSON arguments template for `op` handlers.
        #[serde(skip_serializing_if = "Option::is_none")]
        args: Option<Vec<Value>>,
        /// Optional `$id` reference serialized to subprocess `stdin`.
        #[serde(skip_serializing_if = "Option::is_none")]
        stdin: Option<String>,
        /// Optional subprocess environment bindings (whole-token `$id.path` or literal values).
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        env: BTreeMap<String, String>,
        /// Optional ordering-only prerequisite tool/gate IDs for deterministic parallel waves.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        needs: Vec<String>,
        /// Optional execution timeout in milliseconds.
        #[serde(skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u64>,
        /// Optional lowercase tag map.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        tags: TagMap,
        /// Optional human/agent description.
        #[serde(skip_serializing_if = "Option::is_none")]
        desc: Option<String>,
    },
    /// Priority-ordered FSA business-process transition.
    Edge {
        /// Globally unique record identifier.
        id: String,
        /// Whether this edge is active.
        #[serde(default = "default_true")]
        enabled: bool,
        /// Explicit opt-in to override an earlier record with the same `id`.
        #[serde(rename = "override", default)]
        r#override: bool,
        /// Source state name.
        from: String,
        /// Triggering event name.
        on: String,
        /// Target state name on Phase 1 + Phase 2 success.
        to: String,
        /// Higher priority edges evaluate first for the same `(from, on)`.
        #[serde(default)]
        priority: i32,
        /// Phase-1 guard gate IDs required before transitioning.
        #[serde(default)]
        gates: Vec<String>,
        /// Phase-2 effect tool IDs run after all Phase-1 gates pass.
        #[serde(default)]
        effects: Vec<String>,
        /// Optional compensating target state if a Phase-2 effect fails.
        #[serde(skip_serializing_if = "Option::is_none")]
        fault_to: Option<String>,
        /// Optional lowercase tag map.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        tags: TagMap,
        /// Optional human/agent description.
        #[serde(skip_serializing_if = "Option::is_none")]
        desc: Option<String>,
    },
    /// Persistent stdio MCP upstream proxy definition.
    Upstream {
        /// Globally unique record identifier.
        id: String,
        /// Whether this upstream is active.
        #[serde(default = "default_true")]
        enabled: bool,
        /// Explicit opt-in to override an earlier record with the same `id`.
        #[serde(rename = "override", default)]
        r#override: bool,
        /// Command argv used to spawn the stdio MCP child server.
        cmd: Vec<String>,
        /// Allowed tool name patterns (`*`, exact, or `prefix*`).
        allow: Vec<String>,
        /// Optional lowercase tag map.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        tags: TagMap,
        /// Optional human/agent description.
        #[serde(skip_serializing_if = "Option::is_none")]
        desc: Option<String>,
    },
    /// Inert architectural decision record co-located in `.exert.jsonl`.
    Decision {
        /// Globally unique record identifier.
        id: String,
        /// Whether this record is active.
        #[serde(default = "default_true")]
        enabled: bool,
        /// Explicit opt-in to override an earlier record with the same `id`.
        #[serde(rename = "override", default)]
        r#override: bool,
        /// Short decision title.
        title: String,
        /// Rationale behind the decision.
        reason: String,
        /// Optional ISO-8601 date stamp.
        #[serde(skip_serializing_if = "Option::is_none")]
        ts: Option<String>,
        /// Optional lowercase tag map.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        tags: TagMap,
    },
    /// Declarative role-based permission list.
    Acl {
        /// Globally unique role identifier (e.g. `role.admin`).
        id: String,
        /// Whether this ACL role is active.
        #[serde(default = "default_true")]
        enabled: bool,
        /// Explicit opt-in to override an earlier record with the same `id`.
        #[serde(rename = "override", default)]
        r#override: bool,
        /// Allowed action patterns (`*`, `admin:*`, `mcp:call:exert_*`, `step:state:event`, etc.).
        #[serde(default)]
        allow: Vec<String>,
        /// Optional lowercase tag map.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        tags: TagMap,
        /// Optional human/agent description.
        #[serde(skip_serializing_if = "Option::is_none")]
        desc: Option<String>,
    },
    /// Human (`kdf_env`) XOR agent (`token_env`) principal mapped to `acl` roles via explicit env keys.
    Actor {
        /// Globally unique actor identifier.
        id: String,
        /// Whether this actor is active.
        #[serde(default = "default_true")]
        enabled: bool,
        /// Explicit opt-in to override an earlier record with the same `id`.
        #[serde(rename = "override", default)]
        r#override: bool,
        /// Assigned `acl` role IDs.
        #[serde(default)]
        roles: Vec<String>,
        /// Explicit env var key holding the Argon2id PHC string (mutually exclusive with `token_env`).
        #[serde(skip_serializing_if = "Option::is_none")]
        kdf_env: Option<String>,
        /// Explicit env var key holding the 64-char hex SHA-256 token digest (mutually exclusive with `kdf_env`).
        #[serde(skip_serializing_if = "Option::is_none")]
        token_env: Option<String>,
        /// Optional lowercase tag map.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        tags: TagMap,
        /// Optional human/agent description.
        #[serde(skip_serializing_if = "Option::is_none")]
        desc: Option<String>,
    },
}

/// Resolved external handler specification for a `tool` or `gate` call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Handler {
    /// Subprocess argv invocation anchored to `cwd`.
    Cmd {
        /// Resolved argv vector.
        argv: Vec<String>,
        /// Working directory resolved from the defining file's `meta.root`.
        cwd: String,
        /// Resolved process environment bindings.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        env: BTreeMap<String, String>,
    },
    /// Host-bound native, FFI, or WASM operation.
    Op {
        /// Operation name.
        op: String,
        /// Resolved JSON arguments.
        args: Vec<Value>,
    },
}

/// Outbound Sans-I/O call yielded by [`crate::Session::next_action`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CallReq {
    /// Node `id` being evaluated.
    pub id: String,
    /// Resolved `cmd` or `op` handler.
    pub handler: Handler,
    /// Optional resolved JSON payload for `stdin`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stdin: Option<Value>,
    /// Optional timeout in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}

/// Structured diagnostic error entry inside [`Envelope::Errors`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExertError {
    /// Machine-readable error code (e.g. `E_DUP_ID`, `E_FACT_MISSING`, `E_GATE_FAILED`).
    pub code: String,
    /// Optional offending node, state, or file coordinate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Line-oriented human/agent diagnostic messages.
    pub msg: Vec<String>,
    /// Optional structured error details.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<alloc::boxed::Box<Value>>,
    /// Optional concrete remediation follow-up hint.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl ExertError {
    /// Constructs a structured error with a single message line.
    pub fn new(code: impl Into<String>, id: Option<String>, msg: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            id,
            msg: alloc::vec![msg.into()],
            detail: None,
            hint: None,
        }
    }

    /// Attaches a concrete remediation hint explaining how to fix the error.
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

/// Exclusive `{ "data": ... }` XOR `{ "errors": [...] }` wire envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Envelope {
    /// Success payload.
    Data {
        /// Result JSON value.
        data: Value,
    },
    /// Failure payload.
    Errors {
        /// Non-empty list of errors.
        errors: Vec<ExertError>,
    },
}

impl Envelope {
    /// Creates a success envelope wrapping `data`.
    pub fn ok(data: Value) -> Self {
        Self::Data { data }
    }

    /// Creates a failure envelope wrapping one or more errors.
    pub fn err(errors: Vec<ExertError>) -> Self {
        Self::Errors { errors }
    }

    /// Returns `true` when this envelope is [`Envelope::Data`].
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Data { .. })
    }
}

/// Step output yielded by the single-call Sans-I/O [`crate::Session::next_action`] coroutine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum StepOut {
    /// Engine requires the host to execute `call` and resume with an [`Envelope`].
    Call {
        /// Call specification to execute.
        call: CallReq,
    },
    /// Evaluation finished with a terminal `{ data }` XOR `{ errors }` envelope.
    Done {
        /// Final result envelope.
        result: Envelope,
    },
}

/// Parallel wave output yielded by [`crate::Session::next_ready_batch`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum BatchOut {
    /// Engine yields one or more independent ready calls that may execute concurrently.
    Calls {
        /// Independent ready call specifications for the current DAG wave.
        calls: Vec<CallReq>,
    },
    /// Evaluation finished with a terminal `{ data }` XOR `{ errors }` envelope.
    Done {
        /// Final result envelope.
        result: Envelope,
    },
}
