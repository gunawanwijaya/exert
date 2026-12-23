# `rust-lib` — In-Process `#![no_std]` Sans-I/O Embedding (`lite`)

Demonstrates embedding `exert` as a pure Rust library (`default-features = false, features = ["lite"]`) to drive a two-phase payment transition (`pending` -> `paid`) via custom in-process `op` handlers with zero subprocesses or filesystem I/O.

## Requirements

* Rust toolchain (Edition 2024).
* No external runtime binaries or network access needed.

## How to Run

```sh
# From repo root:
cargo run --quiet --manifest-path examples/rust-lib/Cargo.toml
```

Expected output:

```json
{
  "data": {
    "dry_run": false,
    "edge": "edge_pay",
    "effects": {
      "tool_receipt": {
        "order": { "amount_cents": 2500, "currency": "USD" },
        "paid": true
      }
    },
    "from": "pending",
    "on": "pay",
    "to": "paid",
    "waived": []
  }
}
```

## How It Works

1. Parses `.exert.jsonl` text via `Canon::parse_sources` and validates statically via `canon.validate()`.
2. Starts a pausable `Session::step(...)` coroutine.
3. Loops on `session.next_action()` (or `next_ready_batch()` for parallel waves), dispatches each `Handler::Op` to your Rust business logic, and feeds `{ "data": ... }` or `{ "errors": [...] }` back via `session.resume(...)`.

## Pros & Cons

* **Pros:** Minimal 2-crate dependency footprint (`serde` + `serde_json` only); `#![no_std]` + `alloc` compatible; full control over I/O, async runtimes, retries, and DB transactions; >160k transitions/sec in release builds.
* **Cons:** Host code must implement the coroutine driver loop and map every custom `op` name explicitly (no automatic shell execution).

## Limitations

* `lite` deliberately excludes subprocess execution (`cmd`), HTTP/MCP serving (`mcp`), and `OtelHub` (`otel`); opt into `rbac`, `query`, `conv`, or `otel-core` features as needed.
* Facts and envelopes serialize through `serde_json::Value` rather than zero-copy typed Rust structs.
