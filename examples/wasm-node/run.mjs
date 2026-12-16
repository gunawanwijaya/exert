import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

const wasmPath =
  process.env.EXERT_WASM_PATH ??
  path.resolve("target/wasm32-unknown-unknown/release/exert.wasm");

if (!fs.existsSync(wasmPath)) {
  console.error(`Missing wasm artifact at ${wasmPath}. Run 'make size' first.`);
  process.exit(1);
}

const OP_ABI_VERSION = 0;
const OP_LOAD = 1;
const OP_VALIDATE = 2;
const OP_STEP = 5;
const OP_RESUME = 6;

const bytes = fs.readFileSync(wasmPath);
const { instance } = await WebAssembly.instantiate(bytes, {});
const { memory, alloc, dealloc, exert_call } = instance.exports;
const encoder = new TextEncoder();
const decoder = new TextDecoder();

function callRaw(opcode, textInput) {
  const raw = encoder.encode(textInput);
  const inPtr = raw.length > 0 ? alloc(raw.length) : 0;
  if (raw.length > 0) {
    new Uint8Array(memory.buffer, inPtr, raw.length).set(raw);
  }

  const packed = BigInt(exert_call(opcode, inPtr, raw.length));
  if (raw.length > 0) dealloc(inPtr, raw.length);

  const outPtr = Number((packed >> 32n) & 0xffffffffn);
  const outLen = Number(packed & 0xffffffffn);
  const outBytes = new Uint8Array(memory.buffer, outPtr, outLen).slice();
  if (outLen > 0) dealloc(outPtr, outLen);

  return JSON.parse(decoder.decode(outBytes));
}

const jsonl = [
  JSON.stringify({ $schema: "../../schemas/exert.v1.json", kind: "meta", root: "." }),
  JSON.stringify({ kind: "fact", id: "ctx", default: { role: "reviewer" } }),
  JSON.stringify({ kind: "gate", id: "gate.role", op: "is_reviewer", args: ["$ctx"] }),
  JSON.stringify({ kind: "edge", id: "edge.go", from: "idle", on: "start", to: "active", gates: ["gate.role"], effects: [] }),
].join("\n");

assert.equal(callRaw(OP_ABI_VERSION, "").data.abi, 2);

const loaded = callRaw(OP_LOAD, jsonl);
assert.ok(loaded.data?.fingerprint, `OP_LOAD failed: ${JSON.stringify(loaded)}`);

const valid = callRaw(OP_VALIDATE, "");
assert.ok(valid.data, `OP_VALIDATE failed: ${JSON.stringify(valid)}`);

let out = callRaw(
  OP_STEP,
  JSON.stringify({
    state: "idle",
    event: "start",
    facts: { ctx: { role: "reviewer" } },
    dry_run: false,
  }),
);

while (true) {
  const callReq = out.call ?? out.Call?.call ?? out.data?.call;
  if (!callReq) break;

  const args = callReq.handler?.args ?? callReq.handler?.Op?.args ?? [];
  const approved = args[0]?.role === "reviewer";
  out = callRaw(
    OP_RESUME,
    JSON.stringify({
      id: callReq.id,
      envelope: approved
        ? { data: { allowed: true } }
        : { errors: [{ code: "E_DENIED", msg: ["reviewer role required"] }] },
    }),
  );
}

const result = out.result ?? out.Done?.result ?? out;
assert.equal(result.data?.to, "active", `Unexpected transition result: ${JSON.stringify(out)}`);
console.log(JSON.stringify(result, null, 2));
