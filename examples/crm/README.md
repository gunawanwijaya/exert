# `examples/crm` — Quote-to-Cash Deal-Desk & AI SDR Guardrail (Pure `exert.wasm`)

Interactive static web application powered by the unmodified **`exert.wasm`** binary (`--no-default-features --features ffi`, zero Rust wrapper) and **`lmnop@0.6.1`** (`lmn`, `op`, `layar`, `davis/vis/graph`).

## What It Demonstrates

- **Live `OP_PROBE` Action Masking:** Adjust deal facts (`actor_role`, `arr_usd`, `discount_pct`, `credit_tier`, `region`, `dpa_signed`, `security_ok`) and watch outgoing FSA actions enable/disable in `< 1 ms` with exact `ExertError.code` and `hint` guidance.
- **Pure-JSONL Multi-File Overlays (`OP_LOAD`):** Toggle `eu-gdpr.jsonl`, `exec-waiver.jsonl` (`on_disabled: "pass"` audited in `data.waived`), `quarter-freeze.jsonl` (`state` circuit-breaker → `E_STATE_DISABLED`), and `bad-kind-override.jsonl` (negative guard → `E_OVERLAY_KIND`).
- **Two-Phase `fault_to` Rollback:** Enable **Simulate Outage** before provisioning `closed_won` to watch Phase-2 route cleanly into `rollback_hold`.
- **AI SDR Guardrail Turn:** Runs an autonomous `ai_sdr` persona that hits `E_ROLE_DENIED` / `E_FAST_TRACK_EXCEEDED`, probes legal edges, dry-runs (`dry_run: true`), and commits `submit_legal`.
- **Tag-Filtered `OP_CHECK` (`-F`):** Evaluates `tier=compliance`, `tier=finance`, or `@kind=gate` directly in WASM.

## Build, Verify & Deploy

```sh
# 1. Build exert.wasm + pack target/.cache/exert/bundle/examples/crm/
make size

# 2. Run headless Node WASM parity suite against pure exert.wasm
node examples/crm/run.mjs

# 3. Run fail-closed headless Chromium CDP verification
node --test examples/crm/cdp.test.mjs

# 4. Serve local bundle
python3 -m http.server 8080 --directory target/.cache/exert/bundle
# Open [http://127.0.0.1:8080/examples/crm/](http://127.0.0.1:8080/examples/crm/)
```

For public static hosting (`gunawan.wijaya.cc/exert/crm/`), `exert-demos.tar.gz` stages `crm/` with `data-wasm-url="../exert.wasm?v=..."` sharing `/exert/exert.wasm`.
