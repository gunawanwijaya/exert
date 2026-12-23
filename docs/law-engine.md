# `exert` Law Engine Contract (`v0.7.0` Baseline -> `v0.8.0` Spec)

**Status:** Architectural Contract & `v0.8.0` Target Specification
**Scope:** Domain-agnostic, single-crate `#![no_std]`-capable Sans-I/O DAG rule engine, two-phase FSA orchestrator, compiled RBAC evaluator, and compact MCP gateway.

---

## 1. Architectural Posture: Law vs. Runtime

`exert` is strictly a **stateless, deterministic Law Engine and compact verification runner**. It owns policy structure, authorization, ordering, and audit provenance—never domain business logic or durable runtime state.

| Owned by `exert` (The Law) | Strictly Owned by Host / Caller (The Runtime) |
| :--- | :--- |
| `.exert.jsonl` parsing, schema validation, and deterministic `canon_sha` / `auth_sha` hashing | Durable multi-day workflow persistence, databases, and crash-recovery queues |
| Compiled `SmallBitSet` RBAC (`acl` + `actor` + fail-closed `--env-file` SHA-256 / Argon2id auth) | Session lifecycle, identity providers, and out-of-band human approval signing |
| Continuous Kahn DAG scheduling (`-j <= 32`, `meta.tag_limits` / `--limit`, whole-token `$id` bindings) | Domain mechanics, workspace/worktree leases, and cross-run semaphores |
| Pausable two-phase FSA transitions (`Session`, `exert_step`, `fault_to` compensation) | Predicate computation, domain math, and stderr/log normalization inside `cmd` or host `op` |
| Compact MCP 2025-11-25 gateway (`/mcp`, `--stdio`/`--http`), `/admin` workbench, and W3C `traceparent` | External network orchestration, LLM calls, prompt memory, or dynamic runtime rule mutation |

**Core Invariants:**
1. **Strict Delegation (No Embedded DSLs):** `exert` does not embed expression evaluators, regex engines, or scripting interpreters. Every `gate` or `tool` delegates evaluation to a local `cmd` subprocess (`cmd` feature) or an in-process host `op` callback (`Session::next_action` / `wasm32` `exert_call` coroutine) returning exclusive `{ "data": ... }` XOR `{ "errors": [...] }`.
2. **Immutable Active Canon:** Untrusted callers never mutate active policy rows at runtime. Policy updates enter only through versioned `.exert.jsonl` files or human-approved staged rows (`stage_disabled_row` forces `"enabled": false` and strips `"on_disabled"` waivers).

---

## 2. Single-Crate Feature Architecture (`adr_001` / `adr_002`)

`exert` remains **one Rust crate** preserving its existing module boundaries (`src/{model,bitset,canon,dag,fsa,rbac,query,otel/ring}.rs` strictly Sans-I/O, verified by `x02_sans_io_purity`):

* **`otel-core` (`0` deps, `#![no_std]` + `alloc`):** Bounded `OtelRing` and OTLP/HTTP JSON encoders.
* **`lite` (`2` deps: `serde`, `serde_json`, `#![no_std]` + `alloc`):** Canon parser, `NodeFlags(u8)`, `SmallBitSet` tag interning, DAG planner, and pausable two-phase FSA `Session`.
* **`rbac` / `query` (`#![no_std]`, implies `lite`):** Precompiled O(1) bitset ACL index and 1-hop graph query engine.
* **`conv` (implies `lite`, `roxmltree`):** Static workflow transducers (BPMN, DMN, CMMN, ASL, GitHub Actions).
* **`ffi` (`std`):** Quarantined C ABI & `wasm32` `exert_call` coroutine exports (`src/unsafe_ffi.rs`).
* **`cmd` / `cli` (`std`):** Work-conserving parallel subprocess runner (`src/runner.rs`) and air-gapped CLI binary (`src/main.rs`).
* **`mcp` (`std`, `cmd`, `rbac`, `query`, `otel`, `argon2`, `hmac`, `sha2`):** Loopback HTTP/stdio MCP gateway, auth/ACL enforcement, and `/admin` workbench routes (`src/serve/`).

---

## 3. Canon Model, Overlays & Cryptographic Provenance

### 3.1 Canonical Identifiers, `kind` Taxonomy & Row-Level `tags`
* **Record Kinds (`"kind"`):** `meta`, `fact` (static canon defaults such as `cfg_budgets`), `gate`, `tool`, `edge`, `state`, `acl`, `actor`, `decision` (plus optional `v0.8.0` `drop` tombstone).
* **Canonical Record IDs:** Must match `^[a-zA-Z][a-zA-Z0-9_-]{0,31}$` (`is_valid_record_id`); malformed IDs fail closed at load time (`E_SCHEMA_ID`).
* **Row-Level `tags`:** Keys and values match lowercase `^[a-z][a-z0-9_-]*$` (`is_valid_tag_slug`). Scalar string = **mutex** axis (`"speed": "fast"`, `"cpu": "heavy"`); array = **set** axis (`"stack": ["rust", "web"]`). Mixed scalar/array usage for the same key fails closed globally.
* **Bindings:** Whole-token `$id`, `...$id`, and `$root` substitution only; missing inputs fail closed with `E_FACT_MISSING`.

### 3.2 Fail-Closed Multi-File Overlays (`-f base.jsonl -f patch.jsonl`)
1. **Fail-Closed Duplicate Default (`v0.7.0` shipped):** Sharing a record `id` across `-f` files fails closed with `E_DUP_ID` (reporting both locations) unless the later row sets explicit `"override": true` (`NodeFlags`).
2. **Kind Preservation:** Overriding an existing `id` with a different `"kind"` fails closed (`E_OVERLAY_KIND`).
3. **Explicit Tombstones (`v0.8.0` target):** `{"kind":"drop","id":"<canonical_id>"}` removes a previously declared row cleanly; dropping an unknown ID fails closed (`E_OVERLAY_UNKNOWN_ID`) so stale overlays cannot silently no-op.
4. **`meta.tag_limits` Merging:** `meta.tag_limits` (e.g., `{"cpu=heavy":1,"stack=web":1}`) is validated against declared node tags and overridable at runtime via `--limit <key>=<value>:<N>`.

### 3.3 Metadata vs. Provenance Hashing (`v0.8.0` Target)
A `.jsonl` file cannot embed its own cryptographic digest. Provenance stays strictly external to authoring metadata:
* **Authoring metadata** (`$schema`, `root`, `initial`, `tag_limits`, `session_env`) lives in `{"kind":"meta", ...}` and is hashed as input.
* **`canon_sha` (32-byte lowercase hex SHA-256):** Computed deterministically at load time over LF-normalized, length-prefixed policy inputs (`-f` policy files). Never stored inside `.exert.jsonl`.
* **`auth_sha` (32-byte lowercase hex SHA-256):** Computed separately over auth records (`actor`/`acl` files) so rotating an actor Bearer token does not falsely invalidate in-flight runs pinned to `canon_sha`.
* **External Pinning:** `exert` stamps `canon_sha` into verdict envelopes and OTel spans. Callers pin policy stability via `expect_canon_sha` (or `--expect-canon-sha <hex>`), failing closed with `E_CANON_DRIFT` on mismatch.

---

## 4. Stateless Verdict Envelopes, Static Hints & `expected_rev` (`v0.8.0` Target)

All MCP `tools/call` responses emit a **single compact JSON object inside `content[0].text`** (no duplicated `structuredContent` payload), preserving `{ "data": ... }` XOR `{ "errors": [...] }` parity.

### 4.1 Verdict Classes (Delegated Outcome Classification)
Host `op` handlers, `cmd` gates, and `exert`'s own RBAC/FSA guards classify outcomes into four machine-readable verdict classes:

| `verdict` | Semantics | Caller Contract |
| :--- | :--- | :--- |
| **`ALLOW`** | RBAC, DAG prerequisites, and delegated gate/op checks all passed. | Proceed with action or commit returned `next_state` / `next_rev`. |
| **`SOFT_DENY`** | Recoverable policy, stage, or delegated gate rejection. | Safe to surface `code`, `id`, and human-authored static `hint` so caller can revise within budget. |
| **`HARD_HALT`** | Terminal boundary breach (`401`/`403` auth, `E_CANON_DRIFT`, `E_CONFLICT`, hard circuit breaker). | Terminate immediately; do **not** retry or negotiate. |
| **`PAUSE`** | Technical gates passed, awaiting an external gate or out-of-band approval. | Park run safely without failing; resume once external precondition is supplied. |

* **Static Hints Only:** Optional `hint` strings are human-authored in `.exert.jsonl` (or deterministic `ExertError.hint` diagnostics). Agents never write live shared hints or preferences directly into active canons.
* **Stateless Optimistic Concurrency (`expected_rev`):** `exert_step` stays stateless in `lite` (caller supplies `state`, `event`, optional `expected_rev`, and `expect_canon_sha`). In `exert serve`, an ephemeral per-session revision counter rejects stale concurrent transitions fail-closed with `E_CONFLICT`.

---

## 5. Runner Hardening & W3C `traceparent` Parity (`v0.8.0` Target)

1. **Tag-Scoped Concurrency (`v0.7.0` shipped, dogfooded):** Continuous work-conserving `thread::scope` dispatch honors `meta.tag_limits` (e.g., `"cpu=heavy": 1`, `"stack=web": 1`) so benchmark gates never contend under `-j 4`.
2. **Subprocess Output Budgets & Secret Scrubbing (`v0.8.0` target):** Gate stdout/stderr captured by `src/runner.rs` is scrubbed against all loaded `--env-file` secret values (`[REDACTED]`) and deterministically head/tail truncated to a configured byte ceiling before serialization into `content[0].text`.
3. **W3C `traceparent` Correlation (`v0.8.0` target):**
   * **Inbound:** Extracts W3C `traceparent` (and `tracestate`) from HTTP headers on `POST /mcp` and from JSON-RPC `params._meta.traceparent` on `--stdio`.
   * **Internal Spans:** Stamps child spans (`exert.policy.eval`, `exert.step.eval`, `exert.gate.run`) in `OtelRing` / OTLP JSON export with `exert.rule_id`, `exert.verdict`, `exert.error_code`, `exert.eval_us`, and `exert.canon_sha`.
   * **Outbound:** Injects the active child `TRACEPARENT` environment variable into every subprocess spawned by `exert_check`.
