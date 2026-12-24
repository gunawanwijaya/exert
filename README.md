# <img src="./assets/exert.svg" alt="exert" width="28" height="28" align="absmiddle" /> exert `v0.8.0`

<!-- doc-badges.md -->
[![CI](https://github.com/gunawanwijaya/exert/actions/workflows/ci.yml/badge.svg)](https://github.com/gunawanwijaya/exert/actions/workflows/ci.yml)
[![Release](https://img.shields.io/badge/release-v0.8.0-orange)](https://github.com/gunawanwijaya/exert/releases)
[![Coverage](https://img.shields.io/badge/exert%20cov-88.22%25-brightgreen)](./QUALITY.md)
[![no_std](https://img.shields.io/badge/lite%20%2B%20otel--core-no__std%20%2B%20wasm32-blue)](./docs/exert.md)
[![Unsafe](https://img.shields.io/badge/unsafe-quarantined-success)](./.exert.jsonl)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](./LICENSE)
<!-- /doc-badges.md -->

**`exert`** is a deterministic rule-graph (DAG) and two-phase state-machine (FSA) engine configured in plain JSONL (`.exert.jsonl`). It evaluates gates before running side effects, returns structured JSON envelopes, and runs identically as a CLI, an embedded `#![no_std]` Rust library, a zero-import WebAssembly module, or a local MCP server with OpenTelemetry tracing.

---

## 60-Second Quickstart

Create a rule file (`release.jsonl`) with one fact, one Phase-1 gate, one Phase-2 effect, and one state transition:

```json
{"$schema":"./schemas/exert.v1.json","kind":"meta","root":"."}
{"kind":"fact","id":"version","default":"1.0.0"}
{"kind":"gate","id":"check_tests","cmd":["sh","-c","printf '{\"data\":{\"ok\":true}}\n'"]}
{"kind":"tool","id":"notify_release","cmd":["sh","-c","printf '{\"data\":{\"notified\":\"%s\"}}\n' \"$1\"","_","$version"]}
{"kind":"edge","id":"edge_submit","from":"draft","on":"submit","to":"review","gates":["check_tests"],"effects":["notify_release"]}
```

Validate statically (zero execution), probe available transitions from `draft`, preview with `--dry-run`, then execute:

```sh
# 1. Static schema, DAG, and FSA validation (0 subprocesses spawned)
exert -f release.jsonl -n

# 2. Probe outgoing transitions from state "draft"
exert -f release.jsonl -s draft

# 3. Preview Phase-1 gates without running Phase-2 side effects
exert -f release.jsonl -s draft -e submit --dry-run

# 4. Run Phase-1 gates -> Phase-2 effects -> transition to "review"
exert -f release.jsonl -s draft -e submit -d '{"version":"1.2.0"}'
```

Successful execution emits one deterministic JSON envelope on `stdout`:

```json
{"data":{"dry_run":false,"edge":"edge_submit","effects":{"notify_release":{"notified":"1.2.0"}},"from":"draft","on":"submit","to":"review","waived":[]}}
```

---

## Choose Your Integration Surface

| Surface | Best For | Artifact / Dependency | Start Here |
| :--- | :--- | :--- | :--- |
| **CLI (`exert`)** | CI pipelines, Git hooks, release gates, air-gapped containers | Single binary (`~1.4 MB` default, `~953 KB` static `musl`) | [`examples/cli-fsa`](./examples/cli-fsa/README.md) · [`docs/integration.md`](./docs/integration.md) |
| **Embedded Rust (`lite`)** | In-process policy evaluation, `#![no_std]`, custom host ops | `exert` crate (`serde` + `serde_json` only) | [`examples/rust-lib`](./examples/rust-lib/README.md) · [`docs/integration.md`](./docs/integration.md) |
| **WebAssembly (`exert.wasm`)** | Cloudflare Workers, browser Workers, Node/Go/TS hosts | Standalone `exert.wasm` (`< 450 KB`, zero host imports) | [`examples/wasm-node`](./examples/wasm-node/README.md) · [`docs/integration.md`](./docs/integration.md) |
| **MCP Gateway & Workbench** | AI coding agents (Claude, Cursor, Codex), local visual ops | `exert serve --stdio` / `--http` + sibling `admin.min.html` | [`examples/mcp-serve`](./examples/mcp-serve/README.md) · [`docs/provisioning.md`](./docs/provisioning.md) |

---

## When to Use `exert` — and When to Skip It

- **Use `exert`** when you need strict gate-before-effect execution, explicit multi-file config overlays (`override: true`), deterministic machine-readable errors, identical semantics across Rust/WASM/CLI/MCP, or a bounded local MCP gateway with RBAC and OpenTelemetry tracing.
- **Skip `exert`** when you need a durable distributed workflow engine (retries, cron, long-running multi-day sagas — use Temporal/Restate), a general-purpose scripting language, or a public internet-facing HTTP server (run `exert serve` behind an authenticated reverse proxy).

---

## Crate Feature Profiles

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

---

## Documentation Map

| Guide | Audience | What It Covers |
| :--- | :--- | :--- |
| **[`docs/integration.md`](./docs/integration.md)** | Integrators | Copy-paste recipes for CLI, overlays, Rust `lite`, `exert.wasm`, MCP clients, and W3C `traceparent` / OTLP wiring |
| **[`docs/provisioning.md`](./docs/provisioning.md)** | Operators & DevOps | Release profiles, hard limits, `exert auth` (`0600` `.exert.env`), RBAC policies, loopback security, air-gapped `musl`, troubleshooting |
| **[`docs/development.md`](./docs/development.md)** | Contributors | Repo layout, local prerequisites, verification targets, architecture guardrails, and the release checklist |
| **[`docs/exert.md`](./docs/exert.md)** · **[`docs/web-admin.md`](./docs/web-admin.md)** · **[`docs/law-engine.md`](./docs/law-engine.md)** | Spec Readers | Normative `.exert.jsonl` schema, Admin Workbench UI spec, and engine scope boundaries |
| **[`QUALITY.md`](./QUALITY.md)** | Auditors | Auto-synced machine proof ledger (coverage, artifact byte budgets, benchmarks, test matrix, public API index) |

---

## License

Dual-licensed under [MIT](./LICENSE-MIT) or [Apache-2.0](./LICENSE-APACHE).
