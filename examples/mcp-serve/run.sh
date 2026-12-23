#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
BIN="./target/release-fast/exert"
SMOKE=0

for arg in "$@"; do
  if [ "$arg" = "--smoke" ]; then
    SMOKE=1
  else
    BIN="$arg"
  fi
done

if [ "$SMOKE" -eq 0 ]; then
  # Optional: point EXERT_UI_FILE at a built admin.min.html addon
  # export EXERT_UI_FILE="$PWD/target/.cache/exert/bundle/admin.min.html"
  # Optional: stream telemetry over OTLP/HTTP in addition to /admin/sse
  # export OTEL_EXPORTER_OTLP_ENDPOINT="http://127.0.0.1:4318"
  exec "$BIN" serve -f "$DIR/../cli-fsa/release.jsonl" --http -p 4210
fi

PORT="$(node --input-type=module -e '
import net from "node:net";
const s = net.createServer();
s.listen(0, "127.0.0.1", () => {
  console.log(s.address().port);
  s.close();
});
')"

LOG_FILE="$(mktemp)"
"$BIN" serve -f "$DIR/../cli-fsa/release.jsonl" --http -p "$PORT" >"$LOG_FILE" 2>&1 &
SRV_PID=$!
cleanup() {
  local rc=$?
  kill "$SRV_PID" 2>/dev/null || true
  wait "$SRV_PID" 2>/dev/null || true
  if [ "$rc" -ne 0 ]; then
    echo "=== exert serve output ===" >&2
    cat "$LOG_FILE" >&2 || true
  fi
  rm -f "$LOG_FILE"
}
trap cleanup EXIT

PORT="$PORT" node --input-type=module <<'JS'
import assert from "node:assert/strict";

const base = `http://127.0.0.1:${process.env.PORT}`;
let ready = false;
for (let i = 0; i < 40; i++) {
  try {
    const r = await fetch(`${base}/admin/canon`);
    if (r.status === 200) {
      ready = true;
      break;
    }
  } catch {}
  await new Promise((r) => setTimeout(r, 100));
}
assert.ok(ready, `exert serve failed to become ready on ${base}`);

const initRes = await fetch(`${base}/mcp`, {
  method: "POST",
  headers: { "content-type": "application/json" },
  body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "initialize" }),
});
assert.equal(initRes.status, 200);
const initJson = await initRes.json();
assert.equal(initJson.result?.serverInfo?.name, "exert");

const sid = initRes.headers.get("mcp-session-id");
assert.ok(sid, "expected Mcp-Session-Id header");

const queryRes = await fetch(`${base}/mcp`, {
  method: "POST",
  headers: {
    "content-type": "application/json",
    "mcp-session-id": sid,
  },
  body: JSON.stringify({
    jsonrpc: "2.0",
    id: 2,
    method: "tools/call",
    params: { name: "exert_query", arguments: { query: "gate_tests" } },
  }),
});
assert.equal(queryRes.status, 200);
const queryJson = await queryRes.json();
const payload = JSON.parse(queryJson.result.content[0].text);
assert.ok(
  payload.data?.matches?.some((m) => m.record?.id === "gate_tests"),
  `expected gate_tests in exert_query result: ${JSON.stringify(payload)}`,
);
console.log(JSON.stringify({ smoke: "mcp-serve", ok: true, session: sid }));
JS
