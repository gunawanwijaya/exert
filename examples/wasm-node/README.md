# `wasm-node` — Zero-Dependency Node.js Host Over `exert.wasm`

Demonstrates driving the compiled `wasm32-unknown-unknown` `exert.wasm` binary directly from standard Node.js `WebAssembly.instantiate` (zero npm packages) using the packed `(ptr << 32) | len` `exert_call` coroutine ABI (`WASM_ABI_VERSION = 2`).

## Requirements

* `wasm32-unknown-unknown` Rust target and built `target/.cache/exert/bundle/exert.wasm` (`make size` or `cargo rustc --lib --release --no-default-features --features ffi --target wasm32-unknown-unknown --crate-type cdylib`).
* Node.js >= 20 (`WebAssembly` + `BigInt`).

## How to Run

```sh
# 1. Build exert.wasm (if not already staged by make size)
make size

# 2. Run the zero-dep Node host
node examples/wasm-node/run.mjs
```

Expected output:

```json
{
  "data": {
    "dry_run": false,
    "edge": "edge_go",
    "effects": {},
    "from": "idle",
    "on": "start",
    "to": "active",
    "waived": []
  }
}
```

## How It Works

The host allocates UTF-8 JSON buffers via guest `alloc(len)`, calls `exert_call(op, ptr, len)` across `OP_LOAD` -> `OP_VALIDATE` -> `OP_STEP` -> `OP_RESUME` -> `OP_CLEAR`, unpacks `(out_ptr << 32) | out_len` from the `BigInt` return value, reads the UTF-8 JSON envelope, and calls `dealloc(out_ptr, out_len)`.

## Pros & Cons

* **Pros:** Runs the exact same Rust DAG/FSA engine in Node.js, Deno, browsers, and Cloudflare Workers with zero native addon compilation (`node-gyp`) and sandboxed linear memory (~382 KB raw / ~127 KB gzip).
* **Cons:** Every coroutine hop copies UTF-8 JSON across WASM linear memory; host must explicitly manage `alloc`/`dealloc` pairs (or wrap them in a small helper like `run.mjs`).

## Limitations

* Each WASM instance holds one active canon/session realm at a time — instantiate multiple `WebAssembly.Instance` objects for concurrent multi-tenant evaluation.
* No direct OS/subprocess access inside WASM; all `op` execution is delegated back to the JS host.
