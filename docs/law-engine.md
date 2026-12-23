# `exert` Law Engine Contract & Scope Boundaries

**Status:** Authoritative Scope Contract (`v0.7.0` Baseline -> `v0.8.0` Final Freeze)
**Scope:** Domain-agnostic, single-crate `#![no_std]`-capable Sans-I/O DAG rule engine, two-phase FSA orchestrator, compiled RBAC evaluator, zero-dep OTLP tee, and bounded MCP gateway.

---

## 1. The Four-Clause `exert` Law (Non-Negotiable)

Every change proposed for `exert` MUST pass all four clauses or be delegated to the caller:

1. **Verdict Only (`data` XOR `errors`):** `exert` validates canon structure, RBAC bitsets, DAG dependencies, and FSA transitions, then returns `{ "data": ... }` XOR `{ "errors": [{ code, id, msg, hint }] }`. It never decides what the caller should do next (retry, pause, escalate, or halt).
2. **Delegate All Computation:** Predicates, domain math, log/stderr normalization, and cryptographic policy pinning belong in the caller (`cmd` subprocess, host `op` callback, or outer wrapper). Zero embedded DSLs, zero scripting engines, zero hand-rolled crypto.
3. **Stateless Core, Closed VM Flags:** `exert` holds zero cross-request run state (only file-edit CAS on `fingerprint` in `/admin/save`). Do not introduce new record `kind`s when `NodeFlags` (`enabled`, `on_disabled`, `override`) already express the behavior.
4. **Zero Speculative Complexity:** Do not add abstractions for downstream consumers until a concrete caller hits a blocker that cannot be solved cleanly outside `exert`.

---

## 2. Hard Scope & Bounds: Inside vs. Outside `exert`

| Concern | Inside `exert` (Owned & Enforced) | Outside `exert` (Strictly Delegated to Caller) |
| :--- | :--- | :--- |
| **Canon & Schema** | `.exert.jsonl` parsing, `^[a-zA-Z][a-zA-Z0-9_-]{0,31}$` IDs, `E_DUP_ID`, `E_OVERLAY_KIND` (reject cross-kind `"override": true`), `SmallBitSet` row `tags` (scalar = mutex, array = set), whole-token `$id`/`...$id`/`$root` bindings, `fingerprint` (FNV-1a CAS ETag). | Tombstone record kinds (`drop`), JSON-patch DSLs, cryptographic canon signing/pinning (`sha256sum` or host hash before `OP_LOAD`), domain-specific manifests. |
| **Rules & Predicates** | DAG topological planning (`needs` + `$id`), compiled `SmallBitSet` RBAC (`acl` + `actor`), two-phase FSA transitions (`Session`, `probe`, `step`, `fault_to` compensation), four-state `enabled` / `on_disabled` (`reject` / `pass`). | Embedded expression evaluators, numeric/float comparisons, regex engines, scripting languages, business rules, or game/workflow mechanics. |
| **Execution & Concurrency** | Work-conserving local `thread::scope` pool (`-j <= 32`), intra-run `meta.tag_limits` / `--limit`, pausable Sans-I/O coroutine (`Session::next_action`, `wasm32` `exert_call`). | Durable multi-day workflow storage, crash recovery, retry/backoff loops, cross-agent semaphores, git worktree leases, optimistic run-revision locks (`expected_rev`). |
| **Verdicts & Hints** | Exclusive `{ "data": ... }` XOR `{ "errors": [...] }` envelope, compact single `content[0].text` MCP replies, deterministic `ExertError.hint`, safe disabled staging (`stage_disabled_row`). | Orchestrator verdict classes (`ALLOW`/`SOFT_DENY`/`HARD_HALT`/`PAUSE`), LLM prompt loops, token/cost accounting, cross-agent learned preference broadcasting. |
| **Transport, Auth & Telemetry** | Loopback-only `/mcp` (`--stdio` / `--http`), fail-closed `--env-file` Argon2id/Bearer/HMAC auth, `/admin` workbench (`admin.min.html <= 262,144 B`), `otel-core` `OtelRing`, OTLP/HTTP JSON export, W3C `traceparent` propagation. | TLS termination, multi-tenant public SaaS routing, external IdPs/approval UIs, subprocess stdout secret scrubbing or custom log parsers. |

---

## 3. Single-Crate Feature Map (`adr_001` / `adr_002`)

`exert` ships as **one Rust crate** with `#![no_std]` Sans-I/O purity enforced in `src/{model,bitset,canon,dag,fsa,rbac,query,otel/ring}.rs` (`x02_sans_io_purity`):

* **`otel-core` (`0` deps, `#![no_std]` + `alloc`):** Bounded `OtelRing` and OTLP/HTTP JSON encoders.
* **`lite` (`2` deps: `serde`, `serde_json`, `#![no_std]` + `alloc`):** Canon parser, `NodeFlags(u8)`, `SmallBitSet` tags, Kahn DAG planner, and pausable two-phase FSA `Session`.
* **`rbac` / `query` (`#![no_std]`, implies `lite`):** Precompiled O(1) bitset ACL index and 1-hop graph query engine.
* **`conv` (`lite`, `roxmltree`):** Static workflow transducers (BPMN, DMN, CMMN, ASL, GitHub Actions).
* **`ffi` (`std`):** Quarantined C ABI & `wasm32` `exert_call` coroutine exports (`src/unsafe_ffi.rs`).
* **`cmd` / `cli` (`std`):** Parallel local subprocess runner (`src/runner.rs`) and air-gapped CLI binary (`src/main.rs`).
* **`mcp` (`std`, `cmd`, `rbac`, `query`, `otel`, `argon2`, `hmac`, `sha2`):** Loopback HTTP/stdio MCP 2025-11-25 gateway, auth/ACL enforcement, and `/admin` routes (`src/serve/`). Not supported on `wasm32-unknown-unknown` (use `--no-default-features --features ffi`).

---

## 4. `v0.8.0` Final Surgical Scope (Then Freeze)

`v0.7.0` already fulfills the core Law Engine contract. `v0.8.0` closes only three bounded items, after which `exert` enters maintenance freeze:

1. **Cross-kind override guard (`E_OVERLAY_KIND`):** Reject `"override": true` in `src/canon.rs` when the new record's `kind` differs from the existing record's `kind` for the same `id`, preventing split-brain IDs across maps.
2. **W3C `traceparent` propagation:** Parse inbound W3C `traceparent` (`POST /mcp` HTTP header and `--stdio` `params._meta.traceparent`), attach `trace_id` / `parent_span_id` to `OtelHub` child spans, and pass `TRACEPARENT` into `exert_check` subprocesses (`src/runner.rs`).
3. **Air-gapped static `linux-musl` CI artifact:** Package `exert-x86_64-unknown-linux-musl` (`--no-default-features --features cli`) alongside existing release targets.
