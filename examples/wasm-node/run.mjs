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
const OP_CLEAR = 7;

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

function driveStep(req, handleOp) {
  let out = callRaw(OP_STEP, JSON.stringify(req));
  while (true) {
    const callReq = out.call ?? out.Call?.call ?? out.data?.call;
    if (!callReq) break;
    const envelope = handleOp(callReq);
    out = callRaw(OP_RESUME, JSON.stringify({ id: callReq.id, envelope }));
  }
  return out.result ?? out.Done?.result ?? out;
}

assert.equal(callRaw(OP_ABI_VERSION, "").data.abi, 2);

// 1. Canonical happy-path FSA transition
const jsonl = [
  JSON.stringify({ $schema: "../../schemas/exert.v1.json", kind: "meta", root: "." }),
  JSON.stringify({ kind: "fact", id: "ctx", default: { role: "reviewer" } }),
  JSON.stringify({ kind: "gate", id: "gate_role", op: "is_reviewer", args: ["$ctx"] }),
  JSON.stringify({
    kind: "edge",
    id: "edge_go",
    from: "idle",
    on: "start",
    to: "active",
    gates: ["gate_role"],
    effects: [],
  }),
].join("\n");

const loaded = callRaw(OP_LOAD, jsonl);
assert.ok(loaded.data?.fingerprint, `OP_LOAD failed: ${JSON.stringify(loaded)}`);
assert.ok(callRaw(OP_VALIDATE, "").data, "OP_VALIDATE failed");

const result = driveStep(
  {
    state: "idle",
    event: "start",
    facts: { ctx: { role: "reviewer" } },
    dry_run: false,
  },
  (callReq) => {
    const args = callReq.handler?.args ?? callReq.handler?.Op?.args ?? [];
    return args[0]?.role === "reviewer"
      ? { data: { allowed: true } }
      : { errors: [{ code: "E_DENIED", msg: ["reviewer role required"] }] };
  },
);
assert.equal(result.data?.to, "active", `Unexpected transition result: ${JSON.stringify(result)}`);

// 2. Cross-transport parity: same-kind override, DisabledPass, DisabledReject, E_FACT_MISSING
const parityJsonl = [
  JSON.stringify({ kind: "meta", root: "." }),
  JSON.stringify({ kind: "fact", id: "tier", default: "free" }),
  JSON.stringify({ kind: "fact", id: "tier", override: true, default: "pro" }),
  JSON.stringify({ kind: "fact", id: "missing_fact" }),
  JSON.stringify({ kind: "gate", id: "g_pass", enabled: false, on_disabled: "pass", op: "noop" }),
  JSON.stringify({ kind: "gate", id: "g_reject", enabled: false, on_disabled: "reject", op: "noop" }),
  JSON.stringify({ kind: "gate", id: "g_req", op: "echo_arg", args: ["$missing_fact"] }),
  JSON.stringify({ kind: "gate", id: "g_tier", op: "check_tier", args: ["$tier"] }),
  JSON.stringify({
    kind: "edge",
    id: "e_waived",
    from: "s0",
    on: "go_waived",
    to: "s_waived",
    gates: ["g_pass", "g_tier"],
    effects: [],
  }),
  JSON.stringify({
    kind: "edge",
    id: "e_blocked",
    from: "s0",
    on: "go_blocked",
    to: "s_blocked",
    gates: ["g_reject"],
    effects: [],
  }),
  JSON.stringify({
    kind: "edge",
    id: "e_missing",
    from: "s0",
    on: "go_missing",
    to: "s_missing",
    gates: ["g_req"],
    effects: [],
  }),
].join("\n");

assert.ok(callRaw(OP_LOAD, parityJsonl).data?.fingerprint);
const validParity = callRaw(OP_VALIDATE, "");
assert.ok(validParity.data, `OP_VALIDATE parity failed: ${JSON.stringify(validParity)}`);

const waived = driveStep(
  { state: "s0", event: "go_waived", facts: {}, dry_run: false },
  (callReq) => {
    const args = callReq.handler?.args ?? [];
    assert.equal(args[0], "pro", "same-kind override must replace default fact");
    return { data: { tier: args[0] } };
  },
);
assert.equal(waived.data?.to, "s_waived");
assert.deepEqual(waived.data?.waived, ["g_pass"]);

const blocked = driveStep(
  { state: "s0", event: "go_blocked", facts: {}, dry_run: false },
  () => ({ data: {} }),
);
assert.equal(blocked.errors?.[0]?.code, "E_NODE_DISABLED");

const missing = driveStep(
  { state: "s0", event: "go_missing", facts: {}, dry_run: false },
  () => ({ data: {} }),
);
assert.equal(missing.errors?.[0]?.code, "E_FACT_MISSING");

// 3. Cross-kind override must fail closed with E_OVERLAY_KIND in wasm32
const badKind = [
  JSON.stringify({ kind: "fact", id: "clash", default: 1 }),
  JSON.stringify({ kind: "gate", id: "clash", override: true, op: "noop" }),
].join("\n");
const badLoaded = callRaw(OP_LOAD, badKind);
assert.equal(badLoaded.errors?.[0]?.code, "E_OVERLAY_KIND");

assert.ok(callRaw(OP_CLEAR, "").data);
console.log(JSON.stringify(result));
