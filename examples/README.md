# exert v0.5.0 Examples

Runnable examples covering the four release & runtime surfaces:

- **`cli-fsa/`** — CLI binary workflow validation, FSA probe/dry-run/step, and `exert conv` export.
- **`rust-lib/`** — In-process `lite` Sans-I/O embedding (`Canon::parse_sources` + `Session::step` / `next_action` / `resume`) with custom `op` handlers.
- **`wasm-node/`** — Zero-dependency Node.js host driving `exert.wasm` over the packed `(ptr << 32) | len` `exert_call` coroutine ABI.
- **`mcp-serve/`** — Local MCP HTTP/SSE workbench with ACL/auth, optional `admin.min.html` UI addon, and OTLP telemetry tee.
