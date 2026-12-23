# `exert` Release Profiles, Budgets & Verification Checklist

**Scope:** Single-crate Cargo feature profiles, hard artifact budgets (`cfg_budgets`), per-profile limitations, and the manual draft-verified release pipeline.

---

## 1. Release Profile Matrix & Hard Limitations

From one single-crate codebase, `exert` builds **four distinct artifact profiles**. Downstream consumers select exact Cargo features and pay zero bytes for unused transports or UI assets.

| Profile | Cargo Target / Features | Hard Budgets (`cfg_budgets` / `X01`–`X04`) | Primary Use Case | Hard Limitations |
| :--- | :--- | :--- | :--- | :--- |
| **1. `#![no_std]` Core Crate** (`crates.io`) | `--no-default-features --features lite,rbac,query` (or `otel-core` standalone) | `lite <= 2` deps (`serde`, `serde_json`); `otel-core = 0` deps; `>= 90%` core cov; `x02_sans_io_purity` clean. | Embedded in Rust orchestrators, proxies, and offline CI policy test suites (`~40k steps/s`). | **No I/O:** Cannot read `.exert.jsonl`/`.exert.env` from disk, spawn `cmd` subprocesses, read system clocks, or serve HTTP/MCP. All predicates delegate to host `op` callbacks. |
| **2. WASM Coroutine Module** (`exert.wasm`) | `wasm32-unknown-unknown` (`--no-default-features --features ffi`, explicit `cdylib` build flag) | `wasm_bytes <= 450,000 B` (`x03_size`; `v0.7.0`: `398,440 B`). | Edge runtimes (Cloudflare Workers), browser Web Workers, polyglot hosts (`wazero`, Node/TS) via `exert_call` coroutine ABI. | **No subprocess execution** (`cmd` disabled); **no TCP/HTTP/SSE server**; **no ambient filesystem/clock/entropy**; single-threaded linear memory; JSON marshaling overhead dominates tight hot loops. |
| **3. Air-Gapped CI Binary** (`v0.8.0` target) | Static `x86_64-unknown-linux-musl` (`--no-default-features --features cli`) | `cli_bytes <= 2,000,000 B`; zero glibc, network, Node, or browser runtime deps. | Air-gapped CI runners, distroless/scratch containers, git `pre-commit` / `pre-push` hooks. | **No `exert serve` daemon** (no `/mcp`, no `/admin`, no SSE); **no OTLP HTTP push**; **no multi-actor Bearer gateway**; gate target toolchains (e.g., `cargo`, `node`, `pytest`) must exist in the CI image. |
| **4. Default Full-Features Binary** | Default features (`std`, `cmd`, `cli`, `mcp`, `conv`, `otel`) for `linux-gnu`, `apple-darwin`, `windows-msvc` | `cli_bytes <= 2,000,000 B` (`v0.7.0`: `1,408,760 B`); sibling `admin.min.html <= 262,144 B` (`v0.7.0`: `244,926 B`, zero CDN, `lmnop@0.6.1`). | Developer workstations (`agy`, Cursor, Codex) and loopback sidecars with `/mcp`, `/admin`, and OTLP tee. | **Loopback / single-operator trust boundary only** (`127.0.0.1:7437`, no built-in TLS termination or multi-node HA); **ephemeral in-memory SSE replay ring (`256` events)** lost on restart; sibling `admin.min.html` required beside binary (or via `EXERT_UI_FILE`) unless built with an optional embed flag. |

### Single-Crate WASM `cdylib` Hygiene Rule
Do **not** add `cdylib` unconditionally to `[lib] crate-type` in `Cargo.toml`, as it breaks static `musl` builds and emits unwanted shared libraries on native targets. Build `exert.wasm` with an explicit `cdylib` override inside `x03_size` and release packaging scripts.

---

## 2. Mandatory Pre-Release Verification Bar

Every tagged release (`vX.Y.Z`) must pass all checks on a clean git tree. Automated `CHANGELOG.md` generation is intentionally disabled; release notes are authored once on the GitHub Draft Release (`*-*` pre-releases are flagged `--prerelease` and skipped for `crates.io` publish).

### 2.1 Feature Matrix & Cross-Transport Parity
* Verify clean builds across all feature surfaces (`otel-core`, `lite,rbac,query`, `ffi` on `wasm32-unknown-unknown`, `cli` on static `linux-musl`, and default full features).
* Run `tests/otel-parity` and verify identical `(verdict, code, id, canon_sha)` outcomes across in-process `lite`, `exert.wasm`, and loopback `POST /mcp` (including W3C `traceparent` preservation once `v0.8.0` lands).

### 2.2 Fast & Slow Gates (`.exert.jsonl`)
* **8/8 Fast Gates (`exert -F speed=fast -j 4`, serialized via `meta.tag_limits` `{"cpu=heavy":1,"stack=web":1}`):**
  * `x01_deps_and_unsafe` — `lite <= 2` deps, `otel-core = 0` deps, `unsafe` quarantined to `src/unsafe_*.rs`
  * `x02_sans_io_purity` — zero `std::{fs,net,process,env}` in pure Sans-I/O modules
  * `x04_unit_and_bench` — Rust unit, negative, fuzz, concurrency load, and core benchmarks
  * `x04_web_unit_bench` — Admin UI unit, fuzz, and `< 16 ms` frame-budget benchmarks
  * `x05_fmt_clippy_doc` — LF endings, `cargo fmt --check`, `clippy -D warnings`, `rustdoc -D warnings`
  * `x05_web_lint_tsc` — Biome `--error-on-warnings` and `tsc --strict`
  * `x07_clean_root` — zero root clutter, retired files, or blank lines in `.exert.jsonl`
  * `x08_living_docs` — living-doc marker parity (`README.md`, `QUALITY.md`) and OpenAPI 3.1.0 contract (`schemas/openapi.admin.json`)
* **3/3 Slow Gates + Actions Audit:**
  * `x03_size` (`make size`) — enforces `cli <= 2,000,000 B`, `wasm <= 450,000 B`, `admin.min.html <= 262,144 B`
  * `x04_cov` (`make cov`) — enforces `>= 90%` core and `>= 85%` total line & function coverage
  * `x04_web_cdp` — fail-closed headless Chromium CDP workbench suite (`0` console/page errors)
  * `X06` (`make actions`) — external GitHub Actions pinned to 40-char commit SHAs

---

## 3. Packaging & Manual Draft-Verified Release Steps

1. **Sync Living Docs:** Run `make sync` and verify zero uncommitted drift (`git status -sb` clean).
2. **Stage Release Assets (GitHub Draft Release):**
   * `exert-x86_64-unknown-linux-gnu` (full release CLI)
   * `exert-x86_64-unknown-linux-musl` (`v0.8.0` static air-gapped CI binary, `--no-default-features --features cli`)
   * `exert-aarch64-apple-darwin` (Apple Silicon full release CLI)
   * `exert-x86_64-pc-windows-msvc.exe` (Windows full release CLI)
   * `exert.wasm` (`wasm32-unknown-unknown`, `ffi`)
   * `admin.min.html` (`web/admin/` + `lmnop@0.6.1`)
   * `SHA256SUMS` (SHA-256 checksum manifest covering all assets)
3. **Post-Package Smoke Test (Downloaded Artifacts):**
   * **Air-gapped CI binary (`musl`):** Confirm `ldd` reports `not a dynamic executable` and `exert -F speed=fast -j 4` passes `8/8` offline.
   * **Full binary + Admin UI:** Install `exert` and sibling `admin.min.html` into `~/.local/share/exert/`, launch `exert serve --http -p 7437 -f .exert.jsonl -f .exert.auth.jsonl --env-file .exert.env`, and confirm:
     * `GET /admin` returns `200`,
     * unauthenticated `POST /mcp` returns `401`,
     * live MCP client (`agy`) auto-runs read-only `exert_query` and enforces the approval gate on `exert_step`.
4. **Publish:** Publish to `crates.io` (`cargo publish --locked`, non-prerelease tags only) and manually publish the verified GitHub Draft Release.
