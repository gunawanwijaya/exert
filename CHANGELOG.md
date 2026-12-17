# Changelog

All notable changes to `exert` are documented in this file.
Cutting a `vX.Y.Z` git tag automatically publishes the matching `## [vX.Y.Z]` section to GitHub Releases.

## [v0.5.2] - 2026-12-17

### Single-File Admin UI Release Asset & `.exert.rs` Layout

- **Single-File `admin.min.html` Release Asset:** Piped `esbuild` output in memory to emit a single self-contained `target/.cache/exert/bundle/admin.min.html` (zero intermediate `.css`/`.js` files), attached it to GitHub Releases alongside `SHA256SUMS`, and aligned `src/serve/http.rs` and `web/admin/z_unit.test.mjs` to the unified bundle directory.
- **Root `.exert.rs` Automation Layout:** Moved `scripts/tool.rs` to `.exert.rs` (enforced by `X07`), fixed `Makefile`'s `web/icons.js` prerequisite, and added a fast `ui` subcommand.
- **Dynamic OpenAPI Version Sync:** `schemas/openapi.admin.json` now reads `info.version` directly from `Cargo.toml`.

**Full Changelog**: https://github.com/gunawanwijaya/exert/compare/v0.5.1...v0.5.2

---

## [v0.5.1] - 2026-12-16

### Documentation, Packaging & Public API Polish

- **Streamlined `README.md` for `crates.io` & `docs.rs`:** Moved the 100-row `doc-definitions-exert.md` symbol audit table out of `README.md` into `QUALITY.md`, replacing it with direct links to `docs.rs/exert` and runnable `examples/`, and fixed inline code formatting for `OTEL_EXPORTER_OTLP_ENDPOINT`.
- **Cleaner Public Rustdoc Surface:** Marked internal XML parser helpers, CLI formatting hooks, and test-only RPC helpers `#[doc(hidden)]` so `docs.rs` highlights public library entrypoints.
- **Root-Anchored Cargo Package Includes:** Anchored `include` globs in `Cargo.toml` (`/src/**`, `/schemas/**`, `/Cargo.toml`, `/LICENSE`, `/README.md`) so nested `web/node_modules` docs are never matched during `cargo publish --locked`.

**Full Changelog**: https://github.com/gunawanwijaya/exert/compare/v0.5.0...v0.5.1

---

## [v0.5.0] - 2026-12-16

### exert v0.5.0 — Single-Crate Sans-I/O Engine, OTLP Telemetry Tee & Admin Workbench

`v0.5.0` consolidates the dual-crate workspace (`exert` + `exert-mcp`) into a single `#![no_std]`-capable Rust crate powered by a deterministic DAG rule engine, two-phase FSA orchestrator, workflow transducers, and a zero-dependency MCP gateway.

#### Highlights

- **Single-Crate Sans-I/O Core (`lite`):**
  - Pure `#![no_std]` + `alloc` engine depending only on `serde` + `serde_json`.
  - Replaces built-in regex/CSV DSLs with external `cmd` subprocesses and host `op` coroutines (`Session::check`, `probe`, `step`, `next_action`, `resume`) returning strict `{ "data": ... }` XOR `{ "errors": [...] }` envelopes.
  - Folder & monorepo native (`-f rules/`) with per-file `meta.root` resolution and deterministic `file:line` duplicate-ID guards unless `"override": true` is explicit.
- **Quarantined `wasm32` & C ABI (`ffi`):**
  - All `unsafe` code isolated to `src/unsafe_ffi.rs` (`#![forbid(unsafe_code)]` everywhere else).
  - Packed `(ptr << 32) | len` `exert_call` linear-memory coroutine ABI (`WASM_ABI_VERSION = 2`) under a 268.5 KB raw (`92.4 KB` gzip) WASM footprint.
- **Zero-Dep Workflow Transducers (`conv`):**
  - Bidirectional `exert conv` import/export across **BPMN 2.0**, **DMN 1.3**, **CMMN 1.1**, **Amazon States Language (ASL)**, and **GitHub Actions (GHA)**.
- **Authenticated MCP Server & Admin API (`mcp`):**
  - Streamable HTTP (`POST/GET/DELETE /mcp`), sequential `--stdio` JSON-RPC 2.0 loop, and persistent stdio `upstream` proxy pool.
  - Built-in RBAC (`acl` + `actor` records), Argon2id human password KDF, constant-time SHA-256 agent bearer tokens, signed `HttpOnly` session cookies, and OpenAPI 3.1 contract sync (`schemas/openapi.admin.json` + `web/api.d.ts`).
- **Zero-Dep OTLP Telemetry Tee (`telemetry`):**
  - Always-on bounded in-memory ring buffer (`/admin/sse` + `/admin/telemetry/buffer`) fanned out to a background OTLP/HTTP JSON exporter (`OTEL_EXPORTER_OTLP_ENDPOINT`) for traces, logs, and metrics.
- **Optional Admin Workbench Addon (`web/admin`):**
  - Single-file `admin.min.html` (`247.3 KB` raw / `81.5 KB` gzip, loaded via `./admin.min.html` or `EXERT_UI_FILE`) built on `lmnop` (`lay` + `davis`).
  - Live 60-second sliding-window telemetry sparklines with dashed idle-signal indicators, Sugiyama left-to-right FSA graph layout, LCS inline diff editor, FSA Probe/Step runner, Agent Simulator, and `localStorage` layout/tab/explorer persistence.
- **Runnable Examples (`examples/`):**
  - End-to-end examples for `cli-fsa`, `rust-lib` (in-process `lite` coroutine), `wasm-node` (`exert.wasm` host), and `mcp-serve`.

#### Artifacts & Checksums

| Artifact | Target / Description |
| :--- | :--- |
| `exert-x86_64-unknown-linux-gnu` | Linux x86_64 CLI + MCP server binary |
| `exert-aarch64-apple-darwin` | macOS Apple Silicon CLI + MCP server binary |
| `exert-x86_64-pc-windows-msvc.exe` | Windows x86_64 CLI + MCP server binary |
| `exert.wasm` | `wasm32-unknown-unknown` Sans-I/O `ffi` module |
| `SHA256SUMS` | SHA-256 checksums for all release artifacts |

**Full Changelog**: https://github.com/gunawanwijaya/exert/compare/v0.4.0...v0.5.0

---

## [v0.4.0] - 2026-12-09

### exert v0.4.0 — Workspace Rename, Two-Crate Split, 32/32 MCP Conformance & Graph/Vec Core

`v0.4.0` renames the workspace to `exert` (`exert` + `exert-mcp`), splits the streaming `#![no_std]` core from the full-duplex MCP gateway and web workbench, and ships 32/32 MCP conformance alongside headless CDP integration tests.

#### Highlights

- **Workspace Migration & Two-Crate Architecture (`exert` + `exert-mcp`):**
  - Renamed and migrated the repository to `exert` with isolated per-crate quality gates (`.exert.csv` + `.exert-mcp.jsonl`), flat module layout, and `crates.io` workspace path versioning.
  - Built `#![no_std]` MCU targets cleanly as `rlib` without forcing global allocator or panic-handler definitions.
- **Graph + Sparse-Vector Core & WASM ABI v1 (`exert`):**
  - Introduced `MemStore` graph/FSA core, sparse integer vector indexing, WASM ABI v1 exports, and multi-language custom `op` examples.
- **32/32 MCP Conformance & Workbench Polish (`exert-mcp`):**
  - Isolated conformance traits with 32/32 MCP protocol verification, chunked SSE + `Last-Event-ID` replay, and built-in `exert_dry_run` simulation.
  - Upgraded the classless web workbench with inline row editing, dry-run diff previews, Agent Simulator syntax highlighting, and hardened headless Chrome CDP lifecycle tests.
- **CI, Coverage & Release Hardening:**
  - Added `release-fast` local/CI profile split, parallel `exert-mcp` CI jobs, `cargo-llvm-cov` coverage gates, Biome linting, dependency freshness checks (`serde` `1.0.230`), and multi-target release verification.

**Full Changelog**: https://github.com/gunawanwijaya/exert/compare/v0.3.0...v0.4.0

---

## [v0.3.0]

### Zero-Dep Core Split & 32/32 MCP Conformance

- **Dual-Crate Split:** Separated the zero-dependency `edict` core and `wasm-abi` from `edict-mcp`.
- **Modular Submodules & Web UI:** Refactored into `< 300 LOC` submodules with a bundled web UI and 32/32 MCP conformance checks.
- **CI & Cold-Runner Hardening:** Restored tool cache download recipes in `Makefile` for cold CI runners, formatted the workspace with `cargo fmt`, and removed duplicate legacy v0.2 steps from `ci.yml`.

**Full Changelog**: https://github.com/gunawanwijaya/exert/compare/v0.2.0...v0.3.0

---

## [v0.2.0]

### Stateful MCP Upstreams & High-Coverage Workbench

- **Stateful MCP Upstreams:** Added persistent upstream MCP integration alongside the interactive workbench.
- **Coverage Milestone:** Reached 95.10% test coverage across the `edict` v0.2.0 release.

**Full Changelog**: https://github.com/gunawanwijaya/exert/compare/v0.1.0...v0.2.0

---

## [v0.1.0]

### Initial Bootstrap — Rule Engine, MCP Workbench & Observability

- **Core Bootstrap:** Initial `edict` v0 binary, JSON schema, `Makefile`, OpenTelemetry instrumentation, and unit/E2E test suites.
- **MCP Workbench & Canon Staging:** Modular `< 200 LOC` MCP workbench with canon staging, NDJSON lifecycle, and dotdir law scanning.
- **Observability & Load Testing:** Added Web RUM, k6 load test suite, 5-panel LGTM dashboard, and SHA-pinned self-testing GitHub Actions workflows.

**Full Changelog**: https://github.com/gunawanwijaya/exert/commits/v0.1.0
