#!/usr/bin/env bash
set -euo pipefail

BIN="${1:-./target/release-fast/exert}"
DIR="$(cd "$(dirname "$0")" && pwd)"

# Optional: point EXERT_UI_FILE at a built admin.min.html addon
# export EXERT_UI_FILE="$PWD/web/node_modules/.cache/exert/bundle/admin.min.html"
# Optional: stream telemetry over OTLP/HTTP in addition to /admin/sse
# export OTEL_EXPORTER_OTLP_ENDPOINT="[http://127.0.0.1:4318](http://127.0.0.1:4318)"

"$BIN" -f "$DIR/../cli-fsa/release.jsonl" serve --http --port 4210
