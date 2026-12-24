import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  createBlackjackTable,
  createExertClient,
  INITIAL_BANKROLL_CENTS,
  loadExertWasm,
  OVERLAY_CATALOG,
  verifyHandProof,
} from "./src/engine.js";
import { computePublicOdds, computeStrategyHint } from "./src/odds.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "../../..");
const wasmPath =
  process.env.EXERT_WASM_PATH ??
  (fs.existsSync(path.join(REPO_ROOT, "target/.cache/exert/bundle/exert.wasm"))
    ? path.join(REPO_ROOT, "target/.cache/exert/bundle/exert.wasm")
    : path.join(REPO_ROOT, "target/wasm32-unknown-unknown/release/exert.wasm"));

assert.ok(fs.existsSync(wasmPath), `Missing exert.wasm at ${wasmPath}; run 'make size' first.`);

const ruleFiles = new Map();
for (const name of ["base.jsonl", ...OVERLAY_CATALOG.map((o) => o.file)]) {
  ruleFiles.set(name, fs.readFileSync(path.join(__dirname, "rules", name), "utf8"));
}

const wasm = await loadExertWasm(fs.readFileSync(wasmPath));
const traceLog = [];
const client = createExertClient(wasm.instance, (entry) => traceLog.push(entry));
assert.equal(client.abiVersion().data?.abi, 2);

const table = createBlackjackTable(client, ruleFiles, { tableMode: "solo" });
table.initBaseline();

// 1. Insurance FoW: dealer Ace upcard -> hole card must remain "??" and absent from trace facts
let snap = await table.deal({ seed: "t_ins_fow", fixedTop: ["9S", "AS", "8H", "KD"] });
assert.equal(snap.state, "insurance_offer");
assert.equal(computePublicOdds(snap), null, "Hit/Stand odds must be null during insurance_offer");
assert.equal(computeStrategyHint(snap, null)?.event, "decline_insurance");
assert.deepEqual(snap.dealerCards, ["AS", "??"]);
assert.equal(snap.proof, null);
const latestProbe = traceLog[traceLog.length - 1];
assert.ok(
  !JSON.stringify(latestProbe.input).includes("KD"),
  "FoW leak: hidden hole card in trace!",
);
snap = table.act("buy_insurance");
assert.equal(snap.state, "settled");
assert.equal(snap.bankrollCents, INITIAL_BANKROLL_CENTS);
const p1 = await verifyHandProof(snap.proof, snap.commitSha256, ["9S", "AS", "8H", "KD"]);
assert.equal(p1.verified, true);

// 2. Vegas Strip S17 vs Downtown H17 on Dealer Soft 17 (A+6 vs Player 18)
table.resetAll();
snap = await table.deal({ seed: "t_s17", fixedTop: ["TS", "6H", "8D", "AC", "4S"] });
snap = table.act("stand");
assert.equal(snap.state, "settled");
assert.equal(snap.dealerTotal, 17);
assert.equal(snap.playerHands[0].outcome, "win");

table.resetAll();
table.setOverlays(["downtown-h17"]);
snap = await table.deal({ seed: "t_h17", fixedTop: ["TS", "6H", "8D", "AC", "4S"] });
snap = table.act("stand");
assert.equal(snap.state, "settled");
assert.equal(snap.dealerTotal, 21);
assert.equal(snap.playerHands[0].outcome, "lose");

// 3. Reno 9-11 Double overlay
table.resetAll();
table.setOverlays(["reno-double"]);
snap = await table.deal({ seed: "t_reno12", fixedTop: ["7S", "6D", "5H", "9C", "9S"] });
assert.equal(snap.probeEdges.find((e) => e.on === "double")?.errors?.[0]?.code, "E_RENO_DOUBLE");

// 4. Euro No-Hole-Card skips peek/insurance
table.resetAll();
table.setOverlays(["euro-no-hole"]);
snap = await table.deal({ seed: "t_enho", fixedTop: ["9S", "AS", "8H", "KD"] });
assert.equal(snap.state, "player_turn");
snap = table.act("stand");
assert.equal(snap.state, "settled");
assert.equal(snap.playerHands[0].outcome, "dealer_bj");

// 5. No-Surrender overlay locks Surrender via E_NODE_DISABLED; base Surrender works via turn_check
table.resetAll();
table.setOverlays(["no-surrender"]);
snap = await table.deal({ seed: "t_nosur", fixedTop: ["TS", "9H", "6D", "7C"] });
assert.equal(
  snap.probeEdges.find((e) => e.on === "surrender")?.errors?.[0]?.code,
  "E_NODE_DISABLED",
);

table.resetAll();
snap = await table.deal({ seed: "t_sur_ok", fixedTop: ["TS", "9H", "6D", "7C"] });
snap = table.act("surrender");
assert.equal(snap.state, "settled");
assert.equal(snap.bankrollCents, INITIAL_BANKROLL_CENTS - 1250);
assert.equal(
  (await verifyHandProof(snap.proof, snap.commitSha256, ["TS", "9H", "6D", "7C"])).verified,
  true,
);

// 5b. Public-only odds & hint verification (strictly FoW-pure) + stepDealer 1-by-1 mode
const stepTable = createBlackjackTable(client, ruleFiles, { tableMode: "solo", stepDealer: true });
stepTable.initBaseline();
let stepSnap = await stepTable.deal({ seed: "t_odds_step", fixedTop: ["KS", "8C", "8H", "9D"] });
assert.equal(stepSnap.state, "player_turn");
const odds18 = computePublicOdds(stepSnap);
assert.ok(
  odds18 &&
    odds18.standWinPct > odds18.standLosePct &&
    odds18.standWinPct + odds18.standPushPct > 65 &&
    odds18.standWinPct + odds18.standPushPct + odds18.standLosePct === 100,
);
assert.ok(odds18.hitBustPct > 70);
const hint18 = computeStrategyHint(stepSnap, odds18);
assert.equal(hint18?.event, "stand");
stepSnap = stepTable.act("stand");
assert.equal(
  stepSnap.state,
  "dealer_turn",
  "stepDealer mode must pause at dealer_turn right after hole reveal",
);
assert.equal(stepSnap.dealerRevealed, true);
stepSnap = stepTable.stepDealerOnce();
assert.equal(stepSnap.state, "settled");
assert.equal(stepSnap.stats.wins, 1);

// 6. Negative cross-kind override -> E_OVERLAY_KIND fail-closed
table.resetAll();
snap = table.toggleOverlay("bad-kind-override");
assert.equal(snap.loadError?.code, "E_OVERLAY_KIND");
assert.equal(snap.probeEdges.length, 0);

// 7. 200-hand fuzzer: 100 Solo hands + 100 3-Seat (Ada + You + Max) hands verifying per-seat conservation & SHA-256
let verifiedHands = 0;
let splitCount = 0;
for (const mode of /** @type {const} */ (["solo", "three"])) {
  table.resetAll();
  table.setTableMode(mode);
  for (let i = 0; i < 100; i += 1) {
    if (table.getPublicSnapshot().bankrollCents < 10000) table.rebuy();
    const beforeMap = new Map(table.getPublicSnapshot().seats.map((s) => [s.id, s.bankrollCents]));
    const endSnap = await table.playBotHand({ seed: `fuzz_${mode}_${i}` });
    assert.equal(endSnap.state, "settled", `${mode} hand ${i} did not settle`);
    for (const s of endSnap.seats) {
      const before = beforeMap.get(s.id) ?? 0;
      const rebuyDelta =
        s.owner === "ai" && before < s.defaultBetCents * 2 ? INITIAL_BANKROLL_CENTS : 0;
      assert.equal(
        s.bankrollCents - (before + rebuyDelta),
        s.roundPayoutCents - s.roundStakedCents,
        `Bankroll conservation violated for ${s.id} on ${mode} hand ${i}`,
      );
    }
    if (endSnap.playerHands.length > endSnap.seats.length) splitCount += 1;
    const observed = [...endSnap.dealerCards, ...endSnap.playerHands.flatMap((h) => h.cards)];
    const proofRes = await verifyHandProof(endSnap.proof, endSnap.commitSha256, observed);
    assert.equal(proofRes.verified, true, `SHA-256 verification failed on ${mode} hand ${i}`);
    verifiedHands += 1;
  }
}

console.log(
  JSON.stringify({
    ok: true,
    wasm_bytes: wasm.byteLength,
    fuzzed_hands: verifiedHands,
    splits_observed: splitCount,
    verified: [
      "abi_v2",
      "insurance_fow_no_leak",
      "s17_vs_h17_overlay",
      "reno_9_11_double_overlay",
      "euro_no_hole_overlay",
      "no_surrender_E_NODE_DISABLED",
      "surrender_via_turn_check",
      "bad_kind_E_OVERLAY_KIND",
      "200_hand_solo_and_3seat_conservation_and_sha256_proof",
    ],
  }),
);
