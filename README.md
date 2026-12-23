# <img src="./assets/exert.svg" alt="exert" width="28" height="28" align="absmiddle" /> exert `v0.7.0`

<!-- doc-badges.md -->
[![CI](https://github.com/gunawanwijaya/exert/actions/workflows/ci.yml/badge.svg)](https://github.com/gunawanwijaya/exert/actions/workflows/ci.yml)
[![Release](https://img.shields.io/badge/release-v0.7.0-orange)](https://github.com/gunawanwijaya/exert/releases)
[![Coverage](https://img.shields.io/badge/exert%20cov-88.12%25-brightgreen)](./QUALITY.md)
[![no_std](https://img.shields.io/badge/lite%20%2B%20otel--core-no__std%20%2B%20wasm32-blue)](./docs/exert.md)
[![Unsafe](https://img.shields.io/badge/unsafe-quarantined-success)](./.exert.jsonl)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](./LICENSE)
<!-- /doc-badges.md -->

Deterministic DAG rule engine, two-phase FSA orchestrator, zero-dependency OTLP telemetry tee, and bounded MCP 2025-11-25 gateway in a single `#![no_std]`-capable Rust crate.

This root README is the **at-a-glance checkpoint for `v0.7.0`**. Philosophy, sharp quirks, hard limitations, and full operational contracts live in [`docs/exert.md`](./docs/exert.md), [`docs/web-admin.md`](./docs/web-admin.md), and [`QUALITY.md`](./QUALITY.md).

---

## Manuals & Contracts

| Document | Scope | Key Guardrails |
| :--- | :--- | :--- |
| **[`docs/exert.md`](./docs/exert.md)** | Crate topology, `.exert.jsonl` v0.7 semantics, philosophy, quirks & non-goals | `no_std` feature DAG, whole-token bindings, `jobs <= 32`, `tag_limits` |
| **[`docs/web-admin.md`](./docs/web-admin.md)** | Single-file `lmnop@0.6.1` Admin Workbench (`admin.min.html`) | Loopback-only, CSRF + CAS `409`, `event: run` SSE, `<= 262,144 B` |
| **[`docs/law-engine.md`](./docs/law-engine.md)** | Law vs. Runtime boundary, KISS contract, Inside/Outside bounds & `v0.8.0` freeze | Delegation-only, `data` XOR `errors`, `E_DUP_ID`/`E_OVERLAY_KIND`, `traceparent` |
| **[`docs/releases.md`](./docs/releases.md)** | Single-crate feature profiles, hard budgets & draft-release checklist | `cli <= 2 MB`, `wasm <= 450 KB`, `admin <= 256 KiB`, `musl` CI profile |
| **[`QUALITY.md`](./QUALITY.md)** | Auto-synced coverage, artifact budgets, benchmarks & test matrix | 8 `X01`–`X08` gates, `>= 85%` cov, `0` browser errors in CDP |
| **[`schemas/openapi.admin.json`](./schemas/openapi.admin.json)** | Single-truth OpenAPI 3.1.0 contract for `/admin/*` | Strict `deny_unknown_fields`, `ExertError.hint` |

---

## Philosophy & Architecture

Exert separates **policy, ordering, and audit** from **side effects**:

- **No embedded DSLs or shell magic:** `exert` does not ship regex scanners, expression interpreters, or shell string interpolation. Every `gate` or `tool` delegates to a `cmd` subprocess or host `op` returning `{ "data": ... }` XOR `{ "errors": [...] }`.
- **Closed VM flags, open taxonomy:** `NodeFlags(u8)` keeps execution branches closed-world (`enabled`, `on_disabled`, `override`); lowercase row `tags` (`mutex` scalar or `set` array) and RBAC rules compile to `SmallBitSet` bitmasks.
- **Continuous DAG dispatch over wave barriers:** Ready nodes start as soon as prerequisites finish inside a work-conserving `thread::scope` pool (`-j`, `meta.tag_limits` / `--limit`, `--progress`), reporting cumulative `stage_total_ms` alongside host wall-clock `elapsed_ms`.

```text
  CLI / MCP (--stdio, --http) / Admin Workbench (lmnop@0.6.1)
         |                    |                   |
         v                    v                   v
  runner.rs (cmd/obs)   serve/* (auth/ACL/SSE)  openapi.admin.json
         +--------------------+-------------------+
                              |
                              v
                  fsa::Session + dag + canon
                  (lite, rbac, query, conv — #![no_std])
                              |
                              v
                  otel-core (0 deps, OTelRing + OTLP JSON)
```

---

## Use Cases & Best-Fit Surfaces

| Use Case | Best Surface & Features | Why It Fits | Weakest Fit / Caveat |
| :--- | :--- | :--- | :--- |
| Repo gates, local CI & git hooks | Native CLI (`cli`, `cmd`) | Continuous `-j`, `--limit` tag pools, `--progress`, deterministic JSON | Subprocess spawn overhead on hundreds of tiny micro-checks |
| In-process policy & FSA transitions | Embedded Rust (`lite`, `rbac`) | Zero subprocess cost, ~36k steps/s, `fault_to` compensation | No built-in multi-day durable timer/saga store across restarts |
| Browser, edge workers & polyglot hosts | `exert.wasm` (`ffi`) | Linear-memory coroutine (`OP_LOAD`/`OP_STEP`/`OP_RESUME`), no Rust host | High-frequency hot loops where JSON marshaling dominates |
| AI agent gateway & human approvals | `exert serve` (`mcp` + `admin.min.html`) | RBAC bitsets, Argon2id/bearer auth, staged disabled rows, `event: run` | Intentionally loopback-only; not a multi-tenant public SaaS |
| Embedded / edge OTLP telemetry | `otel-core` (`#![no_std]`, 0 deps) | Bounded `OtelRing` + OTLP/HTTP JSON on `thumbv6m` / `wasm32` | Not a full OTel SDK with gRPC/protobuf transport |
| Legacy workflow inspection | `exert conv` (`conv`) | Static round-trip across BPMN, DMN, CMMN, ASL, GitHub Actions | Structural IR, not drop-in vendor runtime parity |

### Trade-Offs, Quirks & When Not to Use Exert

- **Pros:** Tiny `no_std` core, fail-closed validation (`E_DUP_ID`, `E_FACT_MISSING`, `E_UNKNOWN_FIELD` + `hint`), real OTel interval overlap, self-contained `245 KB` workbench.
- **Cons / Quirks:** Strict `.jsonl` formatting (no internal blank lines; global scalar-vs-array tag axis lock), `DisabledPass` waives execution without fabricating `$id` payloads, `jobs` caps at `32`, and `src/serve/` is single-operator loopback rather than distributed orchestration.
- **Skip Exert if:** You need distributed durable workflows with automatic retries across node failures (use Temporal/Restate) or full general-purpose scripting inside rules (use OPA/Rego or code).

## CLI Usage

```sh
exert                                         # Run all active gates in ./.exert.jsonl -> JSON
exert -n                                      # Static schema, tag, ACL, DAG cycle & FSA validation
exert -F speed=fast -F stack=rust -j 4        # Filter gates by tag bitset & run continuous dispatch
exert -j 0 --limit speed=slow:1 --progress    # Auto-size workers (<=32), cap tag pools & stream progress
exert -f rules/ -d batch.jsonl                # Run folder of *.jsonl across NDJSON fact rows
exert -f loan.jsonl -s review                 # Probe passable FSA transitions from state 'review'
exert -f loan.jsonl -s review -e submit -d loan.json --dry-run
exert -f loan.jsonl -s review -e submit -d loan.json
exert conv -f workflow.bpmn.xml --to exert --sort -o workflow.jsonl
exert auth session --env EXERT_SESS && exert auth token bot --env EXERT_BOT_SHA
exert serve --http -p 7437                    # Bounded loopback /mcp + /admin workbench (default 7437)
exert serve --stdio                           # Strict JSON-RPC 2.0 stdio MCP server
```

- **Admin Workbench (`lmnop@0.6.1`):** Build `target/.cache/exert/bundle/admin.min.html` via `make ui` (or download from GitHub Releases) or override with `EXERT_UI_FILE=/path/to/admin.min.html`.
- **OpenTelemetry (`exert::otel`):** Set `OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318` (plus optional `OTEL_EXPORTER_OTLP_HEADERS` and `EXERT_OTEL_FILE`) to export OTLP/HTTP JSON traces, logs, and metrics alongside `/admin/otel/buffer` and `/admin/sse`.

## Cargo Features

<!-- doc-features.md -->
| Feature | Implies | Description |
| :--- | :--- | :--- |
| `default` | `["std", "cmd", "cli", "mcp", "conv", "otel"]` | Full native CLI, MCP gateway, OTel tee, and workflow transducers |
| `otel-core` | `[]` | Zero-dependency `#![no_std]` + `alloc` OTel ring & OTLP/HTTP JSON encoders |
| `lite` | `["dep:serde", "dep:serde_json"]` | `#![no_std]` + `alloc` Sans-I/O DAG/FSA engine (`serde` + `serde_json` only) |
| `rbac` | `["lite"]` | `#![no_std]` compiled `SmallBitSet` ACL evaluator (`src/rbac.rs`) |
| `query` | `["lite"]` | `#![no_std]` tag/kind/1-hop DAG & FSA graph query engine (`src/query.rs`) |
| `std` | `["lite", "serde/std", "serde_json/std"]` | Standard library support |
| `otel` | `["std", "otel-core"]` | Thread-safe `OtelHub` tee, bounded local NDJSON persistence & OTLP/HTTP exporter |
| `ffi` | `["std"]` | Quarantined C ABI & `wasm32` `exert_call` coroutine exports (`src/unsafe_ffi.rs`) |
| `cmd` | `["std"]` | Continuous work-conserving subprocess runner with `-j`, `--limit` & live observer (`src/runner.rs`) |
| `cli` | `["std", "cmd"]` | `exert` CLI binary (`src/main.rs`) |
| `mcp` | `["std", "cmd", "rbac", "query", "otel", "dep:argon2", "dep:hmac", "dep:sha2"]` | Bounded MCP 2025-11-25 server (`--stdio`/`--http`), auth/ACL & Admin Workbench (`src/serve/`) |
| `conv` | `["lite", "dep:roxmltree"]` | Workflow transducers for BPMN, DMN, CMMN, ASL, and GitHub Actions (`src/conv/`) |
<!-- /doc-features.md -->

## Documentation & Contracts

- **Architecture & Operations Manual:** [`docs/exert.md`](./docs/exert.md)
- **Admin Workbench Manual:** [`docs/web-admin.md`](./docs/web-admin.md)
- **Law Engine & `v0.8.0` Contract:** [`docs/law-engine.md`](./docs/law-engine.md)
- **Release Profiles & Checklist:** [`docs/releases.md`](./docs/releases.md)
- **OpenAPI 3.1.0 Admin Contract:** [`schemas/openapi.admin.json`](./schemas/openapi.admin.json)
- **JSONL Schema (Draft 2020-12):** [`schemas/exert.v1.json`](./schemas/exert.v1.json)
- **Runnable Examples:** [`examples/`](./examples/README.md) (`cli-fsa`, `rust-lib`, `wasm-node`, `mcp-serve`)
- **OTLP Wire-Parity Harness:** [`tests/otel-parity/`](./tests/otel-parity/src/lib.rs)
- **Audit, Coverage & Symbol Contract:** [`QUALITY.md`](./QUALITY.md)

## Release Checkpoint & Artifacts

Prebuilt binaries and bundles are staged as draft GitHub Releases (`*-*` pre-releases are flagged `--prerelease` and skipped for `crates.io` publish):

| Asset | Target / Origin | Notes |
| :--- | :--- | :--- |
| `exert-x86_64-unknown-linux-gnu` | `ubuntu-latest` | Release CLI binary |
| `exert-aarch64-apple-darwin` | `macos-latest` | Release CLI binary (Apple Silicon) |
| `exert-x86_64-pc-windows-msvc.exe` | `windows-latest` | Release CLI binary |
| `exert.wasm` | `wasm32-unknown-unknown` (`ffi`) | Detached `#![no_std]`-core coroutine |
| `admin.min.html` | `web/admin/` + `lmnop@0.6.1` | Self-contained Admin Workbench |
| `SHA256SUMS` | All staged release assets | SHA-256 checksum manifest |

## Artifact Size & Quality Budgets

Hard ceilings enforced by `X01`–`X08`: `cli <= 2,000,000 B`, `exert.wasm <= 450,000 B`, `admin.min.html <= 262,144 B`, `lite <= 2` deps, `otel-core = 0` deps, and `>= 90%` core / `>= 85%` total line & function coverage. Live measured sizes, coverage tables, and core benchmarks are synced exclusively in [`QUALITY.md`](./QUALITY.md) to keep this checkpoint diff-quiet.

Enforced gates: **`X01`** deps/unsafe quarantine, **`X02`** sans-I/O purity, **`X03`** artifact budgets, **`X04`** unit/fuzz/CDP/coverage, **`X05`** fmt/clippy/lint/tsc, **`X06`** SHA-pinned Actions, **`X07`** clean root, **`X08`** living-doc parity. Full ledger in [`QUALITY.md`](./QUALITY.md).

## License

MIT
