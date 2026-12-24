# Integration Guide

End-to-end recipes for embedding and connecting `exert v0.8.0` across all four runtime surfaces. Every pattern below is backed by runnable code in [`examples/`](../examples/README.md).

---

## 1. CLI, CI Pipelines & Git Hooks

`exert` reads `.exert.jsonl` by default (or any file/directory passed with repeatable `-f`) and prints one JSON envelope on `stdout`.

### Exit Codes

| Exit Code | Meaning | Output on `stdout` |
| :---: | :--- | :--- |
| `0` | Validation, check, probe, or transition succeeded | `{"data": ...}` |
| `1` | Rule/schema validation failure, gate failure, or runtime error | `{"errors": [{"code": "...", "id": "...", "msg": [...], "hint": "..."}]}` |
| `2` | Invalid CLI flags or usage error | `{"errors": [{"code": "E_CLI", ...}]}` |

### Common CLI Recipes

```sh
# Validate rules statically in CI (0 subprocesses executed)
exert -f .exert.jsonl -n

# Run all gates tagged speed=fast with up to 4 parallel workers and tag concurrency caps
exert -F speed=fast -j 4 --limit cpu=heavy:1 --limit stack=web:1

# Stream structured NDJSON progress events to stderr while keeping stdout pure JSON
exert -F speed=fast -j 4 --progress ndjson

# Probe outgoing transitions from an FSA state
exert -f release.jsonl -s draft

# Dry-run Phase-1 gates only, then commit Phase-2 effects with runtime facts
exert -f release.jsonl -s draft -e submit -d facts.json --dry-run
exert -f release.jsonl -s draft -e submit -d facts.json
```

See [`examples/cli-fsa/`](../examples/cli-fsa/README.md) for the complete runnable script.

---

## 2. Multi-File Overlays (`-f base.jsonl -f env.jsonl`)

Pass multiple `-f` files (or a directory, loaded lexicographically) to layer environment-specific policies on top of a base canon.

- **Same-kind replacement requires explicit opt-in:** set `"override": true` on the overriding record. Without it, duplicate IDs fail with `E_DUP_ID`.
- **Cross-kind replacement is forbidden:** overriding a `fact` with a `gate` (or a `tool` with a `gate`) fails closed at load time with `E_OVERLAY_KIND`.

```json
// base.jsonl
{"kind":"fact","id":"tier","default":"free"}
{"kind":"gate","id":"check_quota","cmd":["./scripts/quota.sh","$tier"]}

// prod.jsonl
{"kind":"fact","id":"tier","override":true,"default":"enterprise"}
```

```sh
exert -f base.jsonl -f prod.jsonl -n
```

---

## 3. Embedded Rust (`lite` / `#![no_std]` Sans-I/O Coroutine)

Add `exert` with `default-features = false, features = ["lite"]` for zero-I/O execution (only `serde` + `serde_json`). Your host application drives the `Session` coroutine loop and executes `Handler::Op` calls directly in-process.

```toml
[dependencies]
exert = { version = "0.8", default-features = false, features = ["lite"] }
serde_json = "1"
```

```rust
use exert::{CallReq, Canon, Envelope, ExertError, Handler, Session, SourceDoc, StepOut};
use serde_json::{Value, json};
use std::collections::BTreeMap;

let canon = Canon::parse_sources(&[SourceDoc {
    name: "order.jsonl",
    root: ".",
    content: RULES_JSONL,
}])?;
canon.validate()?;

let mut sess = Session::step(canon, "pending".into(), "pay".into(), BTreeMap::new(), false);
loop {
    match sess.next_action() {
        StepOut::Call { call } => {
            let env = handle_op(&call); // return Envelope::ok(...) or Envelope::err(...)
            sess.resume(&call.id, env)?;
        }
        StepOut::Done { result } => break result,
    }
}
```

- **Optional `#![no_std]` feature flags:** combine `lite` with `rbac`, `query`, `conv`, and zero-dep `otel-core` as needed.
- See [`examples/rust-lib/`](../examples/rust-lib/README.md) for the complete runnable crate.

---

## 4. WebAssembly (`exert.wasm`) for Node, Workers & Polyglot Hosts

The `wasm32-unknown-unknown` build (`--no-default-features --features ffi`) exports a zero-import coroutine ABI (`memory`, `alloc`, `dealloc`, `exert_call`) so any WASM runtime (Node.js, browsers, Cloudflare Workers, `wazero`) can evaluate `.exert.jsonl` identically to Rust.

### Coroutine ABI v2 Opcodes

| Opcode | Name | Input Payload | Output Envelope |
| :---: | :--- | :--- | :--- |
| `0` | `OP_ABI_VERSION` | `""` | `{"data":{"abi":2}}` |
| `1` | `OP_LOAD` | Raw `.exert.jsonl` UTF-8 text | `{"data":{"fingerprint":"..."}}` or `{"errors":[...]}` |
| `2` | `OP_VALIDATE` | `""` | `{"data":{...}}` or `{"errors":[...]}` |
| `3` | `OP_CHECK` | `{"targets":[...],"facts":{...}}` | `StepOut` (`Call` or `Done`) |
| `4` | `OP_PROBE` | `{"state":"...","event":null,"facts":{...}}` | `StepOut` |
| `5` | `OP_STEP` | `{"state":"...","event":"...","facts":{...},"dry_run":false}` | `StepOut` |
| `6` | `OP_RESUME` | `{"id":"...","envelope":{"data":...}}` | Next `StepOut` |
| `7` | `OP_CLEAR` | `""` | `{"data":{"cleared":true}}` |

`exert_call(opcode, ptr, len)` returns a packed `u64` (`(out_ptr << 32) | out_len`). Copy the UTF-8 JSON bytes from linear memory, then call `dealloc(out_ptr, out_len)`. See [`examples/wasm-node/run.mjs`](../examples/wasm-node/run.mjs) for a full Node.js host implementation including parity assertions.

---

## 5. MCP 2025-11-25 Clients (`--stdio` & Streamable HTTP)

`exert serve` exposes built-in tools (`exert_check`, `exert_probe`, `exert_step`, `exert_query`, `exert_dry_run`, `exert_stage_rows`), every active canon `tool` record, and allowlisted stdio `upstream` servers over MCP `2025-11-25`.

### Stdio Transport (Claude Desktop, Cursor, Codex, `agy`)

```json
{
  "mcpServers": {
    "exert": {
      "command": "/usr/local/bin/exert",
      "args": ["serve", "--stdio", "-f", "/path/to/.exert.jsonl"]
    }
  }
}
```

### Streamable HTTP Transport (`POST /mcp`)

```sh
# Start local MCP + Admin Workbench on loopback (default port 7437)
exert serve --http -p 7437 -f .exert.jsonl

# Initialize a session
curl -sS -i [http://127.0.0.1:7437/mcp](http://127.0.0.1:7437/mcp) \
  -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"initialize"}'
```

Include `Accept: text/event-stream` on `POST /mcp` to receive live progress and heartbeat SSE notifications during long-running gate waves. See [`examples/mcp-serve/`](../examples/mcp-serve/README.md) and [`schemas/openapi.admin.json`](../schemas/openapi.admin.json).

---

## 6. OpenTelemetry & W3C `traceparent` Correlation

`exert` includes a zero-dependency OTLP/JSON emitter (`exert::otel`) that tees spans, logs, and metrics to:
- **In-memory ring & Admin Workbench** (`/admin/sse`, `/admin/otel/buffer`)
- **Local NDJSON file** via `EXERT_OTEL_FILE=/path/to/otel.ndjson`
- **Any OTLP/HTTP JSON collector** (Grafana LGTM, Jaeger, OpenTelemetry Collector) via `OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318`

### End-to-End W3C `traceparent` Propagation

`exert` parses incoming W3C `traceparent` values (`00-<32hex>-<16hex>-<2hex>`), links every `mcp.tool.*` and `exec.node.*` span to the caller's trace, and injects a freshly-minted child `TRACEPARENT` into every spawned subprocess environment (unless the record explicitly pins `env.TRACEPARENT`). Malformed `traceparent` values fall back cleanly to a fresh root trace.

| Transport | How Caller Supplies Parent Trace | Resulting Span Hierarchy |
| :--- | :--- | :--- |
| **CLI** | `TRACEPARENT="00-<trace>-<parent>-01" exert ...` | `<parent>` → `exec.node.<id>` → child `TRACEPARENT` env |
| **HTTP MCP (`POST /mcp`)** | HTTP header `Traceparent: 00-<trace>-<parent>-01` (takes precedence over `_meta.traceparent`) | `<parent>` → `mcp.tool.<name>` → `exec.node.<id>` → child `TRACEPARENT` env |
| **Stdio MCP (`--stdio`)** | JSON-RPC `params._meta.traceparent` | `<parent>` → `mcp.tool.<name>` → `exec.node.<id>` → child `TRACEPARENT` env |

```sh
# Example: correlate a CLI run with an upstream trace and persist OTLP spans locally
TRACEPARENT="00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01" \
EXERT_OTEL_FILE="/tmp/exert-otel.ndjson" \
  exert -f release.jsonl -s draft -e submit
```
