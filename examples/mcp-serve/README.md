# `mcp-serve` — Bounded Loopback MCP 2025-11-25 Gateway & Admin Workbench

Demonstrates launching `exert serve --http` as a local MCP 2025-11-25 server (`POST/GET/DELETE /mcp`) with RBAC, Admin API (`/admin/*`), live `/admin/sse` OTel stream, and the single-file `lmnop@0.6.0` Admin Workbench (`admin.min.html`).

## Requirements

* `exert` binary built with default (`mcp`) features (`make build` or release binary).
* Optional: `admin.min.html` built via `make ui` (placed next to the `exert` binary, in `./admin.min.html`, in `target/.cache/exert/bundle/admin.min.html`, or pointed to by `EXERT_UI_FILE`).

## How to Run

```sh
# Option A: Run the example launcher script
./examples/mcp-serve/run.sh

# Option B: Pack admin.min.html and serve the repo's own .exert.jsonl directly
make serve
# Open [http://127.0.0.1:7437/admin](http://127.0.0.1:7437/admin) in your browser
```

To enable authentication and RBAC before serving, provision secrets into gitignored `0600` `.exert.env`:

```sh
exert auth session --env EXERT_SESS
exert auth passwd admin --env EXERT_ADMIN_KDF
exert auth token ci_bot --env EXERT_BOT_SHA
```

To tee spans, logs, and metrics to a local OTLP collector (e.g. Grafana LGTM / Jaeger / OTel Collector):

```sh
OTEL_EXPORTER_OTLP_ENDPOINT=[http://127.0.0.1:4318](http://127.0.0.1:4318) make serve
```

## Pros & Cons

* **Pros:** Exposes every active canon `tool` and allowlisted stdio `upstream` over standard MCP 2025-11-25 (`tools`, `resources`, `prompts`, `completions`); built-in browser workbench needs zero Node runtime at deploy time (single `admin.min.html` file); bounded HTTP limits (`16 KiB` headers, `8 MiB` body, `64` conns, `16` SSE streams).
* **Cons:** Designed for local developer workstations, sidecars, and loopback agent gateways rather than direct public internet exposure.

## Limitations

* Binds strictly to `127.0.0.1` (default port `7437`) and rejects non-loopback `Origin` headers; put behind an authenticated reverse proxy if remote access is required.
* In-memory `OtelRing` is bounded (default 512 spans / 512 logs / 512 metrics) — configure `EXERT_OTEL_FILE` or `OTEL_EXPORTER_OTLP_ENDPOINT` for durable retention.
* See [`docs/web-admin.md`](../../docs/web-admin.md) and [`schemas/openapi.admin.json`](../../schemas/openapi.admin.json) for full UI and API details.
