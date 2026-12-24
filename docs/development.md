# Development & Release Guide

Maintainer guide covering repository anatomy, local prerequisites, inner-loop verification, architecture guardrails, and the mandatory pre-release checklist for `exert v0.8.0`.

---

## 1. Repository Layout

| Path | Role |
| :--- | :--- |
| `src/` | Single-crate Rust implementation (`bitset`, `canon`, `dag`, `fsa`, `model`, `rbac`, `query`, `conv`, `otel`, `unsafe_ffi`, `runner`, `serve`, `main`) |
| `web/admin/` | Zero-CDN `lmnop@0.6.1` Admin Workbench (`src/`, `tests/`, Biome + strict TypeScript check, bundled to `admin.min.html`) |
| `schemas/` | Authoritative JSON Schema (`exert.v1.json`) and Admin OpenAPI 3.1.0 contract (`openapi.admin.json`) |
| `tests/` | Rust unit, CLI, MCP/HTTP/auth, conversion, fuzz/load, core benchmark, and `tests/otel-parity/` (official `opentelemetry-proto` wire parity) |
| `examples/` | Runnable, CI-gated integration fixtures (`cli-fsa`, `rust-lib`, `wasm-node`, `mcp-serve`) |
| `.exert/` & `.exert.jsonl` | Self-hosted verification DAG and Rust automation tool (`target/.cache/exert/bin/tool`) |
| `QUALITY.md` | Auto-synced verification ledger (coverage, artifact sizes, benchmarks, test matrix, public API definitions) |

---

## 2. Prerequisites

- **Rust toolchain** (Edition 2024) with targets:
  ```sh
  rustup target add wasm32-unknown-unknown x86_64-unknown-linux-musl thumbv6m-none-eabi
  ```
- **Coverage tool:** `cargo install cargo-llvm-cov` (plus `rustup component add llvm-tools-preview`)
- **Node.js** (for `web/admin` Biome/tsc/unit/bench/CDP and `examples/wasm-node`) + **Chromium/Chrome** on `PATH` for headless CDP verification.

---

## 3. Daily Verification Loop

Run from the repository root:

```sh
# Fast parallel verification ladder (X01..X08: deps, purity, unit/bench, fmt/clippy/doc, web lint/tsc/test, clean root, living docs)
make check

# Build release CLI, exert.wasm, and admin.min.html and assert hard byte budgets (X03)
make size

# Run cargo llvm-cov and assert >= 90% core line / >= 85% total line & function floors (X04)
make cov

# Sync auto-generated fragments into README.md and QUALITY.md (X08)
make sync

# Pack admin.min.html and launch local Admin Workbench + MCP server
make serve
```

### Extended Integration Checks

```sh
# Official opentelemetry-proto 1:1 wire-format parity
cargo test --manifest-path tests/otel-parity/Cargo.toml

# Fail-closed headless Chromium CDP test against release admin.min.html
EXERT_BIN=target/release/exert npm --prefix web run cdp

# All four outsider examples (including WASM parity and MCP HTTP smoke)
./examples/cli-fsa/run.sh ./target/release-fast/exert
cargo run --quiet --manifest-path examples/rust-lib/Cargo.toml
node examples/wasm-node/run.mjs
./examples/mcp-serve/run.sh ./target/release-fast/exert --smoke

# Air-gapped static musl CLI link + offline run
cargo build --release --locked --no-default-features --features cli --target x86_64-unknown-linux-musl
ldd target/x86_64-unknown-linux-musl/release/exert
./target/x86_64-unknown-linux-musl/release/exert -n
```

---

## 4. Architecture Guardrails (Enforced by `.exert.jsonl`)

- **X01 Dependency & `unsafe` Quarantine:** `lite` has `<= 2` transitive runtime dependencies (`serde`, `serde_json`); `otel-core` has `0` extra runtime dependencies; `unsafe` is strictly quarantined to the WASM/C FFI boundary (`src/unsafe_ffi.rs`).
- **X02 Sans-I/O Purity:** Pure core modules (`model`, `bitset`, `canon`, `dag`, `fsa`, `rbac`, `query`, `otel/ring`) must never import `std::fs`, `std::net`, `std::process`, or `std::env`.
- **X03 Hard Byte Budgets:** Release CLI `<= 2,000,000 B`, `exert.wasm <= 450,000 B`, `admin.min.html <= 262,144 B`.
- **X04 Coverage & Determinism:** `>= 90%` core lines, `>= 85%` total lines/functions, plus deterministic fuzzing and headless Chromium CDP (`0` console/page errors).
- **X07 Clean Root:** No untracked root clutter, retired scripts, or blank lines in `.exert.jsonl`.
- **X08 Living Docs:** All 7 fragment markers across `README.md` (`doc-badges.md`, `doc-features.md`) and `QUALITY.md` must match `target/.cache/exert/fragments/*` and `schemas/openapi.admin.json`. Run `make sync` whenever public symbols, tests, budgets, or coverage change.
- **Pinned GitHub Actions:** Run `make actions` to verify all `.github/workflows/*.yml` actions are pinned to full 40-char commit SHAs.

---

## 5. Mandatory Pre-Release & Manual Draft-Verified Release Checklist

Releases are **draft-verified by hand** before public publication (no automated `CHANGELOG.md` churn).

### Pre-Tag Bar (Must All Pass Locally on Clean `main`)

1. **Feature isolation compile matrix:**
   ```sh
   cargo check --no-default-features --features "otel-core" --target thumbv6m-none-eabi
   cargo check --no-default-features --features "lite,rbac,query,conv,otel-core" --target wasm32-unknown-unknown
   cargo check --no-default-features --features "cli" --target x86_64-unknown-linux-musl
   cargo check --all-features --tests
   ```
2. **Budgets, coverage, sync, fast ladder, OTel parity, examples, CDP, and `musl` link:** run every command in Section 3 above.
3. **Package & crate publish dry-run:**
   ```sh
   make actions
   cargo publish --dry-run --locked
   ```

### Tagging & Publishing

1. Ensure `git status` is clean, all version references match `vX.Y.Z`, and CI is green on `main`.
2. Push an annotated tag to trigger `.github/workflows/release.yml` (which creates a **draft** GitHub Release):
   ```sh
   git tag -a vX.Y.Z -m "exert vX.Y.Z"
   git push origin vX.Y.Z
   ```
3. Inspect the draft GitHub Release artifacts:
   - Platform binaries (`exert-x86_64-unknown-linux-gnu`, `exert-aarch64-apple-darwin`, `exert-x86_64-pc-windows-msvc.exe`) + self-contained `admin.min.html`
   - Air-gapped static CLI `exert-x86_64-unknown-linux-musl` (`--no-default-features --features cli`)
   - Standalone `exert.wasm` and `SHA256SUMS`
4. Verify release notes, publish the GitHub Release, and run `cargo publish --locked` when ready.
