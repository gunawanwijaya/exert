# Quality, Benchmarks & Audit Report

> Auto-synced verification & contract ledger for auditors and maintainers. For onboarding and operational guides, start with [`README.md`](./README.md), [`docs/integration.md`](./docs/integration.md), [`docs/provisioning.md`](./docs/provisioning.md), and [`docs/development.md`](./docs/development.md).

Auto-synced from `target/.cache/exert/fragments/*.md` via `make sync` and verified by `make check`.

## 1. Architectural Invariants (`.exert.jsonl`)

| Rule | Gate ID | Enforcement |
| :--- | :--- | :--- |
| `X01` | `x01_deps_and_unsafe` | All deps `optional = true`; `otel-core` has 0 deps, `lite` has `serde` + `serde_json` (`#![no_std]`); `unsafe` quarantined to `src/unsafe_*.rs` |
| `X02` | `x02_sans_io_purity` | Zero `std::fs`, `std::net`, `std::process`, `std::env` in `src/{model,bitset,canon,dag,fsa,rbac,query,otel/ring}.rs` |
| `X03` | `make size` | Artifact byte budgets (`cli <= 2 MB`, `wasm <= 450 KB`, `admin.min.html <= 256 KiB`) in `target/.cache/exert/bundle/` |
| `X04` | `x04_unit_and_bench` / `x04_web_unit_bench` / `x04_cov` / `x04_web_cdp` | Rust unit/fuzz/concurrency-load + `otel-parity`, `llvm-cov` (`>= 90%` core, `>= 85%` total lines & funcs), Web unit/fuzz/bench & fail-closed headless Chromium CDP |
| `X05` | `x05_fmt_clippy_doc` / `x05_web_lint_tsc` | LF line endings, `cargo fmt --check`, `clippy -D warnings`, `rustdoc -D warnings`, Biome `--error-on-warnings`, and `tsc --strict` |
| `X06` | `make actions` | External GitHub Actions pinned to 40-char commit SHAs |
| `X07` | `x07_clean_root` | Zero root clutter, retired legacy files (`web/api.d.ts`, `web/icons.js`), or blank lines in `.exert.jsonl` |
| `X08` | `x08_living_docs` | 1:1 parity between `README.md`, `QUALITY.md`, `schemas/openapi.admin.json`, and `target/.cache/exert/fragments/*.md` |

## 1.5 Rust Coverage (`unit-cover-rust.md`)

<!-- unit-cover-rust.md -->
| File | Line % | Region % | Funcs % | Missed Lines |
| :--- | ---: | ---: | ---: | ---: |
| `src/bitset.rs` | 93.26% | 92.33% | 97.44% | 23 |
| `src/canon.rs` | 95.67% | 93.92% | 88.89% | 28 |
| `src/conv/asl.rs` | 96.86% | 95.49% | 76.92% | 7 |
| `src/conv/bpmn.rs` | 97.30% | 97.45% | 100.00% | 5 |
| `src/conv/cmmn.rs` | 94.63% | 93.33% | 75.00% | 8 |
| `src/conv/dmn.rs` | 99.32% | 99.31% | 100.00% | 1 |
| `src/conv/gha.rs` | 94.92% | 92.82% | 81.25% | 9 |
| `src/conv/mod.rs` | 96.43% | 88.30% | 75.00% | 3 |
| `src/conv/xml.rs` | 98.21% | 98.36% | 100.00% | 1 |
| `src/dag.rs` | 88.75% | 88.12% | 76.19% | 45 |
| `src/fsa.rs` | 87.95% | 86.98% | 97.62% | 98 |
| `src/main.rs` | 80.22% | 75.26% | 72.50% | 109 |
| `src/model.rs` | 100.00% | 100.00% | 100.00% | 0 |
| `src/otel/mod.rs` | 94.17% | 90.68% | 95.83% | 24 |
| `src/otel/otlp.rs` | 85.75% | 81.84% | 84.00% | 51 |
| `src/otel/ring.rs` | 96.30% | 96.18% | 100.00% | 5 |
| `src/query.rs` | 94.32% | 87.59% | 100.00% | 10 |
| `src/rbac.rs` | 100.00% | 100.00% | 100.00% | 0 |
| `src/runner.rs` | 87.17% | 85.13% | 92.31% | 77 |
| `src/serve/admin_api.rs` | 79.30% | 78.12% | 81.40% | 106 |
| `src/serve/auth.rs` | 92.44% | 88.49% | 94.12% | 9 |
| `src/serve/env_store.rs` | 73.93% | 73.60% | 73.91% | 67 |
| `src/serve/http.rs` | 79.27% | 76.29% | 84.21% | 114 |
| `src/serve/mcp_rpc.rs` | 97.08% | 94.96% | 88.46% | 10 |
| `src/serve/mcp_tools.rs` | 87.53% | 84.90% | 86.96% | 59 |
| `src/serve/mcp_upstream.rs` | 77.39% | 80.87% | 64.71% | 52 |
| `src/serve/mod.rs` | 71.90% | 67.04% | 33.33% | 43 |
| `src/serve/session.rs` | 90.04% | 87.87% | 89.47% | 54 |
| `src/serve/stdio.rs` | 66.67% | 64.71% | 50.00% | 8 |
| `src/unsafe_ffi.rs` | 88.48% | 89.55% | 100.00% | 19 |
| **all rust files** | **88.22%** | **85.82%** | **86.98%** | **1045** |
<!-- /unit-cover-rust.md -->

## 2. Artifact Size Budgets (`bench-size.md`)

<!-- bench-size.md -->
| Artifact | Raw Size | Gzip (L9) | Budget |
| :--- | ---: | ---: | ---: |
| `exert` (release CLI) | **`1,415,832 B`** | `664,640 B` | `<= 2,000,000 B` |
| `exert.wasm` (`wasm32` `ffi`) | **`402,432 B`** | `133,289 B` | `<= 450,000 B` |
| `admin.min.html` (`web/admin/` + `lmnop@0.6.1`) | **`245,532 B`** | `82,160 B` | `<= 262,144 B` |
<!-- /bench-size.md -->

## 3. Core Benchmarks (`bench-exert-core.md`)

<!-- bench-exert-core.md -->
| Workload | Throughput | Elapsed | Detail |
| :--- | ---: | ---: | :--- |
| 1. Parse + tag-bitset + Kahn validate (401 nodes x 50) | `125 runs/s` | `398.77 ms` | `fp=5bcdb061` |
| 2. Two-phase FSA step (2000 transitions) | `41,463 steps/s` | `48.24 ms` | `gates+effects=2` |
| 3. Tag-bitset + 1-hop query (200 queries / 401 nodes) | `68 queries/s` | `2937.93 ms` | `SmallBitSet` |
<!-- /bench-exert-core.md -->

## 4. Core Unit, Fuzz & Concurrency Matrix (`unit-exert-core.md`)

<!-- unit-exert-core.md -->
| Suite | Category | Verified Case |
| :--- | :--- | :--- |
| `core_unit` | Positive | `positive_parse_and_validate_dag_fsa` |
| `core_unit` | Negative / Guard | `negative_duplicate_id_across_files_reports_both_locations` |
| `core_unit` | Positive | `positive_explicit_override_allows_shared_id` |
| `core_unit` | Negative / Guard | `negative_dag_cycle_and_unknown_ref_rejected` |
| `core_unit` | Positive | `positive_spread_dot_path_env_and_dp_memo` |
| `core_unit` | Negative / Guard | `negative_missing_fact_fails_closed_deterministically` |
| `core_unit` | Positive | `positive_and_negative_four_state_disabled_and_state_circuit_breaker` |
| `core_unit` | Positive | `positive_and_negative_smallbitset_tags_and_filters` |
| `core_unit` | Positive | `positive_needs_ordering_and_parallel_kahn_waves` |
| `core_unit` | Edge / State / Scale | `edge_fsa_priority_probe_dry_run_and_fault_to_compensation` |
| `core_unit` | Positive | `positive_stage_disabled_row_forces_enabled_false_and_strips_waiver` |
| `core_unit` | Positive | `positive_relative_meta_root_resolution` |
| `core_unit` | Positive | `positive_emit_unit_fragment_when_requested` |
| `core_unit` | Negative / Guard | `negative_schema_and_fsa_validation_guards` |
| `core_unit` | Edge / State / Scale | `edge_session_protocol_errors_and_nested_op_templates` |
| `core_unit` | Positive | `positive_and_negative_runner_exec_call_and_parallel_waves` |
| `core_unit` | Positive | `positive_otel_ring_persistence_and_http_otlp_export` |
| `core_unit` | Positive | `positive_and_negative_ffi_coroutine_roundtrip` |
| `core_unit` | Edge / State / Scale | `edge_dag_topo_and_binding_coverage` |
| `core_unit` | Edge / State / Scale | `edge_fsa_session_all_modes_and_memo_err_coverage` |
| `core_unit` | Negative / Guard | `negative_failed_needs_blocks_downstream_wave` |
| `core_unit` | Positive | `positive_query_neighbors_and_bitset_edges` |
| `core_unit` | Positive | `positive_otel_helpers_and_kv_decoding` |
| `core_unit` | Negative / Guard | `negative_ffi_error_paths` |
| `core_unit` | Positive | `runner_wall_clock_elapsed_vs_stage_total` |
| `core_unit` | Positive | `runner_work_conserving_pool_avoids_hol_blocking` |
| `core_unit` | Positive | `runner_traced_otel_spans_overlap_real_windows` |
| `core_unit` | Positive | `strict_unknown_field_fails_with_hint` |
| `core_unit` | Positive | `strict_tag_limits_validation_cases` |
| `core_unit` | Positive | `strict_resolve_jobs_and_parse_tag_limit_arg` |
| `core_unit` | Positive | `runner_tag_limits_cap_slow_nodes_while_fast_overlaps` |
| `core_unit` | Positive | `runner_continuous_dispatch_and_live_otel_observer` |
| `core_unit` | Positive | `fsa_next_ready_calls_orders_errors_deterministically` |
| `core_unit` | Negative / Guard | `negative_cross_kind_override_rejected` |
| `core_unit` | Positive | `positive_and_negative_w3c_traceparent_parsing` |
| `core_unit` | Positive | `positive_runner_propagates_traceparent_to_span_and_subprocess` |
| `cli_unit` | Positive | `positive_cli_help_and_version` |
| `cli_unit` | Negative / Guard | `negative_cli_flag_guards` |
| `cli_unit` | Positive | `positive_cli_folder_meta_root_validate_and_out_file` |
| `cli_unit` | Positive | `positive_cli_stdin_explicit_and_git_hook_safe` |
| `cli_unit` | Positive | `positive_cli_stdin_rules_and_batch_jsonl_facts` |
| `cli_unit` | Positive | `positive_cli_fsa_probe_and_step` |
| `cli_unit` | Positive | `positive_cli_conv_stdin_to_stdout_sorted` |
| `cli_unit` | Positive | `positive_and_negative_cli_conv_file_and_flags` |
| `cli_unit` | Negative / Guard | `negative_cli_serve_arg_and_missing_file_guards` |
| `cli_unit` | Positive | `strict_cli_jobs_and_tag_limit_guards` |
| `cli_unit` | Positive | `cli_progress_modes_and_ndjson_heartbeat` |
| `cli_unit` | Positive | `positive_cli_env_traceparent_persists_correlated_otel_span` |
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
| `mcp_unit` | Positive | `session_hub_run_ring_condvar_and_eviction` |
| `mcp_unit` | Positive | `positive_and_negative_mcp_explicit_env_file_fails_closed` |
| `mcp_unit` | Positive | `positive_mcp_tool_result_does_not_duplicate_full_json_payload` |
| `mcp_unit` | Positive | `positive_and_negative_mcp_canonical_tool_names_and_rbac` |
| `mcp_unit` | Positive | `positive_and_negative_mcp_standalone_sse_stream_priming_push_and_close` |
| `mcp_unit` | Positive | `positive_mcp_traceparent_propagation_via_meta` |
| `mcp_unit` | Positive | `positive_and_negative_mcp_http_traceparent_header_propagation` |
| `mcp_unit` | Positive | `positive_cross_transport_parity_lite_cli_and_http_mcp` |
| `mcp_unit` | Positive | `positive_mcp_stdio_pipe_propagates_meta_traceparent` |
| `mcp_unit` | Positive | `positive_and_negative_cli_auth_to_serve_http_provisioning` |
| `mcp_unit` | Positive | `positive_and_negative_http_loopback_origin_validation` |
| `conv_unit` | Positive | `positive_bpmn_roundtrip_and_cross_format_to_asl` |
| `conv_unit` | Positive | `positive_dmn_roundtrip_preserves_hit_order_priority` |
| `conv_unit` | Positive | `positive_cmmn_roundtrip_preserves_sentries_and_plan_items` |
| `conv_unit` | Positive | `positive_asl_roundtrip_preserves_choice_task_and_catch` |
| `conv_unit` | Positive | `positive_gha_roundtrip_preserves_steps_and_needs` |
| `conv_unit` | Negative / Guard | `negative_conv_malformed_inputs_and_unknown_formats` |
| `conv_unit` | Positive | `positive_conv_format_aliases_and_xml_edge_cases` |
| `conv_unit` | Positive | `positive_conv_aliases_cdata_and_asl_pass` |
| `conv_unit` | Edge / State / Scale | `edge_conv_fallbacks_for_asl_dmn_and_bpmn` |
| `fuzz_load` | Deterministic Fuzz | `fuzz_canon_parse_and_validate_never_panics` |
| `fuzz_load` | Deterministic Fuzz | `fuzz_conv_transduce_never_panics` |
| `fuzz_load` | Deterministic Fuzz | `fuzz_filters_and_dotenv_never_panic` |
| `fuzz_load` | Concurrency / Load | `load_bounded_http_limits_and_concurrent_cas_race` |
<!-- /unit-exert-core.md -->

## 5. Exported Rust API Contract (`doc-definitions-exert.md`)

<!-- doc-definitions-exert.md -->
| Symbol | Kind | Module | Description |
| :--- | :--- | :--- | :--- |
| `SmallBitSet` | `enum` | `src/bitset.rs` | Compact bitset with an inline `u64` fast path (`0..64`) spilling to a boxed word slice for `>= 64`. |
| `NodeFlags` | `struct` | `src/bitset.rs` | Closed 1-byte VM execution flag bitmask stored on compiled canon nodes. |
| `TagAxisKind` | `enum` | `src/bitset.rs` | Structural cardinality of a tag key inferred from row value types across the canon. |
| `TagAxisMeta` | `struct` | `src/bitset.rs` | Discovered metadata for one tag key across a compiled canon. |
| `is_valid_tag_slug` | `fn` | `src/bitset.rs` | Returns `true` if `raw` matches the canonical lowercase tag slug `^[a-z][a-z0-9_-]*$`. |
| `TagInterner` | `struct` | `src/bitset.rs` | Interns `(tag_key, tag_value)` pairs into dense `SmallBitSet` bit indices and guards axis consistency. |
| `FilterOp` | `enum` | `src/bitset.rs` | Comparison operator for a `-F / --filter` predicate. |
| `FilterExpr` | `struct` | `src/bitset.rs` | Parsed filter expression (`speed=fast`, `stack=rust,web`, `speed!=slow`, `@kind=gate`, `@id=x04_*`, `@enabled=true`). |
| `glob_matches` | `fn` | `src/bitset.rs` | Simple wildcard matcher supporting `*`, `prefix*`, `*suffix`, or exact match. |
| `SourceDoc` | `struct` | `src/canon.rs` | One `.exert.jsonl` source buffer paired with its display filename and resolved base root. |
| `StateNode` | `struct` | `src/canon.rs` | Compiled optional explicit `state` circuit-breaker inside [`Canon`]. |
| `FactNode` | `struct` | `src/canon.rs` | Compiled `fact` entry inside [`Canon`]. |
| `ExecNode` | `struct` | `src/canon.rs` | Compiled `tool` or `gate` executable node inside [`Canon`]. |
| `EdgeNode` | `struct` | `src/canon.rs` | Compiled `edge` transition inside [`Canon`]. |
| `ActorNode` | `struct` | `src/canon.rs` | Compiled `actor` principal inside [`Canon`]. |
| `CompiledActorAcl` | `struct` | `src/canon.rs` | Precompiled per-actor permission bitset and wildcard fallback patterns. |
| `CompiledAclIndex` | `struct` | `src/canon.rs` | Precompiled O(1) bitset RBAC index over all active `acl` and `actor` records in a [`Canon`]. |
| `Canon` | `struct` | `src/canon.rs` | Immutable compiled rule & workflow canon parsed from one or more `.exert.jsonl` files. |
| `is_valid_record_id` | `fn` | `src/canon.rs` | Returns `true` if `raw` matches the canonical record ID `^[a-zA-Z][a-zA-Z0-9_-]{0,31}$`. |
| `stage_disabled_row` | `fn` | `src/canon.rs` | Validates a single JSONL row string, forces `"enabled": false`, and strips any `"on_disabled"` waiver for safe AI staging. |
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
| `extract_refs` | `fn` | `src/dag.rs` | Extracts root `$id` data references (excluding built-in `$root`) from `cmd`, `args`, `stdin`, and `env`. |
| `extract_deps` | `fn` | `src/dag.rs` | Extracts all DAG prerequisite IDs (data `$id` references unioned with ordering-only `needs`). |
| `validate_dag` | `fn` | `src/dag.rs` | Statically validates all declared executable nodes for unknown `$id`/`needs` refs and DAG cycles. Disabled nodes are permitted statically so toggles can be saved; enforcement happens at runtime. |
| `topo_waves` | `fn` | `src/dag.rs` | Resolves parallel-safe Kahn topological waves (dependencies first) for `targets`. Nodes with `DisabledReject` fail closed with `E_NODE_DISABLED`. Nodes with `DisabledPass` remain in the plan as waived leaves without pulling in their own upstream dependencies. |
| `topo_order` | `fn` | `src/dag.rs` | Resolves the flattened topological execution order (dependencies first) for `targets`. |
| `build_call` | `fn` | `src/dag.rs` | Resolves all whole-token `$id`, `...$id`, `stdin`, and `env` bindings on `node`, failing closed with `E_FACT_MISSING`. |
| `ValidationReport` | `struct` | `src/fsa.rs` | Static validation summary returned by [`Canon::validate`]. |
| `Session` | `struct` | `src/fsa.rs` | Pausable Sans-I/O execution session with per-step DP memoization, continuous dispatch, and `stage_total_ms` / `stage_ms` timings. |
| `WASM_ABI_VERSION` | `const` | `src/lib.rs` | Wire ABI version for `exert_call` (JSON Sans-I/O coroutine framing). |
| `BUILTIN_SCHEMA_V1` | `const` | `src/lib.rs` | Built-in Draft 2020-12 JSON Schema for `.exert.jsonl` v0.7 records. |
| `OnDisabled` | `enum` | `src/model.rs` | Policy applied when a demanded `gate` or `tool` has `"enabled": false`. |
| `NodeStatus` | `enum` | `src/model.rs` | Four-state resolution status for an executable node ID inside a compiled canon. |
| `TagValue` | `enum` | `src/model.rs` | Tag value encoding structural cardinality: scalar string = mutex category, array = composite set. |
| `TagMap` | `type` | `src/model.rs` | Row-level lowercase tag map (`{ "speed": "fast", "stack": ["rust", "web"] }`). |
| `Record` | `enum` | `src/model.rs` | Tagged `.exert.jsonl` record. |
| `Handler` | `enum` | `src/model.rs` | Resolved external handler specification for a `tool` or `gate` call. |
| `CallReq` | `struct` | `src/model.rs` | Outbound Sans-I/O call yielded by [`crate::Session::next_action`]. |
| `ExertError` | `struct` | `src/model.rs` | Structured diagnostic error entry inside [`Envelope::Errors`]. |
| `Envelope` | `enum` | `src/model.rs` | Exclusive `{ "data": ... }` XOR `{ "errors": [...] }` wire envelope. |
| `StepOut` | `enum` | `src/model.rs` | Step output yielded by the single-call Sans-I/O [`crate::Session::next_action`] coroutine. |
| `BatchOut` | `enum` | `src/model.rs` | Parallel wave output yielded by [`crate::Session::next_ready_batch`]. |
| `SpanKind` | `enum` | `src/otel/mod.rs` | OTel SpanKind enum values matching `opentelemetry.proto.trace.v1.Span.SpanKind`. |
| `StatusCode` | `enum` | `src/otel/mod.rs` | OTel StatusCode enum values matching `opentelemetry.proto.trace.v1.Status.StatusCode`. |
| `SeverityNumber` | `enum` | `src/otel/mod.rs` | OTel SeverityNumber values matching `opentelemetry.proto.logs.v1.SeverityNumber`. |
| `AttrVal` | `enum` | `src/otel/mod.rs` | Typed OpenTelemetry `AnyValue` attribute payload. |
| `KeyValue` | `struct` | `src/otel/mod.rs` | Key-value OpenTelemetry attribute. |
| `ResourceInfo` | `struct` | `src/otel/mod.rs` | OTLP `Resource` descriptor (`service.name`, `service.version`, extra resource attributes). |
| `InstrumentationScope` | `struct` | `src/otel/mod.rs` | OTLP `InstrumentationScope` descriptor. |
| `SpanData` | `struct` | `src/otel/mod.rs` | OTLP trace span record. |
| `LogData` | `struct` | `src/otel/mod.rs` | OTLP structured log record. |
| `MetricKind` | `enum` | `src/otel/mod.rs` | Metric aggregation kind (`Gauge` or monotonic cumulative `Sum`). |
| `MetricValue` | `enum` | `src/otel/mod.rs` | Metric datapoint numeric value (`asInt` vs. `asDouble`). |
| `MetricPoint` | `struct` | `src/otel/mod.rs` | OTLP metric datapoint record. |
| `OtelSignal` | `enum` | `src/otel/mod.rs` | Unified signal enum used for streaming and local NDJSON persistence. |
| `format_trace_id` | `fn` | `src/otel/mod.rs` | Formats two 64-bit integers as a 32-char lowercase hex OTel TraceId (non-zero fallback). |
| `format_span_id` | `fn` | `src/otel/mod.rs` | Formats a 64-bit integer as a 16-char lowercase hex OTel SpanId (non-zero fallback). |
| `TraceContext` | `struct` | `src/otel/mod.rs` | Parsed W3C Trace Context (`traceparent`) header fields. |
| `parse_traceparent` | `fn` | `src/otel/mod.rs` | Parses a W3C `traceparent` value (`00-<32hex>-<16hex>-<2hex>`), rejecting invalid or all-zero IDs. |
| `format_traceparent` | `fn` | `src/otel/mod.rs` | Formats a W3C `traceparent` version-00 header value (`00-<trace_id>-<span_id>-<flags>`). |
| `encode_traces_json` | `fn` | `src/otel/otlp.rs` | Encodes `spans` into an OTLP/HTTP JSON `ExportTraceServiceRequest` payload (`/v1/traces`). |
| `RingStats` | `struct` | `src/otel/ring.rs` | Cumulative and live buffer counts for [`OtelRing`]. |
| `OtelRing` | `struct` | `src/otel/ring.rs` | Bounded Sans-I/O ring buffer for spans, logs, and metrics (`#![no_std]` + `alloc`). |
| `NeighborLink` | `struct` | `src/query.rs` | One directed 1-hop neighbor link returned by [`neighbors_of`]. |
| `NeighborGraph` | `struct` | `src/query.rs` | Bidirectional 1-hop DAG/FSA adjacency snapshot for one node or state ID. |
| `QueryOpts` | `struct` | `src/query.rs` | Structured query options for [`query_canon`]. |
| `neighbors_of` | `fn` | `src/query.rs` | Computes the 1-hop bidirectional DAG/FSA/RBAC neighborhood of `target_id`. |
| `query_canon` | `fn` | `src/query.rs` | Searches `canon` records using keyword terms, kind filters, bitset tag filters, and optional 1-hop neighbors. |
| `read_node_resource` | `fn` | `src/query.rs` | Returns a rich single-node summary (`loc`, `record`, `deps`, `needs`, `neighbors`) for `exert://node/{id}`. |
| `acl_matches` | `fn` | `src/rbac.rs` | Returns `true` if `action` (e.g. `"admin:save"`, `"mcp:call:x03_size"`, `"step:pending:approve"`) matches any pattern in `allow`. |
| `actor_allows` | `fn` | `src/rbac.rs` | Checks whether `actor_id` is permitted to perform `action` via `canon`'s precompiled O(1) bitset ACL index. |
| `actor_allows_tool` | `fn` | `src/rbac.rs` | Checks whether `actor_id` is permitted to invoke MCP tool `tool_id` (`mcp:call:<tool_id>`). |
| `actor_allows_probe` | `fn` | `src/rbac.rs` | Checks whether `actor_id` is permitted to probe outgoing transitions from `state` (`probe:<state>`). |
| `actor_allows_step` | `fn` | `src/rbac.rs` | Checks whether `actor_id` is permitted to fire FSA transition `(state, event)` (`step:<state>:<event>`). |
| `exec_call_cancellable` | `fn` | `src/runner.rs` | Executes a single [`CallReq`] subprocess with optional cooperative cancellation. |
| `exec_call` | `fn` | `src/runner.rs` | Executes a single [`CallReq`] subprocess. |
| `run_session` | `fn` | `src/runner.rs` | Drives a Sans-I/O [`Session`] sequentially via local subprocesses. |
| `MAX_JOBS` | `const` | `src/runner.rs` | Maximum explicit worker threads allowed across CLI, HTTP, and MCP (`0` auto-sizes within `1..=MAX_JOBS`). |
| `resolve_jobs` | `fn` | `src/runner.rs` | Validates and resolves `jobs` (`0` = host CPU cores capped to `MAX_JOBS`, `1..=MAX_JOBS` = explicit, `> MAX_JOBS` = error). |
| `parse_tag_limit_arg` | `fn` | `src/runner.rs` | Parses a CLI `--limit <key>=<value>:<N>` override (`N` in `1..=MAX_JOBS`). |
| `ActiveNode` | `struct` | `src/runner.rs` | Active running node snapshot emitted in lifecycle and heartbeat events. |
| `RunEvent` | `enum` | `src/runner.rs` | Real-time lifecycle event emitted by [`run_session_observed`] and [`run_session_traced_observed`]. |
| `format_active_nodes` | `fn` | `src/runner.rs` | Formats active nodes as a compact comma-separated status string (`x04_fuzz 12.0s, x04_cov 3.1s`). |
| `run_session_jobs` | `fn` | `src/runner.rs` | Drives a Sans-I/O [`Session`] honoring `meta.tag_limits`. |
| `run_session_observed` | `fn` | `src/runner.rs` | Drives a Sans-I/O [`Session`] with continuous `Check` dispatch, `tag_limits`, and a live [`RunEvent`] observer. |
| `run_session_traced` | `fn` | `src/runner.rs` | Drives a Sans-I/O [`Session`] honoring `meta.tag_limits` and emits live per-node OTel telemetry. |
| `run_session_traced_observed` | `fn` | `src/runner.rs` | Drives a Sans-I/O [`Session`] with continuous `Check` dispatch, `tag_limits`, live OTel emission, and a [`RunEvent`] observer. |
| `run_session_traced_with_parent` | `fn` | `src/runner.rs` | Drives a Sans-I/O [`Session`] with continuous `Check` dispatch, `tag_limits`, live OTel emission correlated to an optional W3C parent trace, and a [`RunEvent`] observer. |
| `OPENAPI_ADMIN_JSON` | `const` | `src/serve/admin_api.rs` | Embedded single-truth OpenAPI 3.1.0 specification for `/admin/*`. |
| `ApiResp` | `struct` | `src/serve/admin_api.rs` | Simple HTTP response returned by Admin API handlers. |
| `load_admin_html` | `fn` | `src/serve/admin_api.rs` | Loads `target/.cache/exert/bundle/admin.min.html` (or fallback HTML if unbuilt). |
| `query_param` | `fn` | `src/serve/admin_api.rs` | Parses a single query parameter from a raw query string (`a=1&b=2`). |
| `handle_admin_request` | `fn` | `src/serve/admin_api.rs` | Dispatches non-streaming `/admin/*` HTTP routes. |
| `constant_time_eq` | `fn` | `src/serve/auth.rs` | Constant-time byte slice equality. |
| `now_unix_secs` | `fn` | `src/serve/auth.rs` | Returns current Unix timestamp in seconds. |
| `to_hex` | `fn` | `src/serve/auth.rs` | Encodes raw bytes as lowercase hex. |
| `from_hex` | `fn` | `src/serve/auth.rs` | Decodes an even-length hex string into raw bytes. |
| `generate_session_key` | `fn` | `src/serve/auth.rs` | Generates a random 32-byte key from the OS CSPRNG. |
| `parse_session_key_hex` | `fn` | `src/serve/auth.rs` | Parses a 64-hex-char session key into `[u8; 32]`. |
| `sha256_hex` | `fn` | `src/serve/auth.rs` | Computes lowercase hex SHA-256 digest of `input`. |
| `hash_password` | `fn` | `src/serve/auth.rs` | Hashes a plaintext password using Argon2id PHC format. |
| `verify_password` | `fn` | `src/serve/auth.rs` | Verifies a plaintext password against a stored Argon2id PHC string. |
| `generate_agent_token` | `fn` | `src/serve/auth.rs` | Generates a fresh agent bearer token (`exert_tok_<64hex>`) and its SHA-256 hex digest. |
| `verify_token` | `fn` | `src/serve/auth.rs` | Constant-time verification of a bearer token against its stored 64-hex-char SHA-256 digest. |
| `sign_session` | `fn` | `src/serve/auth.rs` | Signs an HMAC-SHA256 session token (`<actor>.<exp_unix>.<sig_hex>`). |
| `verify_session` | `fn` | `src/serve/auth.rs` | Verifies an HMAC-SHA256 session token and expiry, returning the authenticated `actor_id`. |
| `is_valid_env_key` | `fn` | `src/serve/env_store.rs` | Validates an uppercase POSIX environment variable identifier (`^[A-Z_][A-Z0-9_]*$`). |
| `parse_dotenv` | `fn` | `src/serve/env_store.rs` | Parses a strict `KEY=VALUE` dotenv buffer, rejecting malformed lines or lowercase keys. |
| `upsert_env_file` | `fn` | `src/serve/env_store.rs` | Inserts or updates `key=val` in `path`, creating parent dirs and enforcing Unix `0600` permissions. |
| `EnvStore` | `struct` | `src/serve/env_store.rs` | Loaded secret map verified against a [`Canon`]'s active `actor` and `meta.session_env` bindings. |
| `bind_http_listener` | `fn` | `src/serve/http.rs` | Binds a loopback-only HTTP listener on `127.0.0.1:<port>` (defaults to `7437`). |
| `serve_http_loop` | `fn` | `src/serve/http.rs` | Runs the bounded HTTP accept loop, rejecting connection floods with `503 Service Unavailable`. |
| `RpcOutcome` | `struct` | `src/serve/mcp_rpc.rs` | Result of dispatching one JSON-RPC message (optional reply + zero or more server notifications). |
| `req_id_key` | `fn` | `src/serve/mcp_rpc.rs` | Converts a JSON-RPC `id` (number or string) into a canonical lookup key. |
| `dispatch_rpc` | `fn` | `src/serve/mcp_rpc.rs` | Dispatches an incoming MCP JSON-RPC message without actor context (stdio or unauthenticated loopback). |
| `dispatch_rpc_as` | `fn` | `src/serve/mcp_rpc.rs` | Dispatches an incoming MCP JSON-RPC message scoped to authenticated `actor`. |
| `dispatch_rpc_stream` | `fn` | `src/serve/mcp_rpc.rs` | Dispatches an incoming MCP JSON-RPC message while streaming progress/heartbeat notifications live to `emit`. |
| `list_tools_for_actor` | `fn` | `src/serve/mcp_tools.rs` | Lists all built-in, canon `tool`, and allowlisted upstream MCP tools permitted for `actor`. |
| `call_tool_for_actor` | `fn` | `src/serve/mcp_tools.rs` | Executes an MCP `tools/call` invocation, collecting notifications into the returned `Vec`. |
| `call_tool_for_actor_stream` | `fn` | `src/serve/mcp_tools.rs` | Executes an MCP `tools/call` invocation, streaming progress and heartbeat notifications live to `emit`. |
| `allow_matches` | `fn` | `src/serve/mcp_upstream.rs` | Returns `true` if `tool_name` matches any allowlist pattern (`*`, exact, or `prefix*`). |
| `UpstreamPool` | `struct` | `src/serve/mcp_upstream.rs` | Pool of active stdio MCP upstream servers declared in a [`Canon`]. |
| `ServeConfig` | `struct` | `src/serve/mod.rs` | Runtime configuration for `exert serve`. |
| `run_serve` | `fn` | `src/serve/mod.rs` | Starts the configured `exert serve` transports. |
| `env_file_exists` | `fn` | `src/serve/mod.rs` | Returns `true` if `path` exists as a file on disk. |
| `format_auth_envelope` | `fn` | `src/serve/mod.rs` | Formats a `run_auth_cli` result into a JSON `{ data }` XOR `{ errors }` line and boolean success flag. |
| `run_auth_cli` | `fn` | `src/serve/mod.rs` | Executes `exert auth <session\|passwd\|token>` credential provisioning into `0600` `.exert.env`. |
| `LogLevel` | `enum` | `src/serve/session.rs` | RFC 5424 / MCP logging severity levels. |
| `SessionHub` | `struct` | `src/serve/session.rs` | Thread-safe server state shared across stdio, HTTP, MCP, and Admin Workbench handlers. |
| `serve_stdio_loop` | `fn` | `src/serve/stdio.rs` | Runs the blocking MCP JSON-RPC loop over `stdin` -> `stdout`. |
| `OP_ABI_VERSION` | `const` | `src/unsafe_ffi.rs` | Returns `{ "data": { "abi": WASM_ABI_VERSION, "version": "..." } }`. |
| `OP_LOAD` | `const` | `src/unsafe_ffi.rs` | Loads raw `.exert.jsonl` UTF-8 text into the active session store. |
| `OP_VALIDATE` | `const` | `src/unsafe_ffi.rs` | Runs static DAG/FSA validation on the loaded canon. |
| `OP_CHECK` | `const` | `src/unsafe_ffi.rs` | Starts a `Session::check_filtered` coroutine (`{ targets?, filters?, facts? }`). |
| `OP_PROBE` | `const` | `src/unsafe_ffi.rs` | Starts a `Session::probe` coroutine (`{ state, event?, facts? }`). |
| `OP_STEP` | `const` | `src/unsafe_ffi.rs` | Starts a `Session::step` coroutine (`{ state, event, facts?, dry_run? }`). |
| `OP_RESUME` | `const` | `src/unsafe_ffi.rs` | Feeds `{ id, envelope, elapsed_ms? }` back into the active coroutine and advances. |
| `OP_CLEAR` | `const` | `src/unsafe_ffi.rs` | Resets the loaded canon and active coroutine state. |
| `alloc` | `extern fn` | `src/unsafe_ffi.rs` | Allocates `len` bytes in guest linear memory for FFI/WASM hosts. |
| `dealloc` | `extern fn` | `src/unsafe_ffi.rs` | Releases `len` bytes previously allocated by [`alloc()`] or returned by [`exert_call`]. `ptr` must have been returned by [`alloc()`] or [`exert_call`] with the exact same `len`. |
| `exert_call` | `extern fn` | `src/unsafe_ffi.rs` | 32-bit WASM dispatcher packing `(ptr << 32) \| len` into a single `u64` return value. `ptr` must point to `len` readable bytes allocated in guest linear memory (or be null when `len == 0`). |
<!-- /doc-definitions-exert.md -->
