# `cli-fsa` — Native CLI Validation, FSA Probe/Step & `conv`

Demonstrates driving a two-phase Finite State Automaton (`draft` -> `review`) and DAG gates directly from the `exert` CLI binary using [`release.jsonl`](./release.jsonl) and [`facts.json`](./facts.json).

## Requirements

* Built `exert` CLI binary (`cargo build --profile release-fast` or a downloaded release binary).
* POSIX `sh` environment (`run.sh` invokes standard shell commands).

## How to Run

```sh
# From repo root (passing the built binary path):
./examples/cli-fsa/run.sh ./target/release-fast/exert
```

## What It Demonstrates

1. **Static validation (`exert -n`):** Verifies schema syntax, unique IDs, DAG acyclicity, and FSA edge targets with zero command execution.
2. **Read-only FSA probe (`-s draft`):** Evaluates Phase-1 gates and returns `{ "passable": [...], "blocked": {...}, "stage_ms": {...} }` without running Phase-2 effects.
3. **Dry-run step (`-s draft -e submit --dry-run`):** Validates the chosen transition (`edge.start_review` -> `review`) while skipping `tool.notify`.
4. **Live two-phase step (`-s draft -e submit`):** Executes Phase-1 gates and commits Phase-2 `effects` (`tool.notify`), returning `{ "data": { "to": "review", "effects": { "tool.notify": { "notified": true } }, ... } }`.

## Pros & Cons

* **Pros:** Zero application code; every gate/tool is any existing CLI tool returning JSON; composes cleanly with `jq`, Makefiles, and CI runners; supports `-F` tag filtering, continuous `-j <N>` dispatch, `--limit` tag caps, and `--progress`.
* **Cons:** Each `cmd` node spawns an OS subprocess (millisecond overhead vs. microsecond in-process calls); stdout/stderr formatting relies on child processes speaking JSON or exit codes.

## Limitations

* Stateless between CLI invocations — the caller (or wrapper script) persists the current FSA `state` string between transitions.
* Requires host tools referenced in `cmd` arrays to be installed in `PATH` (or relative to `meta.root`).
