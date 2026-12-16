# Quality, Benchmarks & Audit Report

Auto-synced from `target/.cache/exert/fragments/*.md` via `make sync` and verified by `make check`.

## 1. Architectural Invariants (`.exert.jsonl`)

| Rule | Gate ID | Enforcement |
| :--- | :--- | :--- |
| `X01` | `x01.deps_and_unsafe` | `lite` depends only on `serde` + `serde_json` (`#![no_std]`); `unsafe` quarantined to `src/unsafe_*.rs` |
| `X02` | `x02.sans_io_purity` | Zero `std::fs`, `std::net`, `std::process`, `std::env` in `src/{model,canon,dag,fsa}.rs` |
| `X03` | `make size` | Artifact byte budgets + `target/.cache/exert/bundle/` isolation |
| `X04` | `x04.unit_and_bench` | Unit test matrix + core throughput benchmarks |
| `X05` | `x05.fmt_clippy_doc` | LF line endings, `cargo fmt --check`, `clippy -D warnings`, `rustdoc -D warnings` |
| `X06` | `make actions` | External GitHub Actions pinned to 40-char commit SHAs |
| `X07` | `x07.clean_root` | Zero root `.cache/`, `coverage/`, or legacy `v0.4.0` files |
| `X08` | `x08.living_docs` | 1:1 parity between `README.md`, `QUALITY.md`, and `target/.cache/exert/fragments/*.md` |

## 1.5 Rust Coverage (`unit-cover-rust.md`)

<!-- unit-cover-rust.md -->
| File | Line % | Region % | Funcs % | Missed Lines |
| :--- | ---: | ---: | ---: | ---: |
| `src/canon.rs` | 93.20% | 89.37% | 76.92% | 17 |
| `src/conv/asl.rs` | 96.68% | 95.26% | 76.92% | 7 |
| `src/conv/bpmn.rs` | 95.45% | 94.65% | 100.00% | 8 |
| `src/conv/cmmn.rs` | 93.57% | 92.20% | 75.00% | 9 |
| `src/conv/dmn.rs` | 99.29% | 98.56% | 100.00% | 1 |
| `src/conv/gha.rs` | 92.21% | 87.74% | 71.43% | 12 |
| `src/conv/mod.rs` | 96.43% | 87.23% | 75.00% | 3 |
| `src/conv/xml.rs` | 98.21% | 98.36% | 100.00% | 1 |
| `src/dag.rs` | 97.03% | 96.13% | 76.92% | 8 |
| `src/fsa.rs` | 96.08% | 96.14% | 100.00% | 19 |
| `src/main.rs` | 79.95% | 73.73% | 60.53% | 83 |
| `src/model.rs` | 100.00% | 100.00% | 100.00% | 0 |
| `src/runner.rs` | 83.80% | 85.48% | 100.00% | 29 |
| `src/serve/admin_api.rs` | 64.38% | 63.42% | 70.91% | 265 |
| `src/serve/auth.rs` | 98.18% | 94.78% | 94.74% | 2 |
| `src/serve/env_store.rs` | 78.80% | 75.85% | 74.07% | 60 |
| `src/serve/http.rs` | 87.62% | 84.57% | 81.82% | 39 |
| `src/serve/mcp_rpc.rs` | 94.41% | 95.39% | 93.75% | 17 |
| `src/serve/mcp_tools.rs` | 92.63% | 93.71% | 85.71% | 23 |
| `src/serve/mcp_upstream.rs` | 86.57% | 81.98% | 72.00% | 29 |
| `src/serve/mod.rs` | 78.63% | 78.18% | 52.38% | 53 |
| `src/serve/session.rs` | 92.65% | 88.59% | 89.19% | 18 |
| `src/telemetry/mod.rs` | 83.13% | 83.77% | 72.97% | 42 |
| `src/telemetry/otlp.rs` | 82.59% | 77.09% | 94.44% | 43 |
| `src/telemetry/ring.rs` | 98.51% | 98.73% | 100.00% | 1 |
| `src/unsafe_ffi.rs` | 83.19% | 77.71% | 83.33% | 20 |
| **all rust files** | **86.60%** | **84.50%** | **80.89%** | **809** |
<!-- /unit-cover-rust.md -->

## 2. Artifact Size Budgets (`bench-size.md`)

<!-- bench-size.md -->
| Artifact | Raw Size | Gzip (L9) | Budget |
| :--- | ---: | ---: | ---: |
| `exert` (release CLI) | **`1,182,872 B`** | `564,019 B` | `<= 2,000,000 B` |
| `exert.wasm` (`wasm32` `ffi`) | **`268,528 B`** | `92,394 B` | `<= 350,000 B` |
| `admin.min.html` (`web/` + `lmnop`) | **`247,305 B`** | `81,541 B` | `<= 524,288 B` |
<!-- /bench-size.md -->

## 3. Core Benchmarks (`bench-exert-core.md`)

<!-- bench-exert-core.md -->
| Workload | Throughput | Elapsed | Detail |
| :--- | ---: | ---: | :--- |
| 1. Parse + Kahn validate (401 nodes x 50) | `269 runs/s` | `185.74 ms` | `fp=e8167369` |
| 2. Two-phase FSA step (2000 transitions) | `80,040 steps/s` | `24.99 ms` | `gates+effects=2` |
<!-- /bench-exert-core.md -->

## 4. Core Unit Test Matrix (`unit-exert-core.md`)

<!-- unit-exert-core.md -->
| Suite | Category | Verified Case |
| :--- | :--- | :--- |
| `core_unit` | Positive | `positive_parse_and_validate_dag_fsa` |
| `core_unit` | Negative / Guard | `negative_duplicate_id_across_files_reports_both_locations` |
| `core_unit` | Positive | `positive_explicit_override_allows_shared_id` |
| `core_unit` | Negative / Guard | `negative_dag_cycle_and_unknown_ref_rejected` |
| `core_unit` | Positive | `positive_spread_and_dot_path_binding_with_dp_memo` |
| `core_unit` | Negative / Guard | `negative_missing_fact_fails_closed_deterministically` |
| `core_unit` | Edge / State / Scale | `edge_fsa_priority_probe_dry_run_and_fault_to_compensation` |
| `core_unit` | Positive | `positive_stage_disabled_row_forces_enabled_false` |
| `core_unit` | Positive | `positive_relative_meta_root_resolution` |
| `core_unit` | Positive | `positive_emit_unit_fragment_when_requested` |
| `core_unit` | Negative / Guard | `negative_schema_and_fsa_validation_guards` |
| `core_unit` | Edge / State / Scale | `edge_session_protocol_errors_and_nested_op_templates` |
| `core_unit` | Positive | `positive_and_negative_runner_exec_call` |
| `core_unit` | Positive | `positive_and_negative_ffi_coroutine_roundtrip` |
| `core_unit` | Edge / State / Scale | `edge_dag_topo_and_binding_coverage` |
| `core_unit` | Edge / State / Scale | `edge_fsa_session_all_modes_and_memo_err_coverage` |
| `cli_unit` | Positive | `positive_cli_help_and_version` |
| `cli_unit` | Negative / Guard | `negative_cli_flag_guards` |
| `cli_unit` | Positive | `positive_cli_folder_meta_root_validate_and_out_file` |
| `cli_unit` | Positive | `positive_cli_stdin_rules_and_batch_jsonl_facts` |
| `cli_unit` | Positive | `positive_cli_fsa_probe_and_step` |
| `cli_unit` | Positive | `positive_cli_conv_stdin_to_stdout` |
| `cli_unit` | Positive | `positive_and_negative_cli_conv_file_and_flags` |
| `cli_unit` | Negative / Guard | `negative_cli_serve_arg_and_missing_file_guards` |
| `mcp_unit` | Positive | `positive_mcp_initialize_tools_resources_completions_and_prompts` |
| `mcp_unit` | Positive | `positive_mcp_http_roundtrip_and_api_save_csrf_guard` |
| `mcp_unit` | Positive | `positive_and_negative_mcp_rpc_and_http_edge_branches` |
| `mcp_unit` | Positive | `positive_mcp_serve_stdio_cli_roundtrip` |
| `mcp_unit` | Positive | `positive_and_negative_mcp_upstream_stdio_proxy` |
| `mcp_unit` | Negative / Guard | `negative_mcp_upstream_spawn_and_eof_guards` |
| `mcp_unit` | Positive | `positive_mcp_session_hub_loads_directory_spec` |
| `mcp_unit` | Edge / State / Scale | `edge_mcp_upstream_empty_cmd_noise_and_rpc_error` |
| `mcp_unit` | Positive | `positive_and_negative_serve_auth_and_acl` |
| `mcp_unit` | Positive | `positive_and_negative_admin_openapi_contract_and_auth` |
| `mcp_unit` | Positive | `positive_and_negative_env_store_security_guards` |
| `mcp_unit` | Positive | `positive_and_negative_cli_auth_subcommands` |
| `mcp_unit` | Positive | `positive_and_negative_admin_fs_sandbox_and_mode_bits` |
| `conv_unit` | Positive | `positive_bpmn_roundtrip_and_cross_format_to_asl` |
| `conv_unit` | Positive | `positive_dmn_roundtrip_preserves_hit_order_priority` |
| `conv_unit` | Positive | `positive_cmmn_roundtrip_preserves_sentries_and_plan_items` |
| `conv_unit` | Positive | `positive_asl_roundtrip_preserves_choice_task_and_catch` |
| `conv_unit` | Positive | `positive_gha_roundtrip_preserves_steps_and_needs` |
| `conv_unit` | Negative / Guard | `negative_conv_malformed_inputs_and_unknown_formats` |
| `conv_unit` | Positive | `positive_conv_format_aliases_and_xml_edge_cases` |
| `conv_unit` | Positive | `positive_conv_aliases_cdata_and_asl_pass` |
| `conv_unit` | Edge / State / Scale | `edge_conv_fallbacks_for_asl_dmn_and_bpmn` |
<!-- /unit-exert-core.md -->

## 5. Exported Rust API Contract (`doc-definitions-exert.md`)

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
| `dispatch_rpc` | `fn` | `src/serve/mcp_rpc.rs` | Dispatches one parsed JSON-RPC 2.0 message against `hub`. |
| `list_tools` | `fn` | `src/serve/mcp_tools.rs` | Builds the full MCP `tools/list` array (built-in engine tools + active canon `tool` nodes). |
| `call_tool` | `fn` | `src/serve/mcp_tools.rs` | Dispatches an MCP `tools/call` invocation with live progress reporting and cancellation. |
| `read_node_resource` | `fn` | `src/serve/mcp_tools.rs` | Returns all record summaries matching an active node ID (for `exert://node/{id}`). |
| `UpstreamPool` | `struct` | `src/serve/mcp_upstream.rs` | Pool of active stdio MCP upstreams declared in the loaded [`Canon`]. |
| `ServeConfig` | `struct` | `src/serve/mod.rs` | Configuration for `exert serve`. |
| `run_auth_cli` | `fn` | `src/serve/mod.rs` | Executes `exert auth <session\|passwd\|token>` subcommands and returns a JSON [`Envelope`]. |
| `run_serve` | `fn` | `src/serve/mod.rs` | Entry point for `exert serve`. |
| `LogLevel` | `enum` | `src/serve/session.rs` | RFC 5424 syslog severity levels supported by MCP `logging/setLevel`. |
| `ClientSession` | `struct` | `src/serve/session.rs` | Per-client MCP session metadata. |
| `SseEvent` | `struct` | `src/serve/session.rs` | One SSE event retained in the replay ring buffer. |
| `SessionHub` | `struct` | `src/serve/session.rs` | Shared state across `--stdio` and `--http` MCP transports. |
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
