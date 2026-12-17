# exert

<!-- doc-badges.md -->
[![CI](https://github.com/gunawanwijaya/exert/actions/workflows/ci.yml/badge.svg)](https://github.com/gunawanwijaya/exert/actions/workflows/ci.yml)
[![Release](https://img.shields.io/badge/release-v0.5.2-orange)](https://github.com/gunawanwijaya/exert/releases)
[![Coverage](https://img.shields.io/badge/exert%20cov-86.60%25-brightgreen)](./QUALITY.md#15-rust-coverage-unit-cover-rustmd)
[![no_std](https://img.shields.io/badge/lite-no__std%20%2B%20wasm32-blue)](#cargo-features)
[![Unsafe](https://img.shields.io/badge/unsafe-quarantined-success)](./.exert.jsonl)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](./LICENSE)
<!-- /doc-badges.md -->

Deterministic DAG rule engine, two-phase FSA orchestrator, and MCP gateway in a single `#![no_std]`-capable Rust crate.

- **Zero built-in regex or file-scanner DSL:** Every `tool` and `gate` delegates to an external `cmd` subprocess or host `op` returning `{ "data": ... }` XOR `{ "errors": [...] }`.
- **Folder & Monorepo Native:** Pass `-f rules/` to load multiple `.jsonl` files (each running in its own `meta.root`), with hard `file:line` ID-collision errors unless `"override": true` is explicit.
- **Portable Core (`lite`):** Compiles cleanly on native Rust, `#![no_std]` + `alloc`, C ABI (`cdylib`), and `wasm32-unknown-unknown` via a pausable Sans-I/O coroutine.

## CLI Usage

```sh
exert                                   # Run all active gates in ./.exert.jsonl -> JSON
exert -n                                # Static schema, ID collision, DAG cycle & FSA validation
exert lint filesize                     # Run specific gate IDs (plus their $id DAG deps)
exert -f rules/ -d batch.jsonl          # Run folder of *.jsonl across NDJSON fact rows
exert -f loan.jsonl -s review           # Probe passable FSA transitions from state 'review'
exert -f loan.jsonl -s review -e submit -d loan.json --dry-run
exert -f loan.jsonl -s review -e submit -d loan.json
exert conv -i workflow.bpmn.xml -o workflow.jsonl   # Transduce BPMN/DMN/CMMN/ASL/GHA
exert serve --http                                  # Streamable HTTP MCP + /admin API (4200..=4299)
exert serve --stdio                                 # Strict JSON-RPC 2.0 stdio MCP server
```

- **Optional Admin UI Addon:** Build `admin.min.html` via `make size` (or download from GitHub Releases) and place it next to the binary or pass `EXERT_UI_FILE=/path/to/admin.min.html`.
- **Zero-Dep OTLP Telemetry:** Set `OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318` to stream traces, logs, and metrics alongside the built-in `/admin/sse` ring buffer.

## Cargo Features

<!-- doc-features.md -->
| Feature | Implies | Description |
| :--- | :--- | :--- |
| `default` | `["std", "cmd", "cli", "mcp", "conv"]` | Full native CLI, MCP gateway, and workflow transducers (`std` + `cmd` + `cli` + `mcp` + `conv`) |
| `lite` | `[]` | `#![no_std]` + `alloc` Sans-I/O DAG/FSA engine (`serde` + `serde_json` only) |
| `std` | `["lite", "serde/std", "serde_json/std"]` | Standard library support |
| `ffi` | `["std"]` | Quarantined C ABI & `wasm32` `exert_call` coroutine exports |
| `cmd` | `["std"]` | Native subprocess `cmd` executor (`src/runner.rs`) |
| `cli` | `["std", "cmd"]` | `exert` CLI binary (`src/main.rs`) |
| `mcp` | `["std", "cmd", "dep:argon2", "dep:hmac", "dep:sha2"]` | MCP server (--stdio / --http), auth/ACL, & workbench API (src/serve/) |
| `conv` | `["lite", "dep:roxmltree"]` | Zero-dep workflow transducers for BPMN, DMN, CMMN, ASL, and GHA (src/conv/) |
<!-- /doc-features.md -->

## Documentation & Examples

- **API Reference:** [docs.rs/exert](https://docs.rs/exert)
- **Runnable Examples:** [`examples/`](./examples/README.md) (`cli-fsa`, `rust-lib`, `wasm-node`, `mcp-serve`)
- **Audit & Symbol Contract:** [`QUALITY.md`](./QUALITY.md)

## Artifact Size Budgets

<!-- bench-size.md -->
| Artifact | Raw Size | Gzip (L9) | Budget |
| :--- | ---: | ---: | ---: |
| `exert` (release CLI) | **`1,182,872 B`** | `564,013 B` | `<= 2,000,000 B` |
| `exert.wasm` (`wasm32` `ffi`) | **`268,528 B`** | `92,394 B` | `<= 350,000 B` |
| `admin.min.html` (`web/` + `lmnop`) | **`247,305 B`** | `81,541 B` | `<= 524,288 B` |
<!-- /bench-size.md -->

## Core Benchmarks

<!-- bench-exert-core.md -->
| Workload | Throughput | Elapsed | Detail |
| :--- | ---: | ---: | :--- |
| 1. Parse + Kahn validate (401 nodes x 50) | `24 runs/s` | `2046.58 ms` | `fp=e8167369` |
| 2. Two-phase FSA step (2000 transitions) | `57,065 steps/s` | `35.05 ms` | `gates+effects=2` |
<!-- /bench-exert-core.md -->

Full quality gates and test audit matrix live in [`QUALITY.md`](./QUALITY.md).

## License

MIT
