// @ts-check
import { DEFAULT_BET_CENTS, INITIAL_BANKROLL_CENTS, OVERLAY_CATALOG } from "./engine.js";

export const STORAGE_KEY = "exert_bj_state_v1";
const VALID_OVERLAYS = new Set(OVERLAY_CATALOG.map((o) => o.id));

/**
 * Deterministic showcase deals (still hashed via SHA-256 inside dealer.worker.js before dealing!).
 */
export const CASINO_SCENARIOS = [
  {
    id: "three_seat_table",
    title: "3-Seat Table (Ada + You + Max)",
    summary: "Deals a live 3-seat table round; watch Ada act first, then take your center seat.",
    tableMode: /** @type {"three" | "solo"} */ ("three"),
    overlays: [],
    betCents: 2500,
    seed: "scen_three_seat",
    fixedTop: [],
  },
  {
    id: "reno_double_block",
    title: "Reno Double Block (Hard 12)",
    summary: "Deals 7+5 under + Reno 9-11 Double so OP_PROBE blocks Double with E_RENO_DOUBLE.",
    tableMode: /** @type {"three" | "solo"} */ ("solo"),
    overlays: ["reno-double"],
    betCents: 2500,
    seed: "scen_reno_12",
    fixedTop: ["7S", "6D", "5H", "9C", "9S"],
  },
  {
    id: "soft17_h17",
    title: "Dealer Soft 17 (H17 vs S17)",
    summary:
      "Deals Player 18 vs Dealer A+6 under + Downtown H17 so Dealer hits Soft 17 when you Stand.",
    tableMode: /** @type {"three" | "solo"} */ ("solo"),
    overlays: ["downtown-h17"],
    betCents: 2500,
    seed: "scen_h17_soft",
    fixedTop: ["TS", "6H", "8D", "AC", "4S"],
  },
  {
    id: "insurance_fow",
    title: "Dealer Ace Insurance (FoW)",
    summary:
      "Deals Dealer Ace upcard under US peek; hole card stays hidden in worker until you decide.",
    tableMode: /** @type {"three" | "solo"} */ ("solo"),
    overlays: [],
    betCents: 5000,
    seed: "scen_ins_fow",
    fixedTop: ["9S", "AS", "8H", "KD"],
  },
  {
    id: "split_eights",
    title: "Split 8s vs Dealer 6",
    summary: "Deals 8+8 so OP_PROBE unlocks Split into 2 independent hands.",
    tableMode: /** @type {"three" | "solo"} */ ("solo"),
    overlays: [],
    betCents: 2500,
    seed: "scen_split_88",
    fixedTop: ["8S", "6C", "8D", "TD", "3H", "TH", "9S"],
  },
];

export function loadPersistedState() {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object") return null;

    const bank = Number(parsed.bankrollCents);
    const bet = Number(parsed.betCents);
    /** @type {unknown[]} */
    const rawOverlays = Array.isArray(parsed.activeOverlays) ? parsed.activeOverlays : [];
    const activeOverlays = rawOverlays.map(String).filter((id) => VALID_OVERLAYS.has(id));

    return {
      bankrollCents: Number.isFinite(bank) && bank >= 0 ? Math.trunc(bank) : INITIAL_BANKROLL_CENTS,
      betCents:
        Number.isFinite(bet) && bet >= 1000 && bet <= 50000 ? Math.trunc(bet) : DEFAULT_BET_CENTS,
      activeOverlays,
      theme: parsed.theme === "light" ? "light" : "dark",
      cardSize:
        parsed.cardSize === "s" || parsed.cardSize === "l"
          ? /** @type {"s" | "l"} */ (parsed.cardSize)
          : /** @type {"m"} */ ("m"),
      cardVerso:
        parsed.cardVerso === "crimson" ||
        parsed.cardVerso === "emerald" ||
        parsed.cardVerso === "amber"
          ? /** @type {"crimson" | "emerald" | "amber"} */ (parsed.cardVerso)
          : parsed.cardVerso === "obsidian"
            ? /** @type {"amber"} */ ("amber")
            : /** @type {"navy"} */ ("navy"),
      uiMode:
        parsed.uiMode === "engine"
          ? /** @type {"engine"} */ ("engine")
          : /** @type {"play"} */ ("play"),
      tableMode:
        parsed.tableMode === "solo"
          ? /** @type {"solo"} */ ("solo")
          : /** @type {"three"} */ ("three"),
      graphLayer:
        parsed.graphLayer === "all" ? /** @type {"all"} */ ("all") : /** @type {"fsa"} */ ("fsa"),
      graphDir: parsed.graphDir === "LR" ? /** @type {"LR"} */ ("LR") : /** @type {"TB"} */ ("TB"),
      inspectorTab:
        parsed.inspectorTab === "canon" || parsed.inspectorTab === "history"
          ? /** @type {"canon" | "history"} */ (parsed.inspectorTab)
          : /** @type {"trace"} */ ("trace"),
      showHints: parsed.showHints !== false,
      stats:
        parsed.stats && typeof parsed.stats === "object"
          ? {
              wins: Math.max(0, Math.trunc(Number(parsed.stats.wins ?? 0))),
              pushes: Math.max(0, Math.trunc(Number(parsed.stats.pushes ?? 0))),
              losses: Math.max(0, Math.trunc(Number(parsed.stats.losses ?? 0))),
            }
          : { wins: 0, pushes: 0, losses: 0 },
      coachOpen: Boolean(parsed.coachOpen),
      scenarioId: typeof parsed.scenarioId === "string" ? parsed.scenarioId : "",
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
    // ignore storage errors
  }
}

export function clearPersistedState() {
  try {
    localStorage.removeItem(STORAGE_KEY);
  } catch {
    // ignore storage errors
  }
}

/** @type {Record<string, { title: string, does: string, wiring: string, ruleIds: string[], limits: string, allows: string }>} */
const CONTROL_SPECS = {
  "feat:fow": {
    title: "Worker Information-Set FoW",
    does: "Isolates exert.wasm, shuffled deck, and dealer hole card inside dealer.worker.js.",
    wiring: "UI -> postMessage -> dealer.worker.js -> exert.wasm (OP_PROBE / OP_STEP)",
    ruleIds: ["e_deal", "g_any_natural"],
    limits: "UI and AI tablemates never receive unrevealed deck or hole card before settle.",
    allows: "Public upcard, hand scores, commit_sha256, and OP_PROBE action masks only.",
  },
  "feat:proof": {
    title: "Per-Hand SHA-256 Commit-Reveal",
    does: "Publishes SHA-256(seed:deck) before deal, then reveals seed+deck on settle for independent browser verification.",
    wiring: "fact:commit_sha256 -> t_commit_and_deal -> settled -> crypto.subtle.digest",
    ruleIds: ["commit_sha256", "t_commit_and_deal", "t_settle_round"],
    limits: "Dealer cannot swap a single card mid-hand without breaking the hash.",
    allows:
      "Main thread re-hashes revealed preimage and verifies every dealt card across all seats.",
  },
  "feat:wager": {
    title: "Integer-Cent Wager ($bet_cents)",
    does: "Sets wager in exact integer cents ($10-$500) to avoid floating-point drift on 3:2 BJ & insurance.",
    wiring: "facts.bet_cents -> g_valid_bet, g_has_bankroll -> t_commit_and_deal",
    ruleIds: ["bet_cents", "g_valid_bet", "g_has_bankroll"],
    limits: "Blocks deal if wager < $10, > $500, or exceeds bankroll_cents.",
    allows: "Chip increments $10, $25, $50, $100; 3:2 Blackjack & 2:1 Insurance exact.",
  },
  "feat:bot": {
    title: "AI Tablemates & Auto-Play (FoW-Safe)",
    does: "Ada (Basic) and Max (Bold) play through the exact same exert.wasm OP_PROBE / OP_STEP gates.",
    wiring: "pickBasicStrategy(publicSnapshot, style) -> worker.stepAiOnce() -> OP_STEP",
    ruleIds: ["e_hit", "e_stand", "e_double", "e_split"],
    limits:
      "AI seats never see the hole card and cannot bypass Reno, Euro, or No-Surrender overlays.",
    allows: "Toggle 3-Seat vs Solo anytime; click Auto-Play to let Basic Strategy play your seat.",
  },
  "feat:sha": {
    title: "Canon SHA Fingerprint",
    does: "Cryptographic hash of the active table .jsonl rule set returned by OP_LOAD.",
    wiring: "OP_LOAD(base + overlays) -> Canon.fingerprint",
    ruleIds: ["meta"],
    limits: "Any house-rule overlay alters the SHA for every seat at this table.",
    allows: "Auditable proof of exact Vegas S17 vs H17 / Reno / Euro rules.",
  },
  "overlay:downtown-h17": {
    title: "+ Downtown H17 Overlay",
    does: "Overrides g_dealer_must_hit so Dealer hits Soft 17 (A+6) instead of standing.",
    wiring: "OP_LOAD(base + downtown-h17) -> override: true on gate:g_dealer_must_hit",
    ruleIds: ["g_dealer_must_hit"],
    limits: "Increases house edge; Dealer draws on soft 17 during dealer_turn.",
    allows: "Dealer still stands on hard 17+ and soft 18+.",
  },
  "overlay:reno-double": {
    title: "+ Reno 9-11 Double Overlay",
    does: "Restricts Double Down to hard totals 9, 10, or 11 (blocks soft doubles and 12+).",
    wiring: "OP_LOAD(base + reno-double) -> override: true on gate:g_can_double",
    ruleIds: ["g_can_double"],
    limits: "OP_PROBE blocks Double Down on any soft hand or hard total outside 9-11.",
    allows: "Double Down remains unlocked on initial hard 9, 10, or 11 with sufficient bankroll.",
  },
  "overlay:euro-no-hole": {
    title: "+ Euro No-Hole-Card Overlay",
    does: "Disables g_peek_enabled (on_disabled='reject'), skipping US peek and Insurance.",
    wiring: "OP_LOAD(base + euro-no-hole) -> gate:g_peek_enabled enabled:false",
    ruleIds: ["g_peek_enabled", "e_offer_insurance", "e_peek_natural"],
    limits: "No early dealer peek or Insurance; doubled/split bets are at risk to dealer natural.",
    allows: "All player hands play out before dealer hole card resolves in dealer_turn.",
  },
  "overlay:no-surrender": {
    title: "+ No Surrender Overlay",
    does: "Disables g_can_surrender with on_disabled='reject' so Surrender locks via E_NODE_DISABLED.",
    wiring: "OP_LOAD(base + no-surrender) -> gate:g_can_surrender enabled:false",
    ruleIds: ["g_can_surrender", "e_surrender"],
    limits: "Blocks Late Surrender on all hands with E_NODE_DISABLED.",
    allows: "Hit, Stand, Double, and Split remain available.",
  },
  "overlay:bad-kind-override": {
    title: "+ Bad Kind Clash Overlay",
    does: "Intentionally overrides gate g_dealer_must_hit with kind='fact' to prove fail-closed loading.",
    wiring: "OP_LOAD -> Canon::parse_sources -> E_OVERLAY_KIND",
    ruleIds: ["g_dealer_must_hit"],
    limits: "Halts OP_LOAD with E_OVERLAY_KIND; table locks until disabled.",
    allows: "Same-kind overrides only (gate -> gate).",
  },
};

/**
 * Resolve 4-row technical spec with live file:line coordinates.
 * @param {string} specId
 * @param {{
 *   recordMap: Map<string, { id: string, kind: string, file: string, fileLine: number, composedLine: number, desc: string, enabled: boolean, onDisabled: string, overridden: boolean, history: Array<{ file: string, fileLine: number, composedLine: number, kind: string }> }>,
 *   meta: { edges: Array<Record<string, any>>, states: Map<string, Record<string, any>>, gates: Map<string, Record<string, any>> },
 * }} ctx
 */
export function resolveTechSpec(specId, ctx) {
  /** @param {string[]} ids */
  const locateRules = (ids) => {
    /** @type {Array<{ id: string, coord: string, composedLine: number, overrideNote: string }>} */
    const out = [];
    for (const id of ids) {
      const rec = ctx.recordMap.get(id);
      if (!rec) continue;
      const prev = rec.history.length > 1 ? rec.history[rec.history.length - 2] : null;
      out.push({
        id: rec.id,
        coord: `${rec.file}:${rec.fileLine}`,
        composedLine: rec.composedLine,
        overrideNote: prev ? `overrides ${prev.file}:${prev.fileLine}` : "",
      });
    }
    return out;
  };

  if (specId in CONTROL_SPECS) {
    const base = CONTROL_SPECS[specId];
    return {
      title: base.title,
      does: base.does,
      wiring: base.wiring,
      rules: locateRules(base.ruleIds),
      limits: base.limits,
      allows: base.allows,
    };
  }

  if (specId.startsWith("edge:")) {
    const edgeId = specId.slice(5);
    const edge = ctx.meta.edges.find((e) => String(e.id) === edgeId);
    const gates = Array.isArray(edge?.gates) ? edge.gates.map(String) : [];
    const effects = Array.isArray(edge?.effects) ? edge.effects.map(String) : [];
    return {
      title: `Action: ${String(edge?.on ?? edgeId)}`,
      does: String(
        edge?.desc ?? `Transitions ${String(edge?.from ?? "")} -> ${String(edge?.to ?? "")}.`,
      ),
      wiring: `OP_PROBE / OP_STEP(${String(edge?.from ?? "")}, ${String(edge?.on ?? "")}) -> gates[${gates.join(", ") || "none"}] -> effects[${effects.join(", ") || "none"}]`,
      rules: locateRules([edgeId, ...gates.slice(0, 2)]),
      limits: "Blocked whenever any required Phase-1 gate returns an error envelope.",
      allows: `Advances to '${String(edge?.to ?? "")}' once Phase-1 passes.`,
    };
  }

  if (specId.startsWith("node:")) {
    const [, kind, id] = specId.split(":");
    const rec = ctx.recordMap.get(id);
    if (kind === "state") {
      const incoming = ctx.meta.edges.filter((e) => e.to === id).map((e) => String(e.on));
      const outgoing = ctx.meta.edges.filter((e) => e.from === id).map((e) => String(e.on));
      return {
        title: `State: ${id}`,
        does: rec?.desc || `Blackjack FSA state '${id}'.`,
        wiring: `state:${id} -> OP_PROBE / OP_STEP inside dealer.worker.js`,
        rules: locateRules([id]),
        limits: "Active state; transitions require all Phase-1 gates on the chosen edge.",
        allows: `In: ${[...new Set(incoming)].join(", ") || "initial"} · Out: ${[...new Set(outgoing)].join(", ") || "none"}`,
      };
    }
    if (kind === "gate") {
      const gRec = ctx.meta.gates.get(id);
      const disabled = rec && !rec.enabled;
      return {
        title: `Gate: ${id}`,
        does: rec?.desc || `Phase-1 table rule gate '${id}'.`,
        wiring: `gate:${id} -> op: ${String(gRec?.op ?? "op")}(${Array.isArray(gRec?.args) ? gRec.args.join(", ") : ""})`,
        rules: locateRules([id]),
        limits: disabled
          ? `Disabled (on_disabled='${rec.onDisabled}').`
          : "Blocks transition if worker op fails.",
        allows: disabled
          ? "Toggle overlay off to re-enable."
          : "Passes when worker op returns { data }.",
      };
    }
    if (kind === "edge") return resolveTechSpec(`edge:${id}`, ctx);
  }

  return {
    title: specId,
    does: "Inspects an exert.wasm table rule.",
    wiring: "OP_LOAD -> OP_VALIDATE -> OP_PROBE / OP_STEP",
    rules: locateRules(["meta"]),
    limits: "Enforced inside dealer.worker.js via pure exert.wasm.",
    allows: "All rules live in plain-text ./rules/*.jsonl.",
  };
}
