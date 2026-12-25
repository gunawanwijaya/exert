// @ts-check
import { OVERLAY_CATALOG, REMI_INDONESIA_OVERLAYS } from "./engine.js";

const STORAGE_KEY = "exert.std52.rummy.v1";

export const RUMMY_SCENARIOS = [
  {
    id: "remi_id_dig_ready",
    title: "Remi ID · Stack Dig",
    seatCount: /** @type {4} */ (4),
    overlays: [...REMI_INDONESIA_OVERLAYS],
    seed: "remi-dig-01",
    // Deal 7 cards x 4 seats (you get idx 0,4,8,12,16,20,24) + discard upcard (idx 28)
    // You get 7S, 8S, KD, KH, 3C, 4C, 9H; Discard top is 9S (completes 7S-8S-9S pure Seri!)
    fixedTop: [
      "7S",
      "2H",
      "4D",
      "5C",
      "8S",
      "3H",
      "6D",
      "7C",
      "KD",
      "5H",
      "8D",
      "9C",
      "KH",
      "6H",
      "TD",
      "JC",
      "3C",
      "7H",
      "JD",
      "QC",
      "4C",
      "8H",
      "QD",
      "KC",
      "9H",
      "TH",
      "2D",
      "2C",
      "9S",
    ],
    summary:
      "Remi Indonesia preset: eat 9♠ to complete 7♠-8♠-9♠ pure Seri (Wajib Turun + Dasar Seri).",
  },
  {
    id: "ace_high_block",
    title: "Ace High Only (A-2-3 Block)",
    seatCount: /** @type {4} */ (4),
    overlays: [...REMI_INDONESIA_OVERLAYS],
    seed: "remi-ace-01",
    // You get AS, 2S, 3S, QS, KS, 6H, 9D; top discard is TS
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
      "QS",
      "8H",
      "TD",
      "JC",
      "KS",
      "9H",
      "JD",
      "QC",
      "6H",
      "TH",
      "QD",
      "KC",
      "9D",
      "JH",
      "2D",
      "2C",
      "TS",
    ],
    summary: "Select A♠-2♠-3♠ to see E_ACE_LOW_FORBIDDEN, then meld Q♠-K♠-A♠ legally.",
  },
  {
    id: "remi_4a_band",
    title: "4 Aces = Seri & No 9-T-J",
    seatCount: /** @type {4} */ (4),
    overlays: [...REMI_INDONESIA_OVERLAYS],
    seed: "remi-4a-band-01",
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
      "9S",
      "7H",
      "JD",
      "QC",
      "TS",
      "8H",
      "QD",
      "KC",
      "JS",
      "TH",
      "2D",
      "2C",
      "2H",
    ],
    summary:
      "3 Aces -> E_NEED_PURE_SERI, 9S-TS-JS -> E_RUN_CROSS_BAND, 4 Aces -> valid 60pt opening Series!",
  },
  {
    id: "remi_edge_ace",
    title: "No Middle Pick & Ace Lock",
    seatCount: /** @type {4} */ (4),
    overlays: [...REMI_INDONESIA_OVERLAYS],
    seed: "remi-edge-ace-01",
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
    summary:
      "QH eat -> E_NO_MIDDLE_PICK; AS discard -> E_NO_ACE_DISCARD_BEFORE_SERI until 5H-6H-7H opens Series!",
  },
  {
    id: "classic_2p_10",
    title: "Classic 2P (10-Card)",
    seatCount: /** @type {2} */ (2),
    overlays: /** @type {string[]} */ ([]),
    seed: "classic-2p-01",
    fixedTop: [],
    summary: "Base Straight Rummy (base.jsonl only): 10 cards, A-2-3 legal, top-of-discard only.",
  },
  {
    id: "bad_kind_clash",
    title: "Bad Kind Clash (Fail-Closed)",
    seatCount: /** @type {4} */ (4),
    overlays: ["bad-kind-override"],
    seed: "bad-kind-01",
    fixedTop: [],
    autoDeal: false,
    summary:
      "Attempts fact override of gate g_pick_depth_ok -> OP_LOAD rejects fail-closed with E_OVERLAY_KIND.",
  },
];

/**
 * @returns {{
 *   seatCount: 2 | 3 | 4,
 *   activeOverlays: string[],
 *   savedScores: Record<string, number>,
 *   roundCounter: number,
 *   sortMode: "suit" | "rank",
 *   showHints: boolean,
 *   uiMode: "play" | "engine",
 *   theme: "dark" | "light",
 *   cardSize: "s" | "m" | "l",
 *   cardVerso: "navy" | "crimson" | "emerald" | "amber",
 *   graphLayer: "fsa" | "all",
 *   graphDir: "TB" | "LR",
 *   inspectorTab: "trace" | "canon" | "history",
 *   coachOpen: boolean,
 *   scenarioId: string,
 * } | null}
 */
export function loadPersistedState() {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return null;
    const p = JSON.parse(raw);
    if (!p || typeof p !== "object") return null;
    return {
      seatCount: p.seatCount === 2 || p.seatCount === 3 ? p.seatCount : 4,
      activeOverlays: Array.isArray(p.activeOverlays)
        ? p.activeOverlays.map(String)
        : [...REMI_INDONESIA_OVERLAYS],
      savedScores: p.savedScores && typeof p.savedScores === "object" ? p.savedScores : {},
      roundCounter: typeof p.roundCounter === "number" ? p.roundCounter : 0,
      sortMode: p.sortMode === "rank" ? "rank" : "suit",
      showHints: typeof p.showHints === "boolean" ? p.showHints : true,
      uiMode: p.uiMode === "engine" ? "engine" : "play",
      theme: p.theme === "light" ? "light" : "dark",
      cardSize: p.cardSize === "s" || p.cardSize === "l" ? p.cardSize : "m",
      cardVerso:
        p.cardVerso === "crimson" || p.cardVerso === "emerald" || p.cardVerso === "amber"
          ? p.cardVerso
          : p.cardVerso === "obsidian"
            ? "amber"
            : "navy",
      graphLayer: p.graphLayer === "all" ? "all" : "fsa",
      graphDir: p.graphDir === "LR" ? "LR" : "TB",
      inspectorTab:
        p.inspectorTab === "canon" || p.inspectorTab === "history" ? p.inspectorTab : "trace",
      coachOpen: Boolean(p.coachOpen),
      scenarioId: typeof p.scenarioId === "string" ? p.scenarioId : "",
    };
  } catch {
    return null;
  }
}

/** @param {Record<string, unknown>} payload */
export function savePersistedState(payload) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(payload));
  } catch {
    // ignore storage quota errors
  }
}

export function clearPersistedState() {
  try {
    localStorage.removeItem(STORAGE_KEY);
  } catch {
    // ignore
  }
}

/**
 * Resolve Technical Inspector popover content for rules, overlays, edges, or graph nodes.
 * @param {string} specId
 * @param {{ recordMap: Map<string, any>, meta: ReturnType<import("./engine.js").parseCanonMeta> }} ctx
 */
export function resolveTechSpec(specId, ctx) {
  const { recordMap, meta } = ctx;
  /** @param {string} id */
  const lookup = (id) => {
    const rec = recordMap.get(id);
    if (!rec) return null;
    return {
      id: rec.id,
      coord: `${rec.file}:${rec.fileLine}`,
      composedLine: rec.composedLine,
      overrideNote: rec.overridden ? "(overridden)" : "",
      desc: rec.desc,
    };
  };

  if (specId === "feat:fow") {
    return {
      title: "3-Way Worker Fog of War",
      does: "Stock cards, opponent hands, and buried discards (when Dig=Off) stay sealed inside dealer.worker.js. AI players receive strictly scoped per-seat views.",
      wiring: "Web Worker isolation -> SHA-256(seed:deck) commit -> settle reveal",
      rules: [lookup("adr_rummy_01")].filter(Boolean),
      limits: "Main thread and AI never receive unrevealed stock or opponent card codes.",
      allows: "Full deterministic verification via SHA-256 once the round settles.",
    };
  }
  if (specId === "feat:proof") {
    return {
      title: "Per-Round SHA-256 Commit-Reveal",
      does: "Publishes SHA-256(seed:deck) before card 1 is dealt, then reveals seed + 52-card order on settle so the UI independently verifies deck integrity.",
      wiring: "t_commit_and_deal -> t_settle_round -> verifyRoundProof()",
      rules: [lookup("t_commit_and_deal"), lookup("t_settle_round")].filter(Boolean),
      limits: "No mid-round reshuffles; stock exhaustion scores & deals a fresh committed deck.",
      allows: "Zero-trust cryptographic audit of every dealt card.",
    };
  }
  if (specId === "feat:sha") {
    return {
      title: "Compiled House Canon SHA",
      does: "exert.wasm hashes the composed JSONL canon on OP_LOAD; toggling Classic vs Remi Indonesia or Stack Dig changes the SHA deterministically.",
      wiring: "OP_LOAD(base.jsonl + overlays) -> fingerprint",
      rules: [lookup("meta")].filter(Boolean),
      limits: "Cross-kind overrides fail-closed with E_OVERLAY_KIND.",
      allows: "Instant rulebook verification across all seats.",
    };
  }
  if (specId.startsWith("overlay:")) {
    const ovId = specId.slice(8);
    const ov = OVERLAY_CATALOG.find((o) => o.id === ovId);
    return {
      title: ov?.label ?? ovId,
      does: ov?.summary ?? "Rule overlay composed via OP_LOAD.",
      wiring: `OP_LOAD(base.jsonl + ${ov?.file ?? ovId})`,
      rules: [...recordMap.values()]
        .filter((r) => r.file === ov?.file)
        .map((r) => ({
          id: r.id,
          coord: `${r.file}:${r.fileLine}`,
          composedLine: r.composedLine,
          overrideNote: "(override)",
          desc: r.desc,
        })),
      limits: "Recompiles active rulebook and updates compiled SHA.",
      allows: "Composable rule customization without code forks.",
    };
  }
  if (specId.startsWith("edge:")) {
    const eid = specId.slice(5);
    const eRec = meta.edges.find((e) => String(e.id) === eid);
    const gateLinks = Array.isArray(eRec?.gates)
      ? eRec.gates.map((g) => lookup(String(g))).filter(Boolean)
      : [];
    return {
      title: `Edge ${eid} (${String(eRec?.on ?? "")})`,
      does: String(eRec?.desc ?? "FSA transition"),
      wiring: `${String(eRec?.from ?? "")} --[${String(eRec?.on ?? "")}]--> ${String(eRec?.to ?? "")}`,
      rules: [lookup(eid), ...gateLinks].filter(Boolean),
      limits:
        gateLinks.length > 0
          ? "Blocked whenever any attached gate returns an error."
          : "Ungated transition.",
      allows: "Executes effects atomically via OP_STEP.",
    };
  }
  if (specId.startsWith("node:")) {
    const parts = specId.split(":");
    const id = parts.slice(2).join(":");
    const link = lookup(id);
    return {
      title: `${parts[1] ?? "node"}: ${id}`,
      does: link?.desc || "Canon graph node",
      wiring: `record id=${id}`,
      rules: link ? [link] : [],
      limits: "Validated statically by OP_VALIDATE on OP_LOAD.",
      allows: "Jump directly to the exact JSONL line in Active JSONL.",
    };
  }
  return {
    title: "Rummy Rule Engine",
    does: "Deterministic Sans-I/O Rummy engine compiled via exert.wasm.",
    wiring: "OP_LOAD · OP_PROBE · OP_STEP · OP_CHECK",
    rules: [lookup("meta")].filter(Boolean),
    limits: "Strict 52-card deck (std52) with 3-way Worker FoW.",
    allows: "Classic Straight Rummy and Indonesian Remi presets.",
  };
}
