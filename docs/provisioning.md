# Provisioning & Operations Guide

Operational reference for deploying `exert v0.8.0` binaries, configuring authentication and RBAC, enforcing loopback trust boundaries, running air-gapped containers, and diagnosing errors.

---

## 1. Release Profiles & Hard Limitations

`exert` builds four distinct release artifacts from a single crate. Pick the smallest profile that fits your deployment boundary:

| Release Profile | Target / Cargo Features | Hard Budget (`x03_size`) | Primary Deployment | Hard Limitations |
| :--- | :--- | :--- | :--- | :--- |
| **1. `lite` Embedded Library** | Any Rust target (`#![no_std]` + `alloc`), `--no-default-features --features lite` (+ optional `rbac,query,conv,otel-core`) | `<= 2` transitive runtime crates (`serde`, `serde_json`); `otel-core` adds `0` crates | Embedded policy engines, microservices, CLI plugins | No subprocess execution (`cmd` disabled); no HTTP/MCP server; caller drives `Session::next_action()` / `resume()`. |
| **2. WASM Coroutine (`exert.wasm`)** | `wasm32-unknown-unknown`, `--no-default-features --features ffi` | `<= 450,000 B` | Cloudflare Workers, browser Web Workers, Node/Go (`wazero`) | No subprocesses, no TCP/HTTP/SSE, no `mcp`, no ambient FS/clock/entropy; single-threaded linear memory. |
| **3. Air-Gapped Static `musl` CLI** | `x86_64-unknown-linux-musl`, `--no-default-features --features cli` | `~953 KB` statically linked (zero `libc` runtime deps) | `FROM scratch` containers, locked-down CI runners, edge appliances | **CLI-only** (`exert`, `exert conv`): no `serve`, no `auth`, no Admin Workbench, no OTLP HTTP exporter (`EXERT_OTEL_FILE` / `OTEL_EXPORTER_OTLP_ENDPOINT` inactive). |
| **4. Default Full-Features Binary** | Default features (`std,cmd,cli,mcp,conv,otel`) on Linux, macOS, Windows | `exert <= 2,000,000 B`; sibling `admin.min.html <= 262,144 B` | Developer workstations, local agent sidecars, loopback MCP + Workbench | Loopback trust boundary (`127.0.0.1:7437`, no built-in TLS or multi-node HA); in-memory SSE/OTel rings reset on restart; sibling `admin.min.html` required for `/admin`. |

---

## 2. Installing Binaries & Sibling `admin.min.html`

Download the archive for your platform from GitHub Releases and verify its checksum from `SHA256SUMS.txt`:

```sh
sha256sum -c SHA256SUMS.txt
```

The default binary serves the zero-CDN browser Admin Workbench at `http://127.0.0.1:7437/admin` by locating `admin.min.html` in this exact order:

1. Explicit `EXERT_UI_FILE=/path/to/admin.min.html` environment variable
2. `admin.min.html` next to the `exert` executable
3. `./admin.min.html` in the current working directory
4. `target/.cache/exert/bundle/admin.min.html` (local source builds)

If `admin.min.html` is absent, `/mcp` and `/admin/*` JSON APIs remain operational while `GET /admin` returns a diagnostic hint.

---

## 3. Provisioning Secrets (`exert auth` & `.exert.env`)

`exert` never stores plaintext secrets inside `.exert.jsonl` or `.exert.auth.jsonl`. Policy files reference **environment variable names**, and `exert auth` writes generated keys/hashes into a `0600` gitignored `.exert.env` file.

```sh
# 1. Generate a 256-bit HMAC session signing key for browser /admin logins
exert auth session --env EXERT_SESS --env-file .exert.env

# 2. Provision a human operator password (PBKDF2/PHC hash; use --password-stdin in scripts)
printf '%s\n' "$ADMIN_PASSWORD" | \
  exert auth passwd admin --env EXERT_ADMIN_PHC --password-stdin --env-file .exert.env

# 3. Provision a Bearer token for CI or MCP clients (prints plaintext token once on stdout; stores SHA-256 hash)
exert auth token ci_bot --env EXERT_BOT_SHA --env-file .exert.env
```

### Fail-Closed Startup Guards

- **Permissions:** On Unix, `exert serve --env-file .exert.env` refuses to start if `.exert.env` is readable by group or others (e.g., `0644`). Fix with `chmod 0600 .exert.env`.
- **Git hygiene:** `.exert.env` must stay gitignored; never commit secret files alongside `.exert.jsonl`.
- **Explicit auth activation:** Once any `actor` record is present in the loaded canon (or `--env-file` is passed with active actors), unauthenticated requests to `/mcp` and `/admin/*` fail closed with `HTTP 401` (`E_UNAUTHENTICATED`).

---

## 4. RBAC Policy Configuration (`.exert.auth.jsonl`)

Keep authorization rules in a separate overlay file loaded alongside your main canon (`exert serve --http -f .exert.jsonl -f .exert.auth.jsonl --env-file .exert.env`).

### Permission Scopes

| Scope Pattern | What It Authorizes |
| :--- | :--- |
| `mcp:rpc` | `POST /mcp` JSON-RPC transport access (required before any tool call over HTTP) |
| `mcp:sse` | `GET /mcp` SSE stream |
| `mcp:session` | `DELETE /mcp` session termination |
| `mcp:call:<tool_id>` | Invoking a built-in MCP tool (`exert_query`, `exert_check`, `exert_probe`, `exert_step`, `exert_validate`) or canon `tool` |
| `probe:<state>` | Probing outgoing transitions from `<state>` |
| `step:<state>:<event>` | Stepping an FSA edge from `<state>` on `<event>` |
| `admin:read` | Reading `/admin/canon`, `/admin/otel`, `/admin/sse`, `/admin/files` |
| `admin:check` | Triggering checks/probes/steps from the Admin API |
| `admin:save` | Writing edited `.exert.jsonl` files via `POST /admin/save` (also requires CSRF header) |
| `*` / prefix wildcards | Matches any action or suffix (e.g., `admin:*`, `mcp:*`, `step:draft:*`) |

### Example `.exert.auth.jsonl`

```json
{"kind":"meta","session_env":"EXERT_SESS"}
{"kind":"acl","id":"role_admin","allow":["*"]}
{"kind":"acl","id":"role_reader","allow":["mcp:rpc","mcp:call:exert_query"]}
{"kind":"actor","id":"admin","roles":["role_admin"],"password_env":"EXERT_ADMIN_PHC"}
{"kind":"actor","id":"ci_bot","roles":["role_reader"],"token_env":"EXERT_BOT_SHA"}
```

Pass the `exert auth token` secret in the HTTP header:

```sh
curl -sS [http://127.0.0.1:7437/mcp](http://127.0.0.1:7437/mcp) \
  -H "Authorization: Bearer $EXERT_BOT_TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"exert_query","arguments":{"query":"gate"}}}'
```

---

## 5. Network Trust Boundary & Reverse Proxy

`exert serve --http` is intentionally bounded for loopback and sidecar operation:

- **Loopback bind only:** listens on `127.0.0.1:<port>` (default `7437`).
- **Browser CSRF & Origin protection:** rejects non-loopback `Origin` headers; `POST /admin/save` requires a valid per-server CSRF token (`X-Exert-Csrf`).
- **Bounded resource limits:** `16 KiB` max HTTP headers, `8 MiB` max request body, `64` concurrent connections, `16` concurrent SSE streams, `256` SSE replay ring, `512` in-memory OTel spans/logs/metrics.
- **Remote access:** terminate TLS and external authentication (mTLS, OIDC proxy, Tailscale, SSH tunnel) in front of `127.0.0.1:7437`; never expose the raw port directly to an untrusted network.

---

## 6. Air-Gapped Static `musl` Container Deployment

Use the `x86_64-unknown-linux-musl` CLI release artifact (`--no-default-features --features cli`, statically linked, ~`953 KB`) for `FROM scratch` or minimal distroless images where `libc`, HTTP servers, and telemetry exporters are undesired:

```dockerfile
FROM scratch
COPY exert /usr/local/bin/exert
COPY .exert.jsonl /app/.exert.jsonl
WORKDIR /app
ENTRYPOINT ["/usr/local/bin/exert"]
CMD ["-n"]
```

Verify static linkage before shipping:

```sh
ldd ./exert   # must report "statically linked" or "not a dynamic executable"
./exert -n
```

---

## 7. Troubleshooting Common Errors

| Error Code / Symptom | Cause | Fix |
| :--- | :--- | :--- |
| `E_SCHEMA_ID` | Record `id` contains dots or invalid characters | Match `^[a-zA-Z][a-zA-Z0-9_-]{0,31}$` (use `gate_tests`, not `gate.tests`). |
| `E_OVERLAY_KIND` | An `"override": true` record changed an existing ID's `kind` | Keep the original `kind` when overriding, or choose a distinct `id`. |
| `E_FACT_MISSING` | A `$fact_id` token has no `default` and was not supplied via `-d` / runtime facts | Provide the fact via `-d`, or add a `default` on the `fact` record. |
| `E_NODE_DISABLED` | A gate/tool with `"enabled": false` and `"on_disabled": "reject"` was evaluated | Re-enable the node, or set `"on_disabled": "pass"` if intentional waiver is desired. |
| `E_UNAUTHENTICATED` (`401`) | Missing/invalid Bearer token or session cookie on an authenticated server | Supply `Authorization: Bearer exert_tok_...` or log in via `/admin/login`. |
| `E_FORBIDDEN` (`403` / tool error) | Authenticated actor lacks `mcp:rpc`, `mcp:call:<tool>`, `probe:<state>`, `step:<state>:<event>`, or `admin:*` | Grant the missing scope in `.exert.auth.jsonl` and reload. |
| `E_CLI` (`unknown flag '--http'`) | Flags placed before subcommand (e.g., `exert -f ... serve --http`) | Put `serve` first: `exert serve --http -p 7437 -f ...`. |
| `env file '...' has insecure mode 0644` | `.exert.env` is readable by group/others | Run `chmod 0600 .exert.env`. |
