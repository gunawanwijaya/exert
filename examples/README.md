# exert v0.8.0 Examples

Runnable examples covering the four user-facing runtime surfaces of `exert v0.8.0`. Each directory is self-contained with its own guide, commands, tradeoffs, and limitations.

## Choosing a Runtime Surface

| Example | Surface | Requirements | Footprint | Best For | Key Limitations |
| :--- | :--- | :--- | :--- | :--- | :--- |
| [`cli-fsa/`](./cli-fsa/README.md) | Native CLI (`exert`) | `exert` binary, POSIX shell | ~1.4 MB binary | CI gate pipelines, git hooks, release-state transitions, workflow conversion (`conv`) | Subprocess spawn overhead per `cmd` node; requires local OS binaries |
| [`rust-lib/`](./rust-lib/README.md) | Embedded Rust (`lite` feature) | Rust 2024 toolchain | `serde` + `serde_json` (`#![no_std]` + `alloc`) | In-process policy engines, custom host `op` handlers, zero-subprocess latency (~161k steps/s) | Host must drive the `Session` coroutine loop and implement every `op` handler |
| [`wasm-node/`](./wasm-node/README.md) | WebAssembly (`ffi` feature) | Node.js >= 20, `exert.wasm` | ~398 KB raw (~132 KB gz) | Sandboxed JS/TS backends, edge workers, polyglot hosts without native Rust FFI | JSON serialization across linear memory; single realm per WASM instance |
| [`crm/`](./crm/README.md) | Static Web + `exert.wasm` (`lmnop@0.6.1`) | Modern browser + shared `exert.wasm` | Pure `exert.wasm` + single-file HTML | Interactive Quote-to-Cash Deal-Desk, policy overlays (`E_OVERLAY_KIND`), `fault_to` rollback, AI SDR guardrail | Client-side host `op` callbacks; static hosting mirrors `target/.cache/exert/bundle/examples/crm/` |
| [`std52/blackjack/`](./std52/blackjack/README.md) | Static Web + Web Worker `exert.wasm` (`lmnop@0.6.1`) | Modern browser + shared `exert.wasm` | Pure `exert.wasm` + `dealer.worker.js` + single-file HTML | Provably-fair SHA-256 commit-reveal, Information-Set FoW, integer-cent accounting, 5 casino rule overlays | Hole card & deck isolated inside Web Worker; static hosting mirrors `target/.cache/exert/bundle/examples/std52/blackjack/` |
| [`std52/rummy/`](./std52/rummy/README.md) | Static Web + Web Worker `exert.wasm` (`lmnop@0.6.1`) | Modern browser + shared `exert.wasm` | Pure `exert.wasm` + `dealer.worker.js` + single-file HTML | Classic Rummy & Remi Indonesia, 3-way FoW, Stack Dig, SHA-256 proof, Race to 500, shared `std52/kit/` | Stock, AI hands & buried discards isolated inside Web Worker; static hosting mirrors `target/.cache/exert/bundle/examples/std52/rummy/` |
| [`mcp-serve/`](./mcp-serve/README.md) | MCP 2025-11-25 + Admin HTTP/SSE | `exert` binary (`mcp`), optional `admin.min.html` | ~1.4 MB + ~245 KB UI | AI agent tool/resource gateways, RBAC-gated operations, live browser workbench & OTel tee | Loopback-only HTTP (`127.0.0.1`); not a multi-tenant public internet server |

*(Looking for the isolated 1:1 `opentelemetry-proto v0.31` wire-parity test? It lives in [`tests/otel-parity/`](../tests/otel-parity/src/lib.rs) so `opentelemetry-proto` stays out of root `Cargo.lock`.)*
