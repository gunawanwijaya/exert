import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  computePlayerHint,
  createExertClient,
  createRummyTable,
  loadExertWasm,
  OVERLAY_CATALOG,
  primaryEatError,
  REMI_INDONESIA_OVERLAYS,
  verifyRoundProof,
} from "./src/engine.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const WASM_PATH = path.resolve(__dirname, "../../../target/.cache/exert/bundle/exert.wasm");

function loadRuleFiles() {
  const map = new Map();
  for (const name of ["base.jsonl", ...OVERLAY_CATALOG.map((o) => o.file)]) {
    map.set(name, fs.readFileSync(path.join(__dirname, "rules", name), "utf8"));
  }
  return map;
}

function assertNoFowLeak(table, label) {
  const snap = table.getPublicSnapshot();
  const sec = table.debugInspectSecrets();
  assert.equal(sec.totalCardCount, 52, `${label}: 52-card conservation broken`);
  if (snap.state === "settled" || snap.state === "ready") return;
  assert.equal(snap.proof, null, `${label}: proof must stay null mid-round`);
  const ser = JSON.stringify(snap);
  assert.equal(ser.includes(sec.seed), false, `${label}: seed leaked`);
  for (const c of sec.stock)
    assert.equal(ser.includes(`"${c}"`), false, `${label}: stock ${c} leaked`);
  for (const c of sec.aiHands)
    assert.equal(ser.includes(`"${c}"`), false, `${label}: AI ${c} leaked`);
  if (snap.rules.digMode === "off") {
    for (const c of sec.buriedDiscards)
      assert.equal(ser.includes(`"${c}"`), false, `${label}: buried ${c} leaked`);
  }
}

async function main() {
  assert.ok(fs.existsSync(WASM_PATH), "Missing exert.wasm");
  const wasmBytes = fs.readFileSync(WASM_PATH);
  const wasm = await loadExertWasm(wasmBytes);
  const client = createExertClient(wasm.instance);
  assert.equal(client.abiVersion().data.abi, 2);

  const table = createRummyTable(client, loadRuleFiles(), { seatCount: 4, activeOverlays: [] });
  table.initBaseline();
  assert.equal(table.reloadCanon(), true);

  await table.deal({
    seed: "classic-1",
    fixedTop: [
      "AS",
      "4H",
      "4D",
      "5C",
      "2S",
      "5H",
      "6D",
      "7C",
      "3S",
      "7H",
      "8D",
      "9C",
      "9H",
      "8H",
      "TD",
      "JC",
      "TH",
      "2H",
      "JD",
      "QC",
      "JH",
      "3H",
      "QD",
      "KC",
      "9D",
      "KH",
      "2D",
      "2C",
      "TS",
    ],
  });
  assertNoFowLeak(table, "classic");
  assert.equal(
    table.getPublicSnapshot().probeEdges.find((e) => e.on === "draw_stock")?.passable,
    true,
  );
  assert.equal(table.act("draw_stock").ok, true);
  assert.equal(table.act("meld", { cards: ["AS", "2S", "3S"] }).ok, true);
  assert.equal(table.act("meld", { cards: ["9H", "TH", "JH"] }).ok, true);

  table.setOverlays([...REMI_INDONESIA_OVERLAYS]);
  await table.deal({
    seed: "remi-bands",
    fixedTop: [
      "AS",
      "4H",
      "4D",
      "5C",
      "2S",
      "5H",
      "6D",
      "7C",
      "3S",
      "7H",
      "8D",
      "9C",
      "9S",
      "8H",
      "TD",
      "JC",
      "TS",
      "9H",
      "JD",
      "QC",
      "JS",
      "TH",
      "QD",
      "KC",
      "8S",
      "JH",
      "2D",
      "2C",
      "QS",
    ],
  });
  assert.equal(table.act("draw_stock").ok, true);
  assert.equal(table.act("meld", { cards: ["AS", "2S", "3S"] }).error?.code, "E_ACE_LOW_FORBIDDEN");
  assert.equal(table.act("meld", { cards: ["9S", "TS", "JS"] }).error?.code, "E_RUN_CROSS_BAND");
  assert.equal(table.act("meld", { cards: ["8S", "9S", "TS"] }).ok, true);
  assert.equal(table.act("layoff", { cards: ["JS"] }).error?.code, "E_RUN_CROSS_BAND");

  table.setOverlays([...REMI_INDONESIA_OVERLAYS]);
  await table.deal({
    seed: "remi-4a",
    fixedTop: [
      "AS",
      "3H",
      "4D",
      "5C",
      "AH",
      "4H",
      "6D",
      "7C",
      "AC",
      "5H",
      "8D",
      "9C",
      "AD",
      "6H",
      "TD",
      "JC",
      "7H",
      "2H",
      "JD",
      "QC",
      "7D",
      "8H",
      "QD",
      "KC",
      "7S",
      "TH",
      "2D",
      "2C",
      "9S",
    ],
  });
  assert.equal(table.act("draw_stock").ok, true);
  assert.equal(table.act("meld", { cards: ["AS", "AH", "AC"] }).error?.code, "E_NEED_PURE_SERI");
  assert.equal(table.act("meld", { cards: ["7H", "7D", "7S"] }).error?.code, "E_NEED_PURE_SERI");
  assert.equal(table.act("meld", { cards: ["AS", "AH", "AC", "AD"] }).ok, true);
  assert.equal(table.getPublicSnapshot().humanHasPureSeri, true);
  assert.equal(table.getPublicSnapshot().seats[0].roundMeldPts, 60);
  assert.equal(table.act("meld", { cards: ["7H", "7D", "7S"] }).ok, true);

  table.setOverlays([...REMI_INDONESIA_OVERLAYS]);
  await table.deal({
    seed: "wajib-seri",
    fixedTop: [
      "9H",
      "2H",
      "4D",
      "5C",
      "9D",
      "3H",
      "6D",
      "7C",
      "3C",
      "5H",
      "8D",
      "9C",
      "4C",
      "6H",
      "TD",
      "JC",
      "2S",
      "7H",
      "JD",
      "QC",
      "6S",
      "8H",
      "QD",
      "KC",
      "KD",
      "TH",
      "2D",
      "2C",
      "9S",
    ],
  });
  assert.equal(table.act("eat_discard", { pickDepth: 1 }).error?.code, "E_NEED_PURE_SERI");

  table.setSeatCount(2);
  table.setOverlays([]);
  await table.deal({
    seed: "dig-off",
    fixedTop: [
      "9H",
      "2C",
      "3D",
      "4C",
      "5D",
      "7C",
      "7D",
      "TC",
      "9D",
      "KC",
      "2S",
      "3S",
      "4S",
      "5S",
      "6S",
      "JS",
      "8S",
      "4D",
      "TS",
      "TD",
      "7H",
      "8H",
      "QC",
    ],
  });
  assert.equal(table.act("draw_stock").ok, true);
  assert.equal(table.act("discard", { cards: ["8H"] }).ok, true);
  assert.equal(table.stepAi().ok, true);
  while (table.getPublicSnapshot().activeIsAi && table.getPublicSnapshot().state === "meld_phase")
    assert.equal(table.stepAi().ok, true);
  const depth7H = table.debugInspectSecrets().buriedDiscards.length + 1;
  assert.equal(
    table.act("eat_discard", { pickDepth: depth7H }).error?.code,
    "E_STACK_DIG_DISABLED",
  );
  table.setDigMode("strict");
  assert.equal(table.act("eat_discard", { pickDepth: depth7H }).error?.code, "E_TARGET_UNMELDABLE");

  table.setSeatCount(2);
  table.setOverlays(["stack-dig"]);
  await table.deal({
    seed: "dig-two",
    fixedTop: [
      "5H",
      "2C",
      "6H",
      "4C",
      "9H",
      "7C",
      "7D",
      "TC",
      "9D",
      "KC",
      "2S",
      "3S",
      "4S",
      "5S",
      "6S",
      "JS",
      "8S",
      "4D",
      "TS",
      "TD",
      "7H",
      "8H",
      "QC",
    ],
  });
  assert.equal(table.act("draw_stock").ok, true);
  assert.equal(table.act("discard", { cards: ["8H"] }).ok, true);
  assert.equal(table.stepAi().ok, true);
  while (table.getPublicSnapshot().activeIsAi && table.getPublicSnapshot().state === "meld_phase")
    assert.equal(table.stepAi().ok, true);
  assert.equal(
    table.act("eat_discard", { pickDepth: table.getPublicSnapshot().discardPile.length }).ok,
    true,
  );
  assert.equal(table.act("meld", { cards: ["7H", "8H", "9H"] }).error?.code, "E_NEED_TWO_IN_HAND");
  assert.equal(table.act("meld", { cards: ["5H", "6H", "7H"] }).ok, true);

  table.setSeatCount(2);
  table.setOverlays(["no-rediscard"]);
  await table.deal({ seed: "rediscard" });
  const topCard = table.getPublicSnapshot().topDiscard;
  assert.equal(table.act("eat_discard", { pickDepth: 1 }).ok, true);
  assert.equal(table.act("discard", { cards: [topCard] }).error?.code, "E_NO_REDISCARD");

  // A. Dasar Seri Ace Discard Lock + No Middle Pick top-eat
  table.setSeatCount(4);
  table.setOverlays([...REMI_INDONESIA_OVERLAYS]);
  await table.deal({
    seed: "edge-ace-lock",
    fixedTop: [
      "AS",
      "3H",
      "4H",
      "2D",
      "JH",
      "4D",
      "6D",
      "8H",
      "KH",
      "5C",
      "7C",
      "9D",
      "5H",
      "6C",
      "8D",
      "QC",
      "6H",
      "7D",
      "9C",
      "KC",
      "2C",
      "8C",
      "TD",
      "2S",
      "3D",
      "TC",
      "JC",
      "3S",
      "QH",
      "7H",
    ],
  });
  assert.equal(table.act("eat_discard", { pickDepth: 1 }).error?.code, "E_NO_MIDDLE_PICK");
  assert.equal(table.act("draw_stock").ok, true);
  assert.equal(table.act("discard", { cards: ["AS"] }).error?.code, "E_NO_ACE_DISCARD_BEFORE_SERI");
  assert.equal(table.act("meld", { cards: ["5H", "6H", "7H"] }).ok, true);
  assert.equal(table.act("discard", { cards: ["AS"] }).ok, true);

  // B. Dig [7H, QH, <Ada>]: QH middle rejected; 7H edge allowed; scooped QH melds after 7H; AS unlocked
  table.setSeatCount(2);
  table.setOverlays([...REMI_INDONESIA_OVERLAYS]);
  await table.deal({
    seed: "dig-edge-then-scoop",
    fixedTop: [
      "5H",
      "2S",
      "6H",
      "4C",
      "JH",
      "6C",
      "KH",
      "8C",
      "AS",
      "TS",
      "3C",
      "JD",
      "7D",
      "QD",
      "9D",
      "KC",
      "7C",
      "2D",
      "9S",
      "5D",
      "7H",
      "QH",
      "8H",
    ],
  });
  assert.equal(table.act("draw_stock").ok, true);
  assert.equal(table.act("discard", { cards: ["QH"] }).ok, true);
  assert.equal(table.stepAi().ok, true);
  while (table.getPublicSnapshot().activeIsAi && table.getPublicSnapshot().state === "meld_phase")
    assert.equal(table.stepAi().ok, true);
  const digLen = table.getPublicSnapshot().discardPile.length;
  assert.equal(table.act("eat_discard", { pickDepth: digLen - 1 }).error?.code, "E_NO_MIDDLE_PICK");
  assert.equal(table.act("eat_discard", { pickDepth: digLen }).ok, true);
  assert.equal(table.act("meld", { cards: ["JH", "QH", "KH"] }).error?.code, "E_MELD_EATEN_FIRST");
  assert.equal(table.act("meld", { cards: ["5H", "6H", "7H"] }).ok, true);
  assert.equal(table.act("meld", { cards: ["JH", "QH", "KH"] }).ok, true);
  assert.equal(table.act("discard", { cards: ["AS"] }).ok, true);

  // C. 4-card split: eat KS with JS,QS,AS -> J-Q-K-A blocked; J-Q-K + layoff A allowed
  table.setSeatCount(4);
  table.setOverlays([...REMI_INDONESIA_OVERLAYS]);
  await table.deal({
    seed: "edge-4card-split",
    fixedTop: [
      "JS",
      "3H",
      "5H",
      "2D",
      "QS",
      "4H",
      "6H",
      "7H",
      "AS",
      "5C",
      "6D",
      "8H",
      "2C",
      "6C",
      "8D",
      "9D",
      "3D",
      "7D",
      "9C",
      "QC",
      "4D",
      "8C",
      "TD",
      "KC",
      "7C",
      "TC",
      "JC",
      "2S",
      "KS",
    ],
  });
  assert.equal(table.act("eat_discard", { pickDepth: 1 }).ok, true);
  assert.equal(table.act("discard", { cards: ["2C"] }).error?.code, "E_MUST_MELD_EATEN");
  assert.equal(
    table.act("meld", { cards: ["JS", "QS", "KS", "AS"] }).error?.code,
    "E_NO_MIDDLE_PICK",
  );
  assert.equal(table.act("meld", { cards: ["JS", "QS", "KS"] }).ok, true);
  assert.equal(table.act("layoff", { cards: ["AS"] }).ok, true);

  // D. Standalone no-middle-pick enforces Wajib Turun (cannot bypass by toggling wajib-turun off)
  table.setSeatCount(4);
  table.setOverlays(["no-middle-pick"]);
  await table.deal({
    seed: "mid-pick-wajib",
    fixedTop: [
      "JS",
      "3H",
      "5H",
      "2D",
      "QS",
      "4H",
      "6H",
      "7H",
      "AS",
      "5C",
      "6D",
      "8H",
      "2C",
      "6C",
      "8D",
      "9D",
      "3D",
      "7D",
      "9C",
      "QC",
      "4D",
      "8C",
      "TD",
      "KC",
      "7C",
      "TC",
      "JC",
      "2S",
      "KS",
    ],
  });
  assert.equal(table.act("eat_discard", { pickDepth: 1 }).ok, true);
  assert.equal(table.act("discard", { cards: ["2C"] }).error?.code, "E_MUST_MELD_EATEN");

  // E. Regression: hand 2H & 4H with 3H on Discard must block E_NO_MIDDLE_PICK AND hint draw_stock (never eat 3H)
  table.setSeatCount(4);
  table.setOverlays([...REMI_INDONESIA_OVERLAYS]);
  await table.deal({
    seed: "hint-2-4-mid",
    fixedTop: [
      "2H",
      "3S",
      "4S",
      "5S",
      "4H",
      "6S",
      "7S",
      "8S",
      "9C",
      "TC",
      "JC",
      "QC",
      "6D",
      "7D",
      "8D",
      "9D",
      "TD",
      "JD",
      "QD",
      "KD",
      "2C",
      "4C",
      "5C",
      "6C",
      "7C",
      "8C",
      "2D",
      "3D",
      "3H",
      "AS",
    ],
  });
  const midSnap = table.getPublicSnapshot();
  assert.ok(
    midSnap.banner.includes("Round #"),
    `Live round banner must update on deal (got: ${midSnap.banner})`,
  );
  const midEatProbe = midSnap.probeEdges.find((/** @type {any} */ e) => e.on === "eat_discard");
  assert.equal(
    primaryEatError(midEatProbe?.errors)?.code,
    "E_NO_MIDDLE_PICK",
    "OP_PROBE headline error must be E_NO_MIDDLE_PICK",
  );
  assert.equal(
    computePlayerHint(midSnap)?.event,
    "draw_stock",
    "Hint with 2H & 4H must NOT suggest eating 3H",
  );
  assert.equal(table.act("eat_discard", { pickDepth: 1 }).error?.code, "E_NO_MIDDLE_PICK");

  table.setOverlays(["bad-kind-override"]);
  assert.equal(table.getPublicSnapshot().loadError?.code, "E_OVERLAY_KIND");

  const configs = [
    { seats: 4, overlays: [...REMI_INDONESIA_OVERLAYS] },
    { seats: 3, overlays: [...REMI_INDONESIA_OVERLAYS] },
    { seats: 2, overlays: [...REMI_INDONESIA_OVERLAYS] },
    { seats: 2, overlays: [] },
  ];
  let totalDigs = 0;
  let totalMelds = 0;
  let totalCloses = 0;
  for (let i = 0; i < 200; i += 1) {
    const cfg = configs[i % configs.length];
    table.setSeatCount(cfg.seats);
    table.setOverlays(cfg.overlays);
    await table.deal({ seed: `fuzz-rummy-v2-${i}` });
    let g = 0;
    while (table.getPublicSnapshot().state !== "settled" && g < 300) {
      g += 1;
      if (g % 15 === 1) assertNoFowLeak(table, `fuzz_${i}_${g}`);
      const r = table.stepAnyBot();
      assert.equal(r.ok, true, `Fuzz ${i} step ${g}: ${JSON.stringify(r.error)}`);
      const fSnap = table.getPublicSnapshot();
      const anim = fSnap.lastAnim;
      if (fSnap.rules.dasarSeri && anim.kind === "discard" && anim.card[0] === "A") {
        const thrower = fSnap.seats.find((/** @type {any} */ x) => x.id === anim.seatId);
        assert.equal(thrower?.hasPureSeri, true, `Unopened seat discarded Ace in fuzz round ${i}`);
      }
      if (anim.kind === "eat_discard" && anim.count > 1) totalDigs += 1;
      if (anim.kind === "meld") totalMelds += 1;
    }
    const settled = table.getPublicSnapshot();
    assert.equal(settled.state, "settled");
    const observed = [
      ...settled.tableMelds.flatMap((/** @type {any} */ m) => m.cards),
      ...settled.discardPile,
      ...settled.seats.flatMap((/** @type {any} */ x) => x.revealedCards ?? []),
    ];
    assert.equal(
      (await verifyRoundProof(settled.proof, settled.commitSha256, observed)).verified,
      true,
    );
    if (settled.seats.some((/** @type {any} */ x) => x.cardCount === 0)) totalCloses += 1;
  }
  console.log(
    JSON.stringify({
      ok: true,
      fuzzed_rounds: 200,
      melds_observed: totalMelds,
      digs_observed: totalDigs,
      closes_observed: totalCloses,
    }),
  );
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
