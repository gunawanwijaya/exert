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
| `exert` (release CLI) | **`1,182,872 B`** | `564,061 B` | `<= 2,000,000 B` |
| `exert.wasm` (`wasm32` `ffi`) | **`268,528 B`** | `92,402 B` | `<= 350,000 B` |
| `admin.min.html` (`web/` + `lmnop`) | **`247,305 B`** | `81,541 B` | `<= 524,288 B` |
<!-- /bench-size.md -->

## 3. Core Benchmarks (`bench-exert-core.md`)

<!-- bench-exert-core.md -->
| Workload | Throughput | Elapsed | Detail |
| :--- | ---: | ---: | :--- |
| 1. Parse + Kahn validate (401 nodes x 50) | `222 runs/s` | `225.06 ms` | `fp=e8167369` |
| 2. Two-phase FSA step (2000 transitions) | `72,082 steps/s` | `27.75 ms` | `gates+effects=2` |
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
