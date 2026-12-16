# exert

<!-- doc-badges.md -->
[![CI](https://github.com/gunawanwijaya/exert/actions/workflows/ci.yml/badge.svg)](https://github.com/gunawanwijaya/exert/actions/workflows/ci.yml)
[![Release](https://img.shields.io/badge/release-v0.5.0-orange)](https://github.com/gunawanwijaya/exert/releases)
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
- **Zero-Dep OTLP Telemetry:** Set `OTEL_EXPORTER_OTLP_ENDPOINT=[http://127.0.0.1:4318](http://127.0.0.1:4318)` to stream traces, logs, and metrics alongside the built-in `/admin/sse` ring buffer.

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

## Exported Rust API Contract

<!-- doc-definitions-exert.md -->
| Symbol | Kind | Module | Description |
| :--- | :--- | :--- | :--- |
| `SourceDoc` | `struct` | `src/canon.rs` | One `.exert.jsonl` source buffer paired with its display filename and resolved base root. |
| `FactNode` | `struct` | `src/canon.rs` | Compiled `fact` entry inside [`Canon`]. |
| `ExecNode` | `struct` | `src/canon.rs` | Compiled `tool` or `gate` executable node inside [`Canon`]. |
| `EdgeNode` | `struct` | `src/canon.rs` | Compiled `edge` transition inside [`Canon`]. |
| `ActorNode` | `struct` | `src/canon.rs` | Compiled `actor` principal inside [`Canon`]. |
| `Canon` | `struct` | `src/canon.rs` | Immutable compiled rule & workflow canon parsed from one or more `.exert.jsonl` files. |
| `stage_disabled_row` | `fn` | `src/canon.rs` | Validates a single JSONL row string and forces `"enabled": false` for safe AI staging. |
| `from_asl` | `fn` | `src/conv/asl.rs` | Imports an Amazon States Language (ASL) JSON state machine into canonical Exert records. |
| `to_asl` | `fn` | `src/conv/asl.rs` | Exports canonical Exert records to Amazon States Language (ASL) JSON. |
| `from_bpmn` | `fn` | `src/conv/bpmn.rs` | Imports a BPMN 2.0 XML process into canonical Exert records. |
| `to_bpmn` | `fn` | `src/conv/bpmn.rs` | Exports canonical Exert records to OMG BPMN 2.0 XML. |
| `from_cmmn` | `fn` | `src/conv/cmmn.rs` | Imports a CMMN 1.1 XML case plan into canonical Exert records. |
| `to_cmmn` | `fn` | `src/conv/cmmn.rs` | Exports canonical Exert records to OMG CMMN 1.1 XML. |
| `from_dmn` | `fn` | `src/conv/dmn.rs` | Imports a DMN 1.3 XML decision table into canonical Exert records. |
| `to_dmn` | `fn` | `src/conv/dmn.rs` | Exports canonical Exert records to OMG DMN 1.3 XML. |
| `from_gha` | `fn` | `src/conv/gha.rs` | Imports a GitHub Actions workflow YAML into canonical Exert `gate` and `edge` records. |
| `to_gha` | `fn` | `src/conv/gha.rs` | Exports canonical Exert `gate`/`tool` records into a GitHub Actions workflow YAML. |
| `Format` | `enum` | `src/conv/mod.rs` | Supported workflow and rule formats for `exert conv`. |
| `detect_format` | `fn` | `src/conv/mod.rs` | Auto-detects the input workflow format from its content prefix and structural markers. |
| `XmlNode` | `struct` | `src/conv/xml.rs` | Parsed XML element with namespace-stripped local tag name. |
| `xml_escape` | `fn` | `src/conv/xml.rs` | Escapes special XML characters for safe attribute or text emission. |
| `parse_xml` | `fn` | `src/conv/xml.rs` | Parses an XML document into its root [`XmlNode`] using `roxmltree`. |
| `extract_refs` | `fn` | `src/dag.rs` | Extracts root `$id` references (excluding built-in `$root`) from an executable node. |
| `topo_order` | `fn` | `src/dag.rs` | Resolves the topological execution order (dependencies first) for `targets` using Kahn's algorithm. |
| `build_call` | `fn` | `src/dag.rs` | Resolves all `$id` and `...$id` bindings on `node`, failing closed with `E_FACT_MISSING`. |
| `ValidationReport` | `struct` | `src/fsa.rs` | Static validation summary returned by [`Canon::validate`]. |
| `Session` | `struct` | `src/fsa.rs` | Pausable Sans-I/O execution session with per-step DP memoization. |
| `WASM_ABI_VERSION` | `const` | `src/lib.rs` | Wire ABI version for `exert_call` (JSON Sans-I/O coroutine framing). |
| `BUILTIN_SCHEMA_V1` | `const` | `src/lib.rs` | Built-in Draft 2020-12 JSON Schema for `.exert.jsonl` v0.5 records. |
| `Record` | `enum` | `src/model.rs` | Tagged `.exert.jsonl` record. |
| `Handler` | `enum` | `src/model.rs` | Resolved external handler specification for a `tool` or `gate` call. |
| `CallReq` | `struct` | `src/model.rs` | Outbound Sans-I/O call yielded by [`crate::Session::next_action`]. |
| `ExertError` | `struct` | `src/model.rs` | Structured diagnostic error entry inside [`Envelope::Errors`]. |
| `Envelope` | `enum` | `src/model.rs` | Exclusive `{ "data": ... }` XOR `{ "errors": [...] }` wire envelope. |
| `StepOut` | `enum` | `src/model.rs` | Step output yielded by the pausable Sans-I/O [`crate::Session`] coroutine. |
| `exec_call` | `fn` | `src/runner.rs` | Executes a single [`CallReq`] natively via `std::process::Command`. |
| `exec_call_cancellable` | `fn` | `src/runner.rs` | Executes a single [`CallReq`] natively, terminating the child if `cancel` flips to `true`. |
| `run_session` | `fn` | `src/runner.rs` | Drives a [`Session`] to completion using [`exec_call`]. |
| `run_session_with_hooks` | `fn` | `src/runner.rs` | Drives a [`Session`] with cancellation checks and per-node progress callbacks. |
| `OPENAPI_ADMIN_JSON` | `const` | `src/serve/admin_api.rs` | Embedded OpenAPI 3.1.0 specification generated by `tool sync --write`. |
| `LoginReq` | `struct` | `src/serve/admin_api.rs` | Human login credentials for `POST /admin/login`. |
| `AuthMeRes` | `struct` | `src/serve/admin_api.rs` | Authenticated principal snapshot returned by `/admin/login` and `/admin/me`. |
| `LogoutRes` | `struct` | `src/serve/admin_api.rs` | Logout confirmation payload returned by `POST /admin/logout`. |
| `CanonRes` | `struct` | `src/serve/admin_api.rs` | Active canon snapshot returned by `GET /admin/canon`. |
| `FsEntry` | `struct` | `src/serve/admin_api.rs` | One metadata-only filesystem entry inside the workspace root (`GET /admin/fs`). |
| `FsListRes` | `struct` | `src/serve/admin_api.rs` | Sandboxed downward directory listing returned by `GET /admin/fs`. |
| `SaveCanonReq` | `struct` | `src/serve/admin_api.rs` | Atomic canon replacement request for `POST /admin/save`. |
| `SaveCanonRes` | `struct` | `src/serve/admin_api.rs` | Updated fingerprint returned by `POST /admin/save`. |
| `ProbeReq` | `struct` | `src/serve/admin_api.rs` | Phase-1 read-only FSA transition probe payload for `POST /admin/probe`. |
| `StepReq` | `struct` | `src/serve/admin_api.rs` | Phase-1 + Phase-2 FSA transition payload for `POST /admin/step`. |
| `hash_password` | `fn` | `src/serve/auth.rs` | Hashes a human password into a PHC `$argon2id$...` string safe for `.exert.jsonl`. |
| `verify_password` | `fn` | `src/serve/auth.rs` | Verifies a plaintext password against a stored PHC `$argon2id$...` string. |
| `generate_agent_token` | `fn` | `src/serve/auth.rs` | Generates a 256-bit random agent bearer token (`exert_tok_<hex>`) and its lowercase hex SHA-256 digest. |
| `sha256_hex` | `fn` | `src/serve/auth.rs` | Returns lowercase hex SHA-256 of `input`. |
| `verify_token` | `fn` | `src/serve/auth.rs` | Constant-time verification of a bearer token against a stored hex SHA-256 digest. |
| `generate_session_key` | `fn` | `src/serve/auth.rs` | Generates a random 32-byte server-ephemeral HMAC key for signing `HttpOnly` session cookies. |
| `sign_session` | `fn` | `src/serve/auth.rs` | Signs `<actor_id>.<exp_unix>` into `<actor_id>.<exp_unix>.<sig_hex>`. |
| `verify_session` | `fn` | `src/serve/auth.rs` | Verifies a signed session cookie and returns `Some(actor_id)` if valid and unexpired. |
| `acl_matches` | `fn` | `src/serve/auth.rs` | Returns `true` if `action` (e.g. `"admin:save"`, `"step:pending:approve"`) matches any pattern in `allow`. |
| `actor_allows` | `fn` | `src/serve/auth.rs` | Checks whether `actor_id` is permitted to perform `action` under `canon`'s active `acl` roles. |
| `EnvStore` | `struct` | `src/serve/env_store.rs` | Verified in-memory credential store resolved from `.exert.env` + process environment. |
| `parse_dotenv` | `fn` | `src/serve/env_store.rs` | Parses a strict `KEY=VALUE` dotenv buffer supporting single/double quotes and `#` comments. |
| `upsert_env_file` | `fn` | `src/serve/env_store.rs` | Atomically upserts `key = value` into `env_path` with strict `0600` permissions. |
| `bind_http_listener` | `fn` | `src/serve/http.rs` | Binds an HTTP listener on `127.0.0.1:<port>` (or walks `4200..=4299` when `port` is `None`). |
| `serve_http_loop` | `fn` | `src/serve/http.rs` | Serves incoming HTTP connections on `listener` until the listener closes. |
| `MCP_PROTOCOL_VERSION` | `const` | `src/serve/mcp_rpc.rs` | Protocol version advertised during `initialize`. |
| `RpcOutcome` | `struct` | `src/serve/mcp_rpc.rs` | Result of dispatching a single JSON-RPC 2.0 message. |
| `req_id_key` | `fn` | `src/serve/mcp_rpc.rs` | Converts a JSON-RPC `id` (`string \| number`) into a canonical lookup key. |
| `dispatch_rpc` | `fn` | `src/serve/mcp_rpc.rs` | Dispatches one parsed JSON-RPC 2.0 message against `hub`. |
| `cancel_flag_for_test` | `fn` | `src/serve/mcp_rpc.rs` | Helper used by tests to inspect cancellation registration without spawning HTTP/stdio. |
| `list_tools` | `fn` | `src/serve/mcp_tools.rs` | Builds the full MCP `tools/list` array (built-in engine tools + active canon `tool` nodes). |
| `call_tool` | `fn` | `src/serve/mcp_tools.rs` | Dispatches an MCP `tools/call` invocation with live progress reporting and cancellation. |
| `read_node_resource` | `fn` | `src/serve/mcp_tools.rs` | Returns all record summaries matching an active node ID (for `exert://node/{id}`). |
| `allow_matches` | `fn` | `src/serve/mcp_upstream.rs` | Returns `true` if `tool_name` matches any pattern in `allow` (`*`, `prefix*`, or exact). |
| `UpstreamPool` | `struct` | `src/serve/mcp_upstream.rs` | Pool of active stdio MCP upstreams declared in the loaded [`Canon`]. |
| `ServeConfig` | `struct` | `src/serve/mod.rs` | Configuration for `exert serve`. |
| `run_auth_cli` | `fn` | `src/serve/mod.rs` | Executes `exert auth <session\|passwd\|token>` subcommands and returns a JSON [`Envelope`]. |
| `format_auth_envelope` | `fn` | `src/serve/mod.rs` | Formats an [`Envelope`] JSON line for CLI output. |
| `env_file_exists` | `fn` | `src/serve/mod.rs` | Helper to check whether `env_file` exists on disk. |
| `run_stdio_loop` | `fn` | `src/serve/mod.rs` | Runs the cancel-aware sequential `--stdio` JSON-RPC 2.0 loop. |
| `run_serve` | `fn` | `src/serve/mod.rs` | Entry point for `exert serve`. |
| `LogLevel` | `enum` | `src/serve/session.rs` | RFC 5424 syslog severity levels supported by MCP `logging/setLevel`. |
| `ClientSession` | `struct` | `src/serve/session.rs` | Per-client MCP session metadata. |
| `SseEvent` | `struct` | `src/serve/session.rs` | One SSE event retained in the replay ring buffer. |
| `SessionHub` | `struct` | `src/serve/session.rs` | Shared state across `--stdio` and `--http` MCP transports. |
| `LoadedFiles` | `type` | `src/serve/session.rs` | Loaded `.jsonl` source tuples `(display_name, base_root, raw_content)` paired with the primary writable file path. |
| `load_files_from_specs` | `fn` | `src/serve/session.rs` | Loads all `.jsonl` files from CLI `-f` specs (files or directories). |
| `TraceId` | `type` | `src/telemetry/mod.rs` | W3C 16-byte trace identifier. |
| `SpanId` | `type` | `src/telemetry/mod.rs` | W3C 8-byte span identifier. |
| `AttrVal` | `enum` | `src/telemetry/mod.rs` | Typed telemetry attribute value compatible with OTLP JSON. |
| `SpanData` | `struct` | `src/telemetry/mod.rs` | Completed trace span emitted to registered [`SpanProcessor`]s. |
| `LogData` | `struct` | `src/telemetry/mod.rs` | Structured log record emitted to registered [`LogProcessor`]s. |
| `MetricPoint` | `struct` | `src/telemetry/mod.rs` | Timestamped metric sample emitted to registered [`MetricProcessor`]s. |
| `SpanProcessor` | `trait` | `src/telemetry/mod.rs` | Pluggable sink invoked synchronously when a span ends. |
| `LogProcessor` | `trait` | `src/telemetry/mod.rs` | Pluggable sink invoked synchronously when a log record is emitted. |
| `MetricProcessor` | `trait` | `src/telemetry/mod.rs` | Pluggable sink invoked synchronously when a metric point is recorded. |
| `TelemetryQuery` | `trait` | `src/telemetry/mod.rs` | Read interface shared between local ring storage and remote telemetry backends. |
| `TelemetryHub` | `struct` | `src/telemetry/mod.rs` | Fan-out telemetry tee. Always owns a local `RingTelemetry` store and forwards every signal to all registered processors. |
| `now_ns` | `fn` | `src/telemetry/mod.rs` | Returns the current Unix timestamp in nanoseconds. |
| `next_trace_id` | `fn` | `src/telemetry/mod.rs` | Generates a non-zero 16-byte W3C trace ID. |
| `next_span_id` | `fn` | `src/telemetry/mod.rs` | Generates a non-zero 8-byte W3C span ID. |
| `hex_encode` | `fn` | `src/telemetry/mod.rs` | Encodes a byte slice as lowercase hexadecimal. |
| `OtlpStatus` | `struct` | `src/telemetry/otlp.rs` | Live health and drop counters for the remote OTLP/HTTP exporter. |
| `OtlpHttpExporter` | `struct` | `src/telemetry/otlp.rs` | Background-thread OTLP/HTTP JSON exporter with bounded queueing and backoff. |
| `RingSnapshot` | `struct` | `src/telemetry/ring.rs` | Delta snapshot of buffered telemetry signals and OTLP exporter status. |
| `RingTelemetry` | `struct` | `src/telemetry/ring.rs` | Bounded in-memory ring buffer backing `/admin/sse` and `/admin/telemetry/buffer`. |
| `OP_ABI_VERSION` | `const` | `src/unsafe_ffi.rs` | Returns the ABI version integer. |
| `OP_LOAD` | `const` | `src/unsafe_ffi.rs` | Loads `.exert.jsonl` text into the thread-local realm. |
| `OP_VALIDATE` | `const` | `src/unsafe_ffi.rs` | Validates the loaded canon statically (`exert -n`). |
| `OP_CHECK` | `const` | `src/unsafe_ffi.rs` | Starts a `check` session and yields the first [`crate::StepOut`]. |
| `OP_PROBE` | `const` | `src/unsafe_ffi.rs` | Starts a `probe` session and yields the first [`crate::StepOut`]. |
| `OP_STEP` | `const` | `src/unsafe_ffi.rs` | Starts a `step` session and yields the first [`crate::StepOut`]. |
| `OP_RESUME` | `const` | `src/unsafe_ffi.rs` | Resumes the active session with `{ "id": "...", "envelope": { ... } }` and yields the next [`crate::StepOut`]. |
| `OP_CLEAR` | `const` | `src/unsafe_ffi.rs` | Clears the thread-local realm. |
| `alloc` | `extern fn` | `src/unsafe_ffi.rs` | Allocates `len` bytes in guest/native memory. |
| `dealloc` | `extern fn` | `src/unsafe_ffi.rs` | Frees memory previously returned by [`alloc`] or [`exert_call`]. `ptr` must have been allocated with exact byte length `len`. |
| `exert_call` | `extern fn` | `src/unsafe_ffi.rs` | Invokes an `exert` opcode on `wasm32` (`(ptr << 32) \| len` packed return). `ptr..ptr + len` must be readable WASM linear memory. |
<!-- /doc-definitions-exert.md -->

## Artifact Size Budgets

<!-- bench-size.md -->
| Artifact | Raw Size | Gzip (L9) | Budget |
| :--- | ---: | ---: | ---: |
| `exert` (release CLI) | **`1,182,872 B`** | `564,061 B` | `<= 2,000,000 B` |
| `exert.wasm` (`wasm32` `ffi`) | **`268,528 B`** | `92,402 B` | `<= 350,000 B` |
| `admin.min.html` (`web/` + `lmnop`) | **`247,305 B`** | `81,541 B` | `<= 524,288 B` |
<!-- /bench-size.md -->

## Core Benchmarks

<!-- bench-exert-core.md -->
| Workload | Throughput | Elapsed | Detail |
| :--- | ---: | ---: | :--- |
| 1. Parse + Kahn validate (401 nodes x 50) | `267 runs/s` | `187.10 ms` | `fp=e8167369` |
| 2. Two-phase FSA step (2000 transitions) | `84,182 steps/s` | `23.76 ms` | `gates+effects=2` |
<!-- /bench-exert-core.md -->

Full quality gates and test audit matrix live in [`QUALITY.md`](./QUALITY.md).

## License

MIT
