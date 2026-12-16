#!/usr/bin/env bash
set -euo pipefail

BIN="${1:-./target/release-fast/exert}"
DIR="$(cd "$(dirname "$0")" && pwd)"

"$BIN" -f "$DIR/release.jsonl" -n
"$BIN" -f "$DIR/release.jsonl" -s draft
"$BIN" -f "$DIR/release.jsonl" -s draft -e submit -d "$DIR/facts.json" --dry-run
"$BIN" -f "$DIR/release.jsonl" -s draft -e submit -d "$DIR/facts.json"
