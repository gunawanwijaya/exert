# Exert Use Cases: Mainstream to Niche

Practical architecture catalog showing how **`exert v0.8.0`** applies one deterministic DAG + two-phase FSA kernel (`{"data": ...}` XOR `{"errors": [...]}`) across everyday CI pipelines, AI agent guardrails, backend microservices, edge Workers, and `#![no_std]` embedded targets.

For step-by-step flag and API syntax, pair these patterns with [`docs/integration.md`](./integration.md), [`docs/provisioning.md`](./provisioning.md), and [`docs/law-engine.md`](./law-engine.md).

---

## Quick Selector Matrix

| # | Use Case | Tier | Surface / Cargo Profile | Key Primitives | Start Here |
| ---: | :--- | :--- | :--- | :--- | :--- |
| [01](#01-parallel-ci-and-monorepo-verification-ladders) | Parallel CI & Monorepo Verification Ladders | Tier 1 | CLI (`default` / `cli`) | Kahn `needs` waves, `-F`, `-j`, `--limit`, `on_disabled: "pass"` | [`.exert.jsonl`](../.exert.jsonl) |
| [02](#02-fast-git-hooks-and-pr-policy-gatekeepers) | Fast Git Hooks & PR Policy Gatekeepers | Tier 1 | CLI (`cli`) | `-n` (`0` subprocesses), exit `0`/`1`/`2`, `ExertError.hint` | [`docs/integration.md`](./integration.md) |
| [03](#03-two-phase-release-and-deployment-orchestration) | Two-Phase Release & Deployment Orchestration | Tier 1 | CLI / `lite` | FSA `edge` (`gates` -> `effects`), `--dry-run`, `fault_to`, `state` | [`examples/cli-fsa`](../examples/cli-fsa/README.md) |
| [04](#04-environment-layered-config-and-policy-overlays) | Environment-Layered Config & Policy Overlays | Tier 1 | `-f base.jsonl -f env.jsonl` | `"override": true`, `E_DUP_ID`, `E_OVERLAY_KIND` | [`docs/integration.md`](./integration.md) |
| [05](#05-least-privilege-ai-coding-agent-gateway) | Least-Privilege AI Coding Agent Gateway | Tier 1 | `exert serve` (`mcp`) | `SmallBitSet` RBAC, filtered `tools/list`, W3C `traceparent` | [`examples/mcp-serve`](../examples/mcp-serve/README.md) |
| [06](#06-zero-trust-mcp-upstream-proxy-and-audit-firewall) | Zero-Trust MCP Upstream Proxy & Audit Firewall | Tier 2 | `exert serve` (`mcp`) | `upstream` stdio pools, `0600` `.exert.env`, Argon2id / Bearer | [`docs/provisioning.md`](./provisioning.md) |
| [07](#07-human-in-the-loop-ai-rule-staging) | Human-in-the-Loop AI Rule Staging | Tier 2 | `mcp` + `/admin` | `exert_stage_rows`, Workbench LCS diff, CSRF + CAS `409` | [`docs/web-admin.md`](./web-admin.md) |
| [08](#08-air-gapped-and-scratch-container-compliance-runners) | Air-Gapped & `FROM scratch` Compliance Runners | Tier 2 | Static `linux-musl` (`cli`) | `~953 KB` static binary, zero `libc` or network stack | [`docs/provisioning.md`](./provisioning.md) |
| [09](#09-workflow-ir-conversion-and-static-graph-audit) | Workflow IR Conversion & Static Graph Audit | Tier 2 | `exert conv` (`conv`) | BPMN 2.0, DMN 1.3, CMMN 1.1, AWS ASL, GitHub Actions YAML | [`docs/exert.md`](./exert.md) |
| [10](#10-in-process-policy-kernel-for-rust-services) | In-Process Policy Kernel for Rust Services | Tier 2 | Rust crate (`lite,rbac`) | `#![no_std]` + `alloc`, `Session::next_action()` / `resume()` | [`examples/rust-lib`](../examples/rust-lib/README.md) |
| [11](#11-polyglot-edge-worker-and-browser-rule-parity) | Polyglot Edge, Worker & Browser Rule Parity | Tier 2 | `exert.wasm` (`ffi`) | Zero-import `wasm32` (`<= 450 KB`), ABI v2 `exert_call` | [`examples/wasm-node`](../examples/wasm-node/README.md) |
| [12](#12-zero-dependency-otel-ring-and-otlp-json-emitter) | Zero-Dependency OTel Ring & OTLP/JSON Emitter | Tier 3 | Rust crate (`otel-core`) | `0` extra deps, `#![no_std]` + `alloc`, `OtelRing`, OTLP JSON | [`docs/exert.md`](./exert.md) |
| [13](#13-living-architecture-adr-ledger-and-topology-governance) | Living Architecture, ADR Ledger & Topology Ops | Tier 3 | `mcp` + `admin.min.html` | `decision` rows, `exert_query` 1-hop graph, zero-CDN UI | [`docs/web-admin.md`](./web-admin.md) |
| [14](#14-stateless-case-management-kyb-and-triage-evaluators) | Stateless Case-Management, KYB & Triage Engines | Tier 3 | `lite` / `exert.wasm` | `Session::probe` legal-move masking + deterministic block codes | [`examples/rust-lib`](../examples/rust-lib/README.md) |
| [15](#15-deterministic-golden-trace-and-property-fuzz-harnesses) | Deterministic Golden-Trace & Fuzz Harnesses | Tier 3 | `lite` | Pure Sans-I/O coroutine (`~39k steps/s`), zero ambient I/O | [`QUALITY.md`](../QUALITY.md) |
| [16](#16-turn-based-game-and-simulation-ruleset-kernel) | Turn-Based Game & Simulation Ruleset Kernel | Tier 4 | `lite` / `wasm` / `mcp` | Phase FSM, `priority`, `probe` move masks, `fault_to`, overlays | [`docs/law-engine.md`](./law-engine.md) |
| [17](#17-bare-metal-mcu-and-rtos-telemetry-ring) | Bare-Metal MCU & RTOS Telemetry Ring | Tier 4 | `otel-core` (`thumbv6m`) | Cortex-M0+ `#![no_std]` + `alloc` telemetry encoding | [`docs/exert.md`](./exert.md) |
| [18](#18-industrial-kiosk-and-appliance-command-gatekeeper) | Industrial Kiosk & Appliance Command Gatekeeper | Tier 4 | Static `musl` / `lite` | Hardware/safety precondition gates before actuator commands | [`docs/provisioning.md`](./provisioning.md) |

---

## Tier 1: Mainstream Engineering and CI

### 01. Parallel CI and Monorepo Verification Ladders

- **Problem:** Shell-scripted `Makefile` and CI pipelines either serialize independent checks (wasting runner wall time) or run heavy browser/coverage jobs concurrently and OOM the machine.
- **Surface & Profile:** Native CLI (`exert`, `<= 2 MB`), continuous work-conserving `thread::scope` pool (`-j 0..=32`).
- **Pattern:** Tag gates by orthogonal axes (scalar mutex `"speed": "fast"` vs. array set `"stack": ["rust", "web"]`), cap resource-heavy tags via `meta.tag_limits` or `--limit`, and waive optional slow gates explicitly with `"enabled": false, "on_disabled": "pass"` (recorded transparently in `data.waived`).

```jsonl
{"$schema":"./schemas/exert.v1.json","kind":"meta","root":".","tag_limits":{"cpu=heavy":1}}
{"kind":"gate","id":"g_fmt","tags":{"speed":"fast","stack":["rust"]},"cmd":["cargo","fmt","--check"]}
{"kind":"gate","id":"g_unit","tags":{"speed":"fast","stack":["rust"],"cpu":"heavy"},"needs":["g_fmt"],"cmd":["cargo","test","--quiet"]}
{"kind":"gate","id":"g_cdp","tags":{"speed":"slow","stack":["web"],"cpu":"heavy"},"enabled":false,"on_disabled":"pass","cmd":["npm","--prefix","web","run","cdp"]}
```

```sh
exert -F speed=fast -j 4 --limit cpu=heavy:1 --progress ndjson
```

- **Boundary:** `exert` owns topological scheduling, concurrency semaphores, and wall vs. cumulative timing (`elapsed_ms` vs. `stage_total_ms`); your tools own compilation and testing.

### 02. Fast Git Hooks and PR Policy Gatekeepers

- **Problem:** Pre-commit and pre-push hooks break automation when tools mix human prose on `stdout`, silently ignore typos in config files, or spawn heavy subprocesses just to lint workflow definitions.
- **Surface & Profile:** CLI (`exert -n` for zero-subprocess static validation; `exert -F speed=fast` for fast pre-push verification).
- **Pattern:** Run `exert -n` first to catch schema errors, unknown fields (`E_UNKNOWN_FIELD` + remediation `hint`), DAG cycles, broken `$id` bindings, tag-axis type conflicts (`E_TAG_TYPE_CONFLICT`), and unknown concrete ACL targets (`E_ACL_UNKNOWN_TARGET`) in milliseconds before running fast gates.

```sh
#!/usr/bin/env sh
set -eu
exert -f .exert.jsonl -n >/dev/null
exert -f .exert.jsonl -F speed=fast -j 4
```

- **Boundary:** `exert` returns exit codes `0` (pass), `1` (rule/gate failure), or `2` (CLI/IO error) with one JSON envelope on `stdout`; `.git/hooks/*` owns git ref inspection.

### 03. Two-Phase Release and Deployment Orchestration

- **Problem:** Deployment scripts frequently fire irreversible side effects (publishing packages, flipping traffic, posting release webhooks) before verifying every precondition, or lack an explicit emergency freeze switch.
- **Surface & Profile:** CLI (`-s <state> -e <event> [--dry-run]`) or embedded `lite` library; see [`examples/cli-fsa`](../examples/cli-fsa/README.md).
- **Pattern:** Model transitions as `edge` records where **Phase-1 `gates`** must all return `{"data": ...}` before any **Phase-2 `effects`** run. Attach `fault_to` to route partial Phase-2 failures into a compensating state, and use explicit `state` rows (`"enabled": false`) as runtime circuit-breakers (`E_STATE_DISABLED`).

```jsonl
{"kind":"meta","root":".","initial":"staging"}
{"kind":"state","id":"prod_locked","enabled":false}
{"kind":"fact","id":"image_tag","default":"v1.4.2"}
{"kind":"gate","id":"g_smoke","cmd":["./scripts/smoke.sh","$image_tag"]}
{"kind":"gate","id":"g_budget","cmd":["./scripts/slo_check.sh","$image_tag"]}
{"kind":"tool","id":"t_promote","cmd":["./scripts/promote.sh","$image_tag"]}
{"kind":"edge","id":"e_ship","from":"staging","on":"promote","to":"live","fault_to":"rollback_needed","gates":["g_smoke","g_budget"],"effects":["t_promote"]}
{"kind":"edge","id":"e_freeze","from":"staging","on":"lock_deploy","to":"prod_locked","gates":[],"effects":[]}
```

```sh
# Preview Phase-1 gates only, then commit Phase-2 promotion
exert -f deploy.jsonl -s staging -e promote -d '{"image_tag":"v1.5.0"}' --dry-run
exert -f deploy.jsonl -s staging -e promote -d '{"image_tag":"v1.5.0"}'
```

- **Boundary:** `exert` enforces two-phase ordering and circuit-breakers for a single transition; durable multi-hour deploy sagas or retries belong in your CD controller.

### 04. Environment-Layered Config and Policy Overlays

- **Problem:** Copy-pasting workflow files across `dev`, `staging`, and `prod` causes silent policy drift, while implicit deep-merge YAML anchors hide accidental ID collisions.
- **Surface & Profile:** Any `exert` surface via repeatable `-f` (`exert -f base.jsonl -f prod.jsonl`) or `Canon::parse_sources`.
- **Pattern:** Duplicate IDs across files fail closed with `E_DUP_ID` unless the overlay record explicitly opts in with `"override": true`. Cross-kind replacement (for example overriding a `gate` ID with a `fact` or `tool`) fails closed with `E_OVERLAY_KIND`.

```sh
# base.jsonl: {"kind":"fact","id":"min_approvals","default":"1"}
# prod.jsonl: {"kind":"fact","id":"min_approvals","override":true,"default":"2"}
exert -f base.jsonl -f prod.jsonl -n
```

- **Boundary:** `exert` validates and merges overlays deterministically; secret storage and environment selection stay in your deployment tooling.

### 05. Least-Privilege AI Coding Agent Gateway

- **Problem:** Giving an LLM coding agent raw shell access or unrestricted MCP tools lets it invoke destructive commands, mutate production state, or burn tokens guessing why an action failed.
- **Surface & Profile:** `exert serve --stdio` or `exert serve --http` (`mcp` feature, MCP `2025-11-25`); see [`examples/mcp-serve`](../examples/mcp-serve/README.md).
- **Pattern:** Bind each agent `actor` to compiled `SmallBitSet` `acl` scopes (`mcp:call:<tool>`, `probe:<state>`, `step:<state>:<event>`). Unauthorized tools are omitted from `tools/list` and blocked with `E_FORBIDDEN` on direct `tools/call`. Agents call `exert_probe` to inspect legal transitions, `exert_dry_run` to test preconditions, and `exert_step` to execute permitted transitions with end-to-end W3C `traceparent` correlation.
- **Boundary:** `exert` enforces O(1) capability checks, two-phase execution, and OTLP audit spans; prompt loops and token budgets live in the agent host.

---

## Tier 2: Platform Security and Polyglot Runtimes

### 06. Zero-Trust MCP Upstream Proxy and Audit Firewall

- **Problem:** Third-party stdio MCP servers rarely ship authentication, tool-level RBAC, or correlated OpenTelemetry audit logs.
- **Surface & Profile:** `exert serve --http` + `exert auth` (`0600` `.exert.env`); see [`docs/provisioning.md`](./provisioning.md).
- **Pattern:** Declare third-party stdio servers as `upstream` records with explicit `allow` globs. `exert` namespaces permitted tools as `<upstream_id>__<tool>`, authenticates callers via SHA-256 Bearer tokens or Argon2id browser sessions, enforces per-actor `acl` rules, and tees every RPC span to `EXERT_OTEL_FILE` or an OTLP/HTTP collector.

```jsonl
{"kind":"meta","root":".","session_env":"EXERT_SESS"}
{"kind":"gate","id":"g_check","tags":{"tier":"ci"},"cmd":["cargo","test","--quiet"]}
{"kind":"tool","id":"t_deploy","tags":{"tier":"prod"},"cmd":["./scripts/deploy.sh"]}
{"kind":"upstream","id":"git_mcp","cmd":["npx","-y","@modelcontextprotocol/server-git"],"allow":["git_status","git_diff*"]}
{"kind":"acl","id":"role_agent","allow":["mcp:rpc","mcp:call:exert_query","mcp:call:exert_check","mcp:call:exert_dry_run","mcp:call:exert_stage_rows","mcp:call:git_mcp__*"]}
{"kind":"acl","id":"role_release","allow":["*"]}
{"kind":"actor","id":"coding_bot","roles":["role_agent"],"token_env":"EXERT_CODING_BOT_SHA"}
{"kind":"actor","id":"release_admin","roles":["role_release"],"kdf_env":"EXERT_ADMIN_PHC"}
```

- **Boundary:** `exert` sandboxes loopback transport (`127.0.0.1`), RBAC, and upstream tool allowlists; remote network access requires an external TLS/mTLS reverse proxy.

### 07. Human-in-the-Loop AI Rule Staging

- **Problem:** Letting AI agents author new policy or workflow rules directly risks silently enabling untested commands or injecting `"on_disabled": "pass"` waivers.
- **Surface & Profile:** Built-in `exert_stage_rows` MCP tool (`stage_disabled_row` in `src/canon.rs`) + loopback Admin Workbench (`[http://127.0.0.1:7437/admin](http://127.0.0.1:7437/admin)`).
- **Pattern:** Give agents `mcp:call:exert_stage_rows` without `admin:save`. Every staged JSONL row is schema-validated, forced to `"enabled": false`, and stripped of `"on_disabled"` waivers. A human operator logs into `/admin`, inspects the inline LCS diff and topology graph, toggles the rule active, and commits via `POST /admin/save` protected by `X-Exert-Csrf` and FNV-1a `fingerprint` CAS (`409 E_STALE_FINGERPRINT` on concurrent edits).
- **Boundary:** `exert` enforces disabled staging and optimistic file CAS; git commit/PR review stays in your normal VCS workflow.

### 08. Air-Gapped and Scratch Container Compliance Runners

- **Problem:** Regulated build enclaves and `FROM scratch` container images forbid dynamic `libc`, Node/Python runtimes, and open network listeners inside compliance gates.
- **Surface & Profile:** Prebuilt `x86_64-unknown-linux-musl` (`--no-default-features --features cli`, `~953 KB` statically linked); for `aarch64-unknown-linux-musl` or adding `conv`, see [`docs/provisioning.md` §7.3](./provisioning.md#7-building-custom-release-profiles-and-unbundled-targets).
- **Pattern:** Copy only the static `exert` binary, `.exert.jsonl`, and target gate binaries into a `FROM scratch` or distroless image. The `cli`-only build physically excludes `src/serve/` (no HTTP listener, no MCP server) and background OTLP network threads.
- **Boundary:** `exert` runs local DAG/FSA checks offline and emits a deterministic JSON verdict; image signing and attestation stay in your container pipeline.

### 09. Workflow IR Conversion and Static Graph Audit

- **Problem:** Enterprise teams inherit sprawling BPMN 2.0, DMN 1.3, CMMN 1.1, AWS Step Functions (ASL), or GitHub Actions YAML files that are painful to diff, query by neighborhood, or check uniformly for structural cycles.
- **Surface & Profile:** `exert conv` CLI subcommand (included in default `gnu`/`macos`/`windows` binaries; opt-in on static `musl` via `--features cli,conv` in [`docs/provisioning.md` §7.3](./provisioning.md#7-building-custom-release-profiles-and-unbundled-targets)) or embedded `exert::conv::*` (`#![no_std]` + `alloc` via `roxmltree`).
- **Pattern:** Transduce external workflow definitions into canonical sorted `.exert.jsonl`, run `exert -n` and `query_canon` / `neighbors_of` (or inspect visually in `/admin` Graph view), and export back when needed.
- **Boundary:** `conv` translates **graph structure and hit-order priority** as an intermediate representation; it does not emulate vendor-specific runtime timers, IAM roles, or BPMN execution engines.

### 10. In-Process Policy Kernel for Rust Services

- **Problem:** Backend services (order fulfillment, entitlement transitions, multi-step approval APIs) often scatter transition guards across ad-hoc `if/else` handlers without clean dry-run probing or machine-readable block hints.
- **Surface & Profile:** Rust library with `default-features = false, features = ["lite", "rbac", "query"]` (`#![no_std]` + `alloc`; `serde` and `serde_json` are the only transitive crates); see [`examples/rust-lib`](../examples/rust-lib/README.md).
- **Pattern:** Compile `.exert.jsonl` once into an immutable `Canon` (`Arc`-shared across request threads). Per request, instantiate a lightweight Sans-I/O `Session::probe` or `Session::step` coroutine and dispatch yielded `Handler::Op` intents directly against in-memory Rust services or SQL transactions—zero subprocesses spawned.
- **Boundary:** `exert` owns transition legality, RBAC bitsets, and per-step memoization; your Rust host owns database transactions, business math, and persistence.

### 11. Polyglot Edge, Worker and Browser Rule Parity

- **Problem:** Re-implementing workflow eligibility rules separately in TypeScript (browser/Cloudflare Workers), Go microservices, and Rust backends guarantees edge-case drift over time.
- **Surface & Profile:** Standalone `exert.wasm` (`wasm32-unknown-unknown`, `--no-default-features --features ffi`, `<= 450 KB`, zero host imports); see [`examples/wasm-node`](../examples/wasm-node/README.md).
- **Pattern:** Ship one `.exert.jsonl` canon and `exert.wasm` across Node.js, browser Web Workers, Cloudflare Workers, and Go (`wazero`). Hosts drive the 8-opcode coroutine ABI (`OP_LOAD`, `OP_VALIDATE`, `OP_CHECK`, `OP_PROBE`, `OP_STEP`, `OP_RESUME`, `OP_CLEAR`) over linear memory (`alloc` / `dealloc` / `exert_call`) and get byte-identical transition verdicts to native Rust.
- **Boundary:** `exert.wasm` performs zero I/O, syscalls, or clock reads; the host runtime resolves async `fetch`/KV/DB calls between `OP_STEP` and `OP_RESUME`.

---

## Tier 3: Specialized Systems and Telemetry

### 12. Zero-Dependency OTel Ring and OTLP JSON Emitter

- **Problem:** Full OpenTelemetry SDKs pull dozens of async/gRPC/protobuf crates that bloat small CLIs, FFI plugins, and `#![no_std]` libraries.
- **Surface & Profile:** `exert` with `default-features = false, features = ["otel-core"]` (**`0` transitive dependencies**, `#![no_std]` + `alloc`).
- **Pattern:** Push `SpanData`, `LogData`, and `MetricPoint` records with caller-supplied `unix_nano` timestamps into a bounded `OtelRing`, parse/format W3C `traceparent` headers (`parse_traceparent`, `format_traceparent`), and serialize spec-compliant OTLP/HTTP JSON batches (`encode_traces_json`, `/v1/{traces,logs,metrics}`) verified 1:1 against official `opentelemetry-proto v0.31`.
- **Boundary:** `otel-core` owns ring eviction and wire-accurate JSON encoding; your host supplies timestamps and flushes bytes over its own HTTP/file transport (or enables `features = ["otel"]` on `std` targets for built-in NDJSON + HTTP export).

### 13. Living Architecture, ADR Ledger and Topology Governance

- **Problem:** Architecture Decision Records (`docs/adr/*.md`), CI quality gates, and RBAC matrices usually live in disconnected markdown files that rot silently when code changes.
- **Surface & Profile:** `.exert.jsonl` (`decision`, `gate`, `edge`, `acl`, `actor` rows) + `exert_query` + `admin.min.html` (`<= 256 KiB` self-contained `lmnop@0.6.1` bundle).
- **Pattern:** Store inert `decision` records alongside the executable `gate` and `acl` records that enforce them (just as `exert` dogfoods `X01..X08` and `QUALITY.md` via `make sync`). Operators and reviewers explore 1-hop dependencies, RBAC bindings, tag spotlights, and live run latencies visually in `/admin` without external CDNs or SaaS dashboards.
- **Boundary:** `exert` verifies structural parity (`x08_living_docs`) and renders live topology; long-form design prose remains in `docs/*.md`.

### 14. Stateless Case-Management, KYB and Triage Evaluators

- **Problem:** Support portals, compliance onboarding (KYB/KYC), and Change Advisory Board (CAB) UIs need to gray out illegal actions with exact machine-readable reasons ("missing security sign-off", "freeze window active") before a user clicks submit.
- **Surface & Profile:** Embedded `lite` or `exert.wasm` driving `Session::probe(canon, current_state, None, facts)`.
- **Pattern:** On page load or API read, pass the ticket's current state and known facts into `Session::probe`. `exert` evaluates Phase-1 gates across every outgoing edge (memoizing shared gates once per session) and returns pass/block status plus deterministic `ExertError` codes/hints per action—zero Phase-2 side effects triggered.
- **Boundary:** `exert` computes action availability and transition verdicts statelessly; your application database stores case rows, audit timestamps, and SLA reminders.

### 15. Deterministic Golden-Trace and Property-Fuzz Harnesses

- **Problem:** Testing complex orchestration logic with real subprocesses, wall clocks, and network mocks makes fuzzing slow and flaky.
- **Surface & Profile:** `lite` Sans-I/O `Session` (`~39,227 steps/s` benchmarked two-phase transition throughput).
- **Pattern:** Drive `Canon::parse_sources` and `Session` inside deterministic property/fuzz loops (`tests/fuzz_load.rs`) by feeding synthetic `Envelope` responses into `sess.resume(&call.id, env)`. Because `src/{model,bitset,canon,dag,fsa,rbac,query,otel/ring}.rs` forbid `std::fs`, `std::net`, `std::process`, and `std::env` (`x02_sans_io_purity`), golden traces replay identically across machines and targets.
- **Boundary:** `exert` guarantees deterministic state/coroutine transitions for identical inputs; fuzz corpus generation and domain invariants live in your test suite.

---

## Tier 4: Niche Simulation and Embedded Edge

### 16. Turn-Based Game and Simulation Ruleset Kernel

- **Problem:** Turn-based strategy games, card skirmishes, and agentic simulations struggle to keep legal-move masking, priority/reaction windows, failed-effect rollback, and AI-agent playability synchronized across native engines, web builds, and LLM players.
- **Surface & Profile:** `lite` (native Rust engine), `exert.wasm` (browser/offline client), and `exert serve --http` (multi-turn MCP agent arena).
- **Pattern:** Encode turn phases and actions as `edge` transitions using `Handler::Op` (`op` + `args`), `priority` ordering, `fault_to` rollback states, and `"override": true` overlays for banlists or hardmode modifiers. Use `Session::probe` to mask legal moves with exact error codes (such as insufficient resource or wrong phase), while letting MCP agents play strictly through `exert_probe` and `exert_step` under per-player RBAC.

```jsonl
{"kind":"meta","initial":"main_phase"}
{"kind":"fact","id":"mana","default":"3"}
{"kind":"fact","id":"cost","default":"2"}
{"kind":"gate","id":"g_has_mana","op":"check_mana","args":["$mana","$cost"]}
{"kind":"tool","id":"t_spend_mana","op":"spend_mana","args":["$cost"]}
{"kind":"tool","id":"t_cast_bolt","op":"deal_damage","args":["3"]}
{"kind":"edge","id":"e_cast_bolt","from":"main_phase","on":"cast_bolt","to":"main_phase","priority":10,"fault_to":"turn_fault","gates":["g_has_mana"],"effects":["t_spend_mana","t_cast_bolt"]}
{"kind":"edge","id":"e_end_turn","from":"main_phase","on":"end_turn","to":"opponent_turn","gates":[],"effects":[]}
```

- **Boundary:** `exert` arbitrates phase legality, gate-before-effect ordering, and overlay composition; the game host owns mutable `GameState`, numeric damage/HP math, seeded PRNG, and action-log replay.

### 17. Bare-Metal MCU and RTOS Telemetry Ring

- **Problem:** Embedded firmware (`#![no_std]` + `alloc`) often invents custom ad-hoc serial log formats instead of standard OpenTelemetry payloads because normal OTel libraries require `std`, threads, and sockets.
- **Surface & Profile:** `otel-core` cross-compiled from crate source to `thumbv6m-none-eabi` (CI-verified Cortex-M0+ target, `0` dependencies; build setup in [`docs/provisioning.md` §7.5](./provisioning.md#7-building-custom-release-profiles-and-unbundled-targets)).
- **Pattern:** Record bounded spans, structured logs, and gauge/sum metrics inside `OtelRing` using hardware timer ticks scaled to nanoseconds, then flush OTLP/HTTP JSON batches over UART, USB-CDC, or gateway radio frames directly into standard Grafana/Jaeger/OTel Collector pipelines.
- **Boundary:** `otel-core` provides bounded ring storage and OTLP JSON serialization; firmware owns allocator sizing, hardware clocks, and physical framing.

### 18. Industrial Kiosk and Appliance Command Gatekeeper

- **Problem:** Field appliances, lab benches, and offline kiosks executing privileged maintenance or actuator scripts need deterministic interlock checks (temperature, door-closed sensor, operator role, disk headroom) before running hardware commands.
- **Surface & Profile:** Air-gapped static `x86_64-unknown-linux-musl` CLI (`cli`) or embedded `lite` inside the appliance daemon.
- **Pattern:** Model each physical/software interlock as a Phase-1 `gate` with an explicit `timeout_ms` budget and each actuator command as a Phase-2 `tool` effect on an FSA `edge`. Any timed-out or failing sensor gate aborts transition execution cleanly before Phase-2 runs and emits a structured JSON audit record.
- **Boundary:** `exert` coordinates software precondition gates and structured audit verdicts; hardware watchdogs and electrical safety interlocks remain mandatory in firmware/PLC layers (`exert` is not a hard-real-time SIL safety controller).

---

## When Not to Use Exert

Keep `exert` out of layers better served by purpose-built tools:

- **Durable distributed workflows & multi-day sagas:** `exert` holds zero cross-request run state, cron schedules, or automatic crash-recovery queues. Pair or replace with **Temporal** or **Restate** when steps span hours, process restarts, or remote worker fleets.
- **General-purpose expression, math, or regex evaluation:** `.exert.jsonl` intentionally excludes embedded scripting languages and arithmetic DSLs. Put numeric/domain predicates inside a small `gate` binary or host `Handler::Op` callback.
- **Public internet-facing multi-tenant SaaS:** `exert serve --http` is hardened for `127.0.0.1` loopback and local sidecar operation (`64` max connections, `16` max SSE streams). Terminate TLS, OIDC, and rate limiting in an upstream reverse proxy for remote access.
- **Drop-in BPMN / Step Functions runtime replacement:** `exert conv` translates workflow topology for static analysis and migration, not full vendor runtime semantics.
