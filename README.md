# <img src="./assets/exert.svg" alt="exert" width="28" height="28" align="absmiddle" /> exert

<!-- doc-badges.md -->
[![CI](https://github.com/gunawanwijaya/exert/actions/workflows/ci.yml/badge.svg)](https://github.com/gunawanwijaya/exert/actions/workflows/ci.yml)
[![Release](https://img.shields.io/badge/release-v0.7.0--rc.1-orange)](https://github.com/gunawanwijaya/exert/releases)
[![Coverage](https://img.shields.io/badge/exert%20cov-87.38%25-brightgreen)](./QUALITY.md)
[![no_std](https://img.shields.io/badge/lite%20%2B%20otel--core-no__std%20%2B%20wasm32-blue)](./docs/exert.md)
[![Unsafe](https://img.shields.io/badge/unsafe-quarantined-success)](./.exert.jsonl)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](./LICENSE)
<!-- /doc-badges.md -->

Deterministic DAG rule engine, two-phase FSA orchestrator, zero-dependency OTLP telemetry tee, and MCP 2025-11-25 gateway in a single `#![no_std]`-capable Rust crate.

- **Zero built-in regex or file-scanner DSL:** Every `tool` and `gate` delegates to an external `cmd` subprocess or host `op` returning `{ "data": ... }` XOR `{ "errors": [...] }`.
- **Closed VM Flags + Open `SmallBitSet` Tags:** Explicit `enabled`, `on_disabled` (`"reject" | "pass"`), and `state` circuit-breakers stay closed-world in `NodeFlags(u8)`, while lowercase row `tags` (`mutex` scalar or `set` array) and RBAC permissions compile to inline `SmallBitSet` bitmasks for O(1) filtering (`-F`).
- **Work-Conserving Parallel Waves & Tag Limits:** Pass `-f rules/` to load multiple `.jsonl` files (each running in its own `meta.root`) with hard `file:line` `E_DUP_ID` guards, explicit `needs` ordering, unified `-j <N>` (`0` = CPU cores, `1..=32`), and `meta.tag_limits` / `--limit <k=v:N>` concurrency caps.
- **Portable `#![no_std]` Features:** `otel-core` compiles with **0 dependencies** on `thumbv6m-none-eabi` and `wasm32-unknown-unknown`; `lite` (`serde` + `serde_json`), `rbac`, `query`, and `conv` run cleanly in browsers and Cloudflare Workers.

## CLI Usage

```sh
exert                                   # Run all active gates in ./.exert.jsonl -> JSON
exert -n                                # Static schema, tag, ACL, DAG cycle & FSA validation
exert -F speed=fast -F stack=rust -j 4  # Filter gates by tag bitset & run parallel Kahn waves
exert -j 0 --limit speed=slow:1         # Auto-size workers (<=32) while capping heavy tag concurrency
exert -f rules/ -d batch.jsonl          # Run folder of *.jsonl across NDJSON fact rows
exert -f loan.jsonl -s review           # Probe passable FSA transitions from state 'review'
exert -f loan.jsonl -s review -e submit -d loan.json --dry-run
exert -f loan.jsonl -s review -e submit -d loan.json
exert conv -f workflow.bpmn.xml --to exert --sort -o workflow.jsonl
exert auth session --env EXERT_SESS && exert auth token bot --env EXERT_BOT_SHA
exert serve --http -p 7437              # Bounded loopback /mcp + /admin workbench (default 7437)
exert serve --stdio                     # Strict JSON-RPC 2.0 stdio MCP server
```

- **Admin Workbench (`lmnop@0.6.0`):** Build `target/.cache/exert/bundle/admin.min.html` via `make ui` (or download from GitHub Releases) or override with `EXERT_UI_FILE=/path/to/admin.min.html`.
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
| `cmd` | `["std"]` | Native subprocess runner with `-j` parallel Kahn wave execution (`src/runner.rs`) |
| `cli` | `["std", "cmd"]` | `exert` CLI binary (`src/main.rs`) |
| `mcp` | `["std", "cmd", "rbac", "query", "otel", "dep:argon2", "dep:hmac", "dep:sha2"]` | Bounded MCP 2025-11-25 server (`--stdio`/`--http`), auth/ACL & Admin Workbench (`src/serve/`) |
| `conv` | `["lite", "dep:roxmltree"]` | Workflow transducers for BPMN, DMN, CMMN, ASL, and GitHub Actions (`src/conv/`) |
<!-- /doc-features.md -->

## Documentation & Contracts

- **Architecture & Operations Manual:** [`docs/exert.md`](./docs/exert.md)
- **Admin Workbench Manual:** [`docs/web-admin.md`](./docs/web-admin.md)
- **OpenAPI 3.1.0 Admin Contract:** [`schemas/openapi.admin.json`](./schemas/openapi.admin.json)
- **JSONL Schema (Draft 2020-12):** [`schemas/exert.v1.json`](./schemas/exert.v1.json)
- **Runnable Examples:** [`examples/`](./examples/README.md) (`cli-fsa`, `rust-lib`, `wasm-node`, `mcp-serve`)
- **OTLP Wire-Parity Harness:** [`tests/otel-parity/`](./tests/otel-parity/src/lib.rs)
- **Audit, Coverage & Symbol Contract:** [`QUALITY.md`](./QUALITY.md)

## Release Artifacts

Prebuilt binaries and bundles are staged as draft GitHub Releases (`*-*` pre-releases are flagged `--prerelease` and skipped for `crates.io` publish):

| Asset | Target / Origin | Notes |
| :--- | :--- | :--- |
| `exert-x86_64-unknown-linux-gnu` | `ubuntu-latest` | Release CLI binary |
| `exert-aarch64-apple-darwin` | `macos-latest` | Release CLI binary (Apple Silicon) |
| `exert-x86_64-pc-windows-msvc.exe` | `windows-latest` | Release CLI binary |
| `exert.wasm` | `wasm32-unknown-unknown` (`ffi`) | Detached `#![no_std]`-core coroutine |
| `admin.min.html` | `web/admin/` + `lmnop@0.6.0` | Self-contained Admin Workbench |
| `SHA256SUMS` | All staged release assets | SHA-256 checksum manifest |

## Artifact Size Budgets

<!-- bench-size.md -->
| Artifact | Raw Size | Gzip (L9) | Budget |
| :--- | ---: | ---: | ---: |
| `exert` (release CLI) | **`1,359,840 B`** | `639,144 B` | `<= 2,000,000 B` |
| `exert.wasm` (`wasm32` `ffi`) | **`392,219 B`** | `129,800 B` | `<= 450,000 B` |
| `admin.min.html` (`web/admin/` + `lmnop@0.6.0`) | **`260,295 B`** | `87,430 B` | `<= 262,144 B` |
<!-- /bench-size.md -->

## Core Benchmarks

<!-- bench-exert-core.md -->
| Workload | Throughput | Elapsed | Detail |
| :--- | ---: | ---: | :--- |
| 1. Parse + tag-bitset + Kahn validate (401 nodes x 50) | `144 runs/s` | `346.83 ms` | `fp=5bcdb061` |
| 2. Two-phase FSA step (2000 transitions) | `45,406 steps/s` | `44.05 ms` | `gates+effects=2` |
| 3. Tag-bitset + 1-hop query (200 queries / 401 nodes) | `61 queries/s` | `3299.16 ms` | `SmallBitSet` |
<!-- /bench-exert-core.md -->

Full quality gates, coverage table, and test audit matrix live in [`QUALITY.md`](./QUALITY.md).

## License

MIT
