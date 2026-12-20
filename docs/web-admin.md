# <img src="./../assets/exert.svg" alt="exert" width="28" height="28" align="absmiddle" /> Exert Admin Workbench (`web/admin/`)

Self-contained single-file browser workbench (`admin.min.html`) built on `lmnop@0.6.1` (`lmn`, `op`, `op/stream`, `layar`, `davis`) for inspecting, editing, verifying, and operating `.exert.jsonl` canons over loopback HTTP.

## 1. Module Layout

`web/` is a single Node.js project (`node >= 26`, Biome `--error-on-warnings`, `tsc --strict`, `esbuild`) hosting `web/admin/`:

| Path | Role |
| :--- | :--- |
| `web/admin/index.html` | Minimal dev shell (`#app` mount, zero `<template>` boilerplate) |
| `web/admin/src/main.js` | Topbar, Argon2id login form, 6-view `lmnop/layar` stage with synced vertical `records` sash, `localStorage` persistence, and `/admin/sse` live stream (`lmnop/op/stream`) |
| `web/admin/src/styles.css` | Theme tokens (`light`/`system`/`dark`, default AA-calibrated Okabe-Ito CVD-safe palette), atomic theme switching, mobile stacked scroll, importing `lmnop/layar/layar.css` & `lmnop/davis/davis.css` |
| `web/admin/src/client.js` | Loopback fetch client with `X-Exert-Csrf` injection, `AbortSignal` forwarding, and contextual `ExertClientError` (with `hint`) |
| `web/admin/src/highlight.js` | JSON syntax highlighter, v0.7.0 schema/tag/XOR squiggle diagnostics, and LCS line + inline diff |
| `web/admin/src/graph.js` | Exert-to-`lmnop/davis/da/topology` adapter (`$id`, `needs`, FSA `from/to/fault_to/gates/effects`, RBAC roles, tag spotlight dimming, live `is-running` node state) |
| `web/admin/src/icons.js` | Cloned 14x14 inline SVG glyph cache & universal joined-capsule brand mark built via `lmnop/lmn` |
| `web/admin/src/panes/kpi.js` | 6-card 2-row golden-ratio KPI strip (`GATES` with wall vs. `stage_total_ms`, `WAIVED`, `FSA` with `tag_limits` caps, `LATENCY` spark via `da/ring` + `vis/spark`, `SLOWEST`, `MCP RPC`) |
| `web/admin/src/panes/records.js` | Filterable record list (`Ctrl+K`, kind filter, lowercase tag chips, grouped/list toggle, inline enable/disable, hairline insert, row undo) |
| `web/admin/src/panes/workbench.js` | 6-view Layar workbench: **Editor** (highlight + gutter + LCS diff + preview), **Graph** (`vis/graph` + `(n)/(m)` collapsible ports), **FSA** (Probe/Step + dry-run), **MCP** (`tools/list`, `tools/call`, mirrored `Check` failure inspection), **Files**, and **OTel** (`vis/line` + `vis/area` + span JSON) |
| `web/admin/src/panes/explorer.js` | Root-sandboxed `GET /admin/fs` browser with `.gitignore` filtering and multi-file `.jsonl` switching |
| `web/admin/tests/{unit,bench,cdp}.test.mjs` | Unit + deterministic fuzzer, micro-benchmarks, and fail-closed headless Chromium CDP suite |

## 2. Runtime Contract & Asset Discovery

`exert serve --http` serves `admin.min.html` at `GET /admin` using the following search order:

1. `EXERT_UI_FILE` environment variable (explicit override)
2. `<exe_dir>/admin.min.html` (drop-in GitHub Release layout: `exert` + sibling `admin.min.html`)
3. `./admin.min.html` (current working directory)
4. `target/.cache/exert/bundle/admin.min.html` (local repo build from `make ui` / `make size`)
5. Built-in minimal fallback HTML (if no bundle is present)

### HTTP & Security Boundaries

* **Loopback only:** Server binds `127.0.0.1:<port>` (default `7437`) and rejects non-loopback `Origin` headers (`403`).
* **CSRF & CAS:** All mutating endpoints (`POST /admin/save`, `/admin/check`, `/admin/step`) require the per-process `X-Exert-Csrf` header returned by `/admin/me` and `/admin/canon`. `POST /admin/save` enforces optimistic locking via `fingerprint` (`409 E_STALE_FINGERPRINT`).
* **Authentication:** When active `actor` rows exist, unauthenticated `GET /admin/me` returns `401` and the workbench renders the Argon2id login form (`POST /admin/login` sets an `HttpOnly` signed cookie).
* **Live Telemetry:** `EventSource("/admin/sse?after_seq=<seq>")` streams `event: otel`, `event: run` (live node start/done progress via `Condvar`-backed ring, optional `after_run_seq`), and `event: canon` reloads into `lmnop/op/stream` (`live` / `stale` / `gap` health) while refreshing `GET /admin/otel/buffer?limit=200`.

## 3. Build, Serve & Verify

```sh
make ui                                   # Pack target/.cache/exert/bundle/admin.min.html (<= 262,144 B)
make serve                                # Build + serve at http://127.0.0.1:7437/admin
npm --prefix web run lint                 # Biome --error-on-warnings
npm --prefix web run typecheck            # tsc --strict (checkJs)
npm --prefix web run test                 # Unit + deterministic fuzz (src/highlight, src/graph, src/client)
npm --prefix web run bench                # Performance budgets (< 6ms validate/diff, < 16ms 100-node topology)
EXERT_BIN=target/release/exert npm --prefix web run cdp  # Fail-closed headless Chromium CDP on staged release drop-in
```

## 4. Known Constraints & Budgets

* **Bundle budget:** `<= 262,144 B` raw (exact raw and gzip sizes are tracked in `README.md` and `QUALITY.md` via `make size` / `make sync`).
* **Browser requirement:** Modern Chromium/Firefox/Safari with native ES modules, `EventSource`, and `AbortSignal`.
* **CDP isolation:** `web/admin/tests/cdp.test.mjs` stages `exert` + sibling `admin.min.html` inside a short `/tmp/xc-*` sandbox (keeping Linux `AF_UNIX` socket paths `< 108` bytes), runs Chromium with isolated `TMPDIR` and `--user-data-dir`, and deletes the folder on exit.
* **Single-operator loopback model:** No multi-user collaborative locking; concurrent edits hit CAS `409 E_STALE_FINGERPRINT`.
* **Heuristic editor squiggles:** Client diagnostics are fast feedback; `exert -n` and `POST /admin/save` are authoritative.
* **Bounded replay buffers:** `RunRing` retains the latest `256` run events; older gaps require a canon/OTel refresh.
