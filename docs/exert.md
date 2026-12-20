# <img src="./../assets/exert.svg" alt="exert" width="28" height="28" align="absmiddle" /> Exert v0.7.0 Architecture & Operations Manual

Exert is a deterministic DAG rule engine, two-phase Finite State Automaton (FSA) orchestrator, zero-dependency OpenTelemetry OTLP/HTTP JSON tee, and bounded MCP 2025-11-25 gateway packaged in a single `#![no_std]`-capable Rust crate.

## Design Philosophy

Exert treats workflow orchestration as a **deterministic kernel problem**, not a scripting platform:

* **Orchestrator owns graph/policy/audit; host owns side effects:** The Sans-I/O core never shells out, opens sockets, or fabricates mock tool outputs.
* **Fail-closed by default:** Unknown JSON fields (`E_UNKNOWN_FIELD` + `hint`), duplicate IDs (`E_DUP_ID`), missing facts (`E_FACT_MISSING`), and tag-axis conflicts (`E_TAG_TYPE_CONFLICT`) reject before execution.
* **Bounded everything:** Explicit caps on worker threads (`32`), HTTP headers/bodies, SSE streams, and OTel/run rings keep memory predictable.

## 1. Crate Topology & Feature Matrix

All dependencies in `Cargo.toml` are `optional = true` so callers can pull only the exact surface they need:

| Feature | `no_std` | Dependencies | Scope |
| :--- | :---: | :--- | :--- |
| `otel-core` | Yes (`alloc`) | `0` | `OtelRing`, OTel signal structs, zero-dep OTLP/HTTP JSON encoders (`/v1/{traces,logs,metrics}`) |
| `lite` | Yes (`alloc`) | `serde`, `serde_json` | `SmallBitSet`, `NodeFlags(u8)`, `Canon`, `dag`, `fsa::Session`, `Record`, `Envelope` |
| `rbac` | Yes (`alloc`) | `lite` | Precompiled `SmallBitSet` ACL evaluator (`src/rbac.rs`) |
| `query` | Yes (`alloc`) | `lite` | Keyword, kind, tag-bitset search, and 1-hop bidirectional DAG/FSA/RBAC neighbors (`src/query.rs`) |
| `conv` | Yes (`alloc`) | `lite`, `roxmltree` | Bidirectional BPMN 2.0, DMN 1.3, CMMN 1.1, AWS ASL, and GitHub Actions transducers |
| `std` | No | `lite` | Standard library support |
| `otel` | No | `std`, `otel-core` | Thread-safe `OtelHub`, bounded NDJSON local persistence (`EXERT_OTEL_FILE`), background `OtlpHttpExporter` |
| `ffi` | No | `std` | Quarantined C ABI & `wasm32-unknown-unknown` `exert_call` coroutine (`src/unsafe_ffi.rs`) |
| `cmd` | No | `std` | Work-conserving subprocess runner with unified `jobs` (`0` = auto, `1..=32`), `meta.tag_limits`/`--limit`, wall `elapsed_ms`, ANSI stripping, timeouts, and cancellation |
| `cli` | No | `std`, `cmd` | Native `exert` CLI binary (`src/main.rs`) |
| `mcp` | No | `std`, `cmd`, `rbac`, `query`, `otel`, `argon2`, `hmac`, `sha2` | Bounded loopback HTTP/stdio MCP 2025-11-25 server, Argon2id/HMAC auth, and Admin Workbench |

Cross-target portability verified on `thumbv6m-none-eabi` (`otel-core`) and `wasm32-unknown-unknown` (`otel-core`, `lite,rbac,query,conv`, `ffi`).

## 2. `.exert.jsonl` v0.7 Schema & Execution Semantics

Every line in `.exert.jsonl` (or every `*.jsonl` file in a folder passed via `-f dir/`) is a single self-contained JSON object validated against `schemas/exert.v1.json`. Blank internal lines are forbidden; only one trailing EOF newline is permitted.

### Record Kinds

* `meta`: File-level header (`$schema`, relative `root`, `initial` FSA state, `session_env` key for 64-hex HMAC secret, optional `tag_limits` map of `"key=val": 1..=32`). All record kinds and `Handler` variants enforce `#[serde(deny_unknown_fields)]` (`E_UNKNOWN_FIELD` + `ExertError.hint`).
* `state`: Explicit FSA state circuit-breaker. Setting `"enabled": false` blocks transitions entering or leaving that state (`E_STATE_DISABLED`) at runtime while remaining statically valid.
* `fact`: Named runtime input binding slot with optional `default`.
* `tool`: Data producer or Phase-2 transition effect (`cmd` XOR `op`, optional `args`, `stdin`, `env`, `needs`, `timeout_ms`, `on_disabled`).
* `gate`: Predicate node returning `{ "data": ... }` (pass) XOR `{ "errors": [...] }` (fail).
* `edge`: Priority-ordered FSA transition (`from`, `on`, `to`, `priority`, `gates`, `effects`, optional compensating `fault_to`).
* `upstream`: Persistent stdio MCP proxy child (`cmd`, `allow` glob patterns) exposed as `<upstream_id>__<tool>`.
* `decision`: Inert architectural decision record (`title`, `reason`, `ts`).
* `acl`: Named role allowlist (`allow` patterns such as `admin:*`, `mcp:call:exert_*`, `probe:draft`, `step:draft:submit`).
* `actor`: Principal bound to `acl` roles using strict XOR credentials: `kdf_env` (Argon2id human login) XOR `token_env` (SHA-256 hex bearer token).

### Closed VM Controls (`NodeFlags`) vs. Open Lowercase `tags` (`SmallBitSet`)

* **Closed VM flags (`NodeFlags(u8)`):** `enabled` (`bool`), `on_disabled` (`"reject" | "pass"`), and `override` (`bool`) are explicit schema fields packed into a 1-byte bitmask because `Session` branches directly on them.
  * Four-state executable status: `Undefined` (`E_UNKNOWN_NODE`), `Enabled`, `DisabledReject` (`E_NODE_DISABLED`), `DisabledPass` (auto-waived and listed in `waived`; never fabricates fake data for downstream `$id` data consumers).
* **Open taxonomy (`tags`):** Unreserved lowercase slugs (`^[a-z][a-z0-9_-]*$`) interned into inline-fast `SmallBitSet` (`u64` inline for `< 64` bits, spilling to `Box<[u64]>`).
  * Scalar string (`"speed": "fast"`) declares a mutually exclusive (`mutex`) axis.
  * Non-empty unique string array (`"stack": ["rust", "web"]`) declares a composite (`set`) axis.
  * Mixing scalar and array on the same key across a canon fails closed with `E_TAG_TYPE_CONFLICT`.

### Whole-Token Bindings, Ordering `needs`, and Continuous Dispatch

* Every `$id`, `$id.path`, `...$id` (array spread), `stdin`, and `env` binding is whole-token (no shell interpolation) and fails closed with `E_FACT_MISSING` before spawning.
* `needs` declares ordering-only prerequisites without data passing. Ready nodes dispatch continuously as soon as prerequisites complete via a work-conserving `thread::scope` pool (`jobs`: `0` = CPU cores capped at `32`, `1..=32` explicit, `> 32` hard error `E_JOBS` across CLI/HTTP/MCP), emitting live `RunEvent` updates to CLI `--progress`, MCP `notifications/progress`, and `/admin/sse` (`event: run`). Optional `meta.tag_limits` and CLI `--limit <key>=<val>:<N>` cap concurrent execution per declared tag slug. `fsa::Session` reports cumulative `stage_total_ms`; `runner.rs` stamps true wall-clock `elapsed_ms` at the host boundary. If any upstream `$id` or `needs` dependency fails, downstream dependents are skipped cleanly.
* `exert -F <expr>` filters check targets using `key=v1,v2`, `key!=v1`, `@kind=gate|tool`, `@id=glob*`, or `@enabled=true|false` (AND across repeated `-F`, OR across comma values).

### Quirks & Sharp Edges

* **No internal blank lines:** `.exert.jsonl` rejects blank lines inside a canon (only one trailing EOF newline is allowed).
* **Whole-token bindings only:** `$id`, `...$id`, `stdin`, and `env` do not perform shell or substring interpolation. * **Global tag-axis lock:** Declaring `"speed"` as a scalar in one file and an array in another fails closed across the merged canon. * **`DisabledPass` does not mock outputs:** Waived nodes skip execution and appear in `waived`; downstream `$id` consumers still require real data.
* **`stage_total_ms` vs. `elapsed_ms`:** Parallel/continuous runs accumulate per-stage durations in `stage_total_ms`; wall-clock latency is `elapsed_ms`.

### Hard Limitations & Non-Goals

* **Not a durable cluster:** No built-in multi-host consensus, distributed queues, or automatic crash-recovery sagas (use Temporal/Restate).
* **Subprocess cost on CLI:** `cmd` nodes spawn OS processes; high-frequency micro-checks belong in embedded `lite` Rust.
* **Structural `conv` IR:** BPMN/DMN/CMMN/ASL/GHA conversions preserve graph structure, not vendor-specific runtime semantics.

## 3. OpenTelemetry (`exert::otel`)

* **Sans-I/O core (`otel-core`):** `OtelRing` stores bounded spans, logs, and metrics with caller-supplied Unix nanosecond timestamps and encodes spec-compliant OTLP/HTTP JSON batches (`/v1/traces`, `/v1/logs`, `/v1/metrics`) plus host snapshots (`encode_host_bundle_json`).
* **Native tee (`otel`):** `OtelHub::from_env()` tees every `exec.node.*` (real per-thread `(start_ns, end_ns)` overlapping intervals) and `mcp.tool.*` signal into the in-memory ring, optional bounded local NDJSON file (`EXERT_OTEL_FILE`, compacted automatically above 1 MiB), and optional background OTLP/HTTP exporter (`OTEL_EXPORTER_OTLP_ENDPOINT`, `OTEL_EXPORTER_OTLP_HEADERS`, `OTEL_SERVICE_NAME`, `OTEL_RESOURCE_ATTRIBUTES`).
* **Wire parity:** Verified 1:1 against official `opentelemetry-proto v0.31` structs in the isolated `tests/otel-parity/` package (kept outside root `Cargo.lock`).

## 4. MCP 2025-11-25 Gateway, Auth & Admin Workbench

* **Transports:** `exert serve --stdio` (newline JSON-RPC) and `exert serve --http [-p <port>]` (loopback `127.0.0.1:7437` default).
* **Bounded HTTP hardening:** Enforces `16 KiB` header cap (`431`), `8 MiB` body cap (`413`), `64` max concurrent connections (`503`), `16` max concurrent SSE streams (`503`), loopback-only `Origin` validation (`403`), per-process `X-Exert-Csrf` header on mutations, and `Cache-Control: no-store` / `X-Frame-Options: DENY` / `X-Content-Type-Options: nosniff`.
* **Auth & RBAC:** Provision credentials into gitignored `0600` `.exert.env` via `exert auth <session|passwd|token>`. Concrete `probe:<state>`, `step:<state>:<event>`, `mcp:call:<tool>`, and `admin:*` permissions compile into `SmallBitSet` bitmasks checked in O(1); `exert -n` fails closed on unknown concrete ACL targets (`E_ACL_UNKNOWN_TARGET`).
* **Admin API (`schemas/openapi.admin.json`):** Strict `#[serde(deny_unknown_fields)]` request bodies, `ExertError.hint` with boxed `detail`, unified `jobs: 0..=32` on `/admin/check` and MCP `exert_check`, and single-truth OpenAPI 3.1.0 spec covering `/admin/me`, `/admin/login`, `/admin/logout`, `/admin/canon` (including `tag_limits`), `/admin/save` (multi-file CAS with fingerprint `409`), `/admin/check`, `/admin/probe`, `/admin/step`, `/admin/fs` (root-sandboxed directory listing), `/admin/otel/buffer`, and `/admin/sse` (`otel`, `run`, and `canon` frames).
* **Admin Workbench (`web/admin/`):** Built on `lmnop@0.6.1` (`lmnop/lmn`, `lmnop/op`, `lmnop/op/stream`, `lmnop/layar`, `lmnop/davis/{da/ring,da/topology,vis/spark,vis/line,vis/area,vis/graph,vis/gov}`) and packed by `make ui` into self-contained `target/.cache/exert/bundle/admin.min.html` (see [`docs/web-admin.md`](./web-admin.md)).
