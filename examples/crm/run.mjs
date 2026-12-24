import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  composeCanon,
  composeCanonWithMap,
  createCrmHost,
  createExertClient,
  DEFAULT_FACTS,
  loadExertWasm,
  normalizeProbe,
  parseCanonMeta,
  runAiSdrScenario,
} from "./src/engine.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "../..");

const wasmPath =
  process.env.EXERT_WASM_PATH ??
  (fs.existsSync(path.join(REPO_ROOT, "target/.cache/exert/bundle/exert.wasm"))
    ? path.join(REPO_ROOT, "target/.cache/exert/bundle/exert.wasm")
    : path.join(REPO_ROOT, "target/wasm32-unknown-unknown/release/exert.wasm"));

assert.ok(fs.existsSync(wasmPath), `Missing exert.wasm at ${wasmPath}; run 'make size' first.`);

const readRule = (name) => fs.readFileSync(path.join(__dirname, "rules", name), "utf8");
const base = readRule("base.jsonl");
const euGdpr = readRule("eu-gdpr.jsonl");
const execWaiver = readRule("exec-waiver.jsonl");
const quarterFreeze = readRule("quarter-freeze.jsonl");
const badKind = readRule("bad-kind-override.jsonl");

const wasm = await loadExertWasm(fs.readFileSync(wasmPath));
const traceLog = [];
const client = createExertClient(wasm.instance, (entry) => traceLog.push(entry));
const host = createCrmHost();

// 1. ABI v2 & Base Canon Load + Validate
assert.equal(client.abiVersion().data?.abi, 2);
const baseLoaded = client.load(base);
assert.ok(baseLoaded.data?.fingerprint, `base load failed: ${JSON.stringify(baseLoaded)}`);
assert.ok(client.validate().data, "base validate failed");

// 2. OP_PROBE on draft with default low-risk facts -> both submit_legal & fast_track_close pass
const meta = parseCanonMeta(base);
const p0 = normalizeProbe(
  client.probe({ state: "draft", event: null, facts: DEFAULT_FACTS }, host.handleOp),
  meta.edges,
  "draft",
);
assert.equal(p0.find((e) => e.on === "fast_track_close")?.passable, true);
assert.equal(p0.find((e) => e.on === "submit_legal")?.passable, true);

// 3. AI SDR guardrail scenario: blocked on fast_track_close -> probes -> dry-run -> commits legal_review
const sdr = runAiSdrScenario(client, host, DEFAULT_FACTS);
assert.equal(sdr.steps[0].status, "blocked");
assert.equal(sdr.nextState, "legal_review");

// 4. EU GDPR overlay blocks approve_legal until dpa_signed=true
const gdprCanon = composeCanon(base, [euGdpr]);
assert.ok(client.load(gdprCanon).data?.fingerprint);
const blockedLegal = client.step(
  {
    state: "legal_review",
    event: "approve_legal",
    facts: { ...DEFAULT_FACTS, region: "EU", dpa_signed: false },
    dry_run: false,
  },
  host.handleOp,
);
assert.equal(blockedLegal.errors?.[0]?.code, "E_DPA_REQUIRED");

const okLegal = client.step(
  {
    state: "legal_review",
    event: "approve_legal",
    facts: { ...DEFAULT_FACTS, region: "EU", dpa_signed: true },
    dry_run: false,
  },
  host.handleOp,
);
assert.equal(okLegal.data?.to, "deal_desk");

// 5. Exec Waiver overlay disables g_margin_floor with on_disabled="pass" -> data.waived
const waiverCanon = composeCanon(base, [execWaiver]);
assert.ok(client.load(waiverCanon).data?.fingerprint);
const waivedClose = client.step(
  {
    state: "deal_desk",
    event: "close_won",
    facts: { ...DEFAULT_FACTS, discount_pct: 35 },
    dry_run: false,
  },
  host.handleOp,
);
assert.equal(waivedClose.data?.to, "closed_won");
assert.deepEqual(waivedClose.data?.waived, ["g_margin_floor"]);

// 6. Phase-2 fault_to compensation on simulated provisioning outage
const faulted = client.step(
  {
    state: "closed_won",
    event: "provision",
    facts: { ...DEFAULT_FACTS, sim_outage: true },
    dry_run: false,
  },
  host.handleOp,
);
assert.equal(faulted.data?.faulted, true);
assert.equal(faulted.data?.to, "rollback_hold");
assert.equal(faulted.data?.errors?.[0]?.code, "E_PROVISION_OUTAGE");

// 7. Quarter-End Freeze state circuit-breaker -> E_STATE_DISABLED
const freezeCanon = composeCanon(base, [quarterFreeze]);
assert.ok(client.load(freezeCanon).data?.fingerprint);
const frozenClose = client.step(
  { state: "deal_desk", event: "close_won", facts: DEFAULT_FACTS, dry_run: false },
  host.handleOp,
);
assert.equal(frozenClose.errors?.[0]?.code, "E_STATE_DISABLED");

// 8. Negative cross-kind override -> E_OVERLAY_KIND at OP_LOAD
const badRes = client.load(composeCanon(base, [badKind]));
assert.equal(badRes.errors?.[0]?.code, "E_OVERLAY_KIND");

// 9. Tag-filtered OP_CHECK on base canon
assert.ok(client.load(base).data?.fingerprint);
const checkRes = client.check(
  { targets: [], filters: ["tier=compliance"], facts: DEFAULT_FACTS },
  host.handleOp,
);
assert.deepEqual(checkRes.data?.passed?.sort(), ["g_dpa_policy", "g_security_pass"]);

const mapped = composeCanonWithMap([
  { file: "base.jsonl", content: base },
  { file: "exec-waiver.jsonl", content: execWaiver },
]);
const marginLoc = mapped.recordMap.get("g_margin_floor");
assert.equal(marginLoc?.file, "exec-waiver.jsonl");
assert.equal(marginLoc?.fileLine, 1);
assert.equal(marginLoc?.overridden, true);
const waiverSha = client.load(mapped.text).data?.fingerprint;
assert.ok(waiverSha && waiverSha !== baseLoaded.data?.fingerprint, "Overlay must alter Canon SHA");

assert.ok(
  traceLog.some((t) => t.opName === "OP_STEP" && t.resumes.length > 0),
  "grouped_trace_resumes",
);
assert.equal(client.clear().data, true);
console.log(
  JSON.stringify({
    ok: true,
    wasm_bytes: wasm.byteLength,
    traced_calls: traceLog.length,
    verified: [
      "abi_v2",
      "probe_masking",
      "ai_sdr_self_correction",
      "eu_gdpr_overlay",
      "exec_waiver_on_disabled_pass",
      "phase2_fault_to_rollback",
      "quarter_freeze_state_breaker",
      "bad_kind_E_OVERLAY_KIND",
      "op_check_tag_filter",
    ],
  }),
);
