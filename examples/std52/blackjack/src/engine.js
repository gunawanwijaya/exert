// @ts-check

export const OP_ABI_VERSION = 0;
export const OP_LOAD = 1;
export const OP_VALIDATE = 2;
export const OP_CHECK = 3;
export const OP_PROBE = 4;
export const OP_STEP = 5;
export const OP_RESUME = 6;
export const OP_CLEAR = 7;

export const OP_NAMES = /** @type {const} */ ({
  [OP_ABI_VERSION]: "OP_ABI_VERSION",
  [OP_LOAD]: "OP_LOAD",
  [OP_VALIDATE]: "OP_VALIDATE",
  [OP_CHECK]: "OP_CHECK",
  [OP_PROBE]: "OP_PROBE",
  [OP_STEP]: "OP_STEP",
  [OP_RESUME]: "OP_RESUME",
  [OP_CLEAR]: "OP_CLEAR",
});

export const INITIAL_BANKROLL_CENTS = 100000;
export const DEFAULT_BET_CENTS = 2500;
export const CHIP_VALUES_CENTS = [1000, 2500, 5000, 10000];

export const OVERLAY_CATALOG = [
  {
    id: "downtown-h17",
    file: "downtown-h17.jsonl",
    label: "+ Downtown H17",
    short: "H17",
    kind: "policy",
    summary: "Overrides g_dealer_must_hit so Dealer hits Soft 17",
  },
  {
    id: "reno-double",
    file: "reno-double.jsonl",
    label: "+ Reno 9-11 Double",
    short: "Reno 9-11",
    kind: "policy",
    summary: "Restricts g_can_double to hard 9, 10, or 11 only",
  },
  {
    id: "euro-no-hole",
    file: "euro-no-hole.jsonl",
    label: "+ Euro No-Hole",
    short: "Euro ENHC",
    kind: "breaker",
    summary: "Disables g_peek_enabled (no early peek or insurance)",
  },
  {
    id: "no-surrender",
    file: "no-surrender.jsonl",
    label: "+ No Surrender",
    short: "No Surrender",
    kind: "waiver",
    summary: "Disables g_can_surrender (locks Surrender with E_NODE_DISABLED)",
  },
  {
    id: "bad-kind-override",
    file: "bad-kind-override.jsonl",
    label: "+ Bad Kind Clash",
    short: "Bad Kind",
    kind: "guard",
    summary: "Overrides gate g_dealer_must_hit with kind='fact' -> E_OVERLAY_KIND",
  },
];

/**
 * @typedef {{
 *   id: string,
 *   op: string,
 *   ok: boolean,
 *   durationMs: number,
 *   input: unknown,
 *   output: unknown,
 * }} TraceResume
 *
 * @typedef {{
 *   seq: number,
 *   opcode: number,
 *   opName: string,
 *   summary: string,
 *   ok: boolean,
 *   input: unknown,
 *   output: unknown,
 *   durationMs: number,
 *   resumes: TraceResume[],
 * }} TraceEntry
 *
 * @typedef {{
 *   id: string,
 *   name: string,
 *   owner: "human" | "ai",
 *   aiStyle: "basic" | "bold" | null,
 *   bankrollCents: number,
 *   defaultBetCents: number,
 *   roundStakedCents: number,
 *   roundPayoutCents: number,
 *   lastAction: string,
 * }} SeatState
 *
 * @typedef {{
 *   seatId: string,
 *   seatName: string,
 *   owner: "human" | "ai",
 *   aiStyle: "basic" | "bold" | null,
 *   cards: string[],
 *   wagerCents: number,
 *   doubled: boolean,
 *   stood: boolean,
 *   fromSplit: boolean,
 *   surrendered: boolean,
 *   outcome: string,
 *   payoutCents: number,
 * }} HandState
 *
 * @typedef {{
 *   commitSha256: string,
 *   seed: string,
 *   deck: string[],
 *   cardsDealt: number,
 * }} HandProof
 */

/** @param {number} cents */
export function formatCents(cents) {
  const sign = cents < 0 ? "-" : "";
  const abs = Math.abs(Math.trunc(cents));
  const dollars = Math.floor(abs / 100);
  const rem = String(abs % 100).padStart(2, "0");
  return `${sign}$${dollars.toLocaleString("en-US")}.${rem}`;
}

/** @param {string} text @returns {Promise<string>} */
export async function sha256Hex(text) {
  const bytes = new TextEncoder().encode(text);
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  const view = new Uint8Array(digest);
  let hex = "";
  for (let i = 0; i < view.length; i += 1) {
    hex += view[i].toString(16).padStart(2, "0");
  }
  return hex;
}

/**
 * Verify a settled hand's commit-reveal proof independently on the caller thread.
 * @param {HandProof} proof
 * @param {string} expectedCommit
 * @param {string[]} observedCards
 */
export async function verifyHandProof(proof, expectedCommit, observedCards) {
  const recomputed = await sha256Hex(`${proof.seed}:${proof.deck.join(",")}`);
  const hashMatches = recomputed === expectedCommit && recomputed === proof.commitSha256;
  const prefix = proof.deck.slice(0, proof.cardsDealt);
  const cardsContained = observedCards.every((c) => prefix.includes(c));
  return { verified: hashMatches && cardsContained, recomputed, expectedCommit };
}

const RANKS = ["A", "2", "3", "4", "5", "6", "7", "8", "9", "T", "J", "Q", "K"];
const SUITS = ["S", "H", "D", "C"];

/** @returns {string[]} */
export function standardDeck() {
  /** @type {string[]} */
  const out = [];
  for (const s of SUITS) {
    for (const r of RANKS) out.push(`${r}${s}`);
  }
  return out;
}

/** @param {string} card */
export function cardValue(card) {
  const r = card[0];
  if (r === "A") return 11;
  if (r === "T" || r === "J" || r === "Q" || r === "K") return 10;
  return Number(r) || 0;
}

/** @param {string[]} cards */
export function scoreHand(cards) {
  let total = 0;
  let aces = 0;
  for (const c of cards) {
    total += cardValue(c);
    if (c[0] === "A") aces += 1;
  }
  while (total > 21 && aces > 0) {
    total -= 10;
    aces -= 1;
  }
  return { total, soft: aces > 0 };
}

/** @param {string[]} cards @param {boolean} fromSplit */
export function isNatural(cards, fromSplit = false) {
  return !fromSplit && cards.length === 2 && scoreHand(cards).total === 21;
}

/** @param {string} seedStr */
function seededRandom(seedStr) {
  let h = 2166136261 >>> 0;
  for (let i = 0; i < seedStr.length; i += 1) {
    h ^= seedStr.charCodeAt(i);
    h = Math.imul(h, 16777619) >>> 0;
  }
  let a = h >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** @param {string} [explicitSeed] @param {string[]} [fixedTop] */
export function buildShuffledDeck(explicitSeed, fixedTop = []) {
  let seed = explicitSeed ?? "";
  let nextFloat;
  if (seed) {
    nextFloat = seededRandom(seed);
  } else {
    const buf = new Uint8Array(16);
    crypto.getRandomValues(buf);
    for (let i = 0; i < buf.length; i += 1) seed += buf[i].toString(16).padStart(2, "0");
    nextFloat = () => {
      const u = new Uint32Array(1);
      crypto.getRandomValues(u);
      return u[0] / 4294967296;
    };
  }

  const fixedSet = new Set(fixedTop);
  const rest = standardDeck().filter((c) => !fixedSet.has(c));
  for (let i = rest.length - 1; i > 0; i -= 1) {
    const j = Math.floor(nextFloat() * (i + 1));
    const tmp = rest[i];
    rest[i] = rest[j];
    rest[j] = tmp;
  }
  return { seed, deck: [...fixedTop, ...rest] };
}

/**
 * Compose labeled JSONL rule files while tracking exact file:line & override coordinates.
 * @param {Array<{ file: string, content: string }>} sources
 */
export function composeCanonWithMap(sources) {
  /** @type {Array<{ composedLine: number, file: string, fileLine: number, text: string, id: string | null, kind: string | null, override: boolean }>} */
  const lines = [];
  /** @type {Map<string, { id: string, kind: string, file: string, fileLine: number, composedLine: number, desc: string, enabled: boolean, onDisabled: string, overridden: boolean, history: Array<{ file: string, fileLine: number, composedLine: number, kind: string }> }>} */
  const recordMap = new Map();

  for (const srcDoc of sources) {
    const rawLines = srcDoc.content.replace(/\r\n/g, "\n").split("\n");
    for (let i = 0; i < rawLines.length; i += 1) {
      const trimmed = rawLines[i].trimEnd();
      if (trimmed.trim().length === 0) continue;
      const composedLine = lines.length + 1;
      const fileLine = i + 1;
      /** @type {string | null} */
      let id = null;
      /** @type {string | null} */
      let kind = null;
      let isOverride = false;
      try {
        const rec = JSON.parse(trimmed);
        if (rec && typeof rec === "object") {
          kind = typeof rec.kind === "string" ? rec.kind : null;
          id = typeof rec.id === "string" ? rec.id : kind === "meta" ? "meta" : null;
          isOverride = Boolean(rec.override);
          if (id && kind) {
            const prev = recordMap.get(id);
            const history = prev
              ? [...prev.history, { file: srcDoc.file, fileLine, composedLine, kind }]
              : [{ file: srcDoc.file, fileLine, composedLine, kind }];
            recordMap.set(id, {
              id,
              kind,
              file: srcDoc.file,
              fileLine,
              composedLine,
              desc: typeof rec.desc === "string" ? rec.desc : "",
              enabled: rec.enabled !== false,
              onDisabled: typeof rec.on_disabled === "string" ? rec.on_disabled : "reject",
              overridden: Boolean(prev),
              history,
            });
          }
        }
      } catch {
        // leave unparsed metadata null
      }
      lines.push({
        composedLine,
        file: srcDoc.file,
        fileLine,
        text: trimmed,
        id,
        kind,
        override: isOverride,
      });
    }
  }

  const text = lines.length > 0 ? `${lines.map((l) => l.text).join("\n")}\n` : "";
  return { text, lines, recordMap };
}

/** @param {string} raw */
export function parseCanonMeta(raw) {
  /** @type {Map<string, Record<string, unknown>>} */
  const edges = new Map();
  /** @type {Map<string, Record<string, unknown>>} */
  const states = new Map();
  /** @type {Map<string, Record<string, unknown>>} */
  const gates = new Map();
  /** @type {Map<string, Record<string, unknown>>} */
  const tools = new Map();
  let initial = "betting";

  for (const line of raw.split("\n")) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    try {
      const rec = JSON.parse(trimmed);
      if (!rec || typeof rec !== "object") continue;
      if (rec.kind === "meta" && typeof rec.initial === "string") initial = rec.initial;
      else if (rec.kind === "edge" && typeof rec.id === "string") edges.set(rec.id, rec);
      else if (rec.kind === "state" && typeof rec.id === "string") states.set(rec.id, rec);
      else if (rec.kind === "gate" && typeof rec.id === "string") gates.set(rec.id, rec);
      else if (rec.kind === "tool" && typeof rec.id === "string") tools.set(rec.id, rec);
    } catch {
      // ignore invalid preview line
    }
  }
  return { initial, edges: [...edges.values()], states, gates, tools };
}

/** @param {ArrayBuffer} buf */
function hasWasmMagic(buf) {
  if (buf.byteLength < 4) return false;
  const b = new Uint8Array(buf, 0, 4);
  return b[0] === 0x00 && b[1] === 0x61 && b[2] === 0x73 && b[3] === 0x6d;
}

/**
 * Load unmodified exert.wasm from URL candidates or raw bytes.
 * @param {string[] | Uint8Array | ArrayBuffer} source
 * @returns {Promise<{ instance: WebAssembly.Instance, sourceLabel: string, byteLength: number }>}
 */
export async function loadExertWasm(source) {
  if (source instanceof Uint8Array || source instanceof ArrayBuffer) {
    /** @type {ArrayBuffer} */
    let buf;
    if (source instanceof ArrayBuffer) {
      buf = source;
    } else {
      const copy = new Uint8Array(source.byteLength);
      copy.set(source);
      buf = copy.buffer;
    }
    const { instance } = await WebAssembly.instantiate(buf, {});
    return { instance, sourceLabel: "bytes", byteLength: buf.byteLength };
  }

  /** @type {string[]} */
  const errors = [];
  for (const url of source) {
    try {
      const res = await fetch(url);
      if (!res.ok) {
        errors.push(`${url} -> HTTP ${res.status}`);
        continue;
      }
      const ct = (res.headers.get("content-type") ?? "").toLowerCase();
      if (
        typeof WebAssembly.instantiateStreaming === "function" &&
        ct.includes("application/wasm")
      ) {
        try {
          const clone = res.clone();
          const { instance } = await WebAssembly.instantiateStreaming(clone, {});
          const buf = await res.arrayBuffer();
          return { instance, sourceLabel: url, byteLength: buf.byteLength };
        } catch {
          // fallback to ArrayBuffer
        }
      }
      const buf = await res.arrayBuffer();
      if (!hasWasmMagic(buf)) {
        errors.push(`${url} -> non-WASM payload`);
        continue;
      }
      const { instance } = await WebAssembly.instantiate(buf, {});
      return { instance, sourceLabel: url, byteLength: buf.byteLength };
    } catch (err) {
      errors.push(`${url} -> ${err instanceof Error ? err.message : String(err)}`);
    }
  }
  throw new Error(`Failed to load exert.wasm (${errors.join("; ")})`);
}

/**
 * Wrap raw exert.wasm exports into a grouped-trace ABI v2 coroutine client.
 * @param {WebAssembly.Instance} instance
 * @param {(entry: TraceEntry) => void} [onTrace]
 */
export function createExertClient(instance, onTrace) {
  const exportsObj = /** @type {{
    memory: WebAssembly.Memory,
    alloc: (len: number) => number,
    dealloc: (ptr: number, len: number) => void,
    exert_call: (op: number, ptr: number, len: number) => bigint | number,
  }} */ (/** @type {unknown} */ (instance.exports));

  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  let seq = 0;

  /** @param {number} opcode @param {string} textInput */
  function callWasm(opcode, textInput) {
    const t0 = typeof performance !== "undefined" ? performance.now() : Date.now();
    const raw = encoder.encode(textInput);
    const inPtr = raw.length > 0 ? exportsObj.alloc(raw.length) : 0;
    if (raw.length > 0) new Uint8Array(exportsObj.memory.buffer, inPtr, raw.length).set(raw);

    const packed = BigInt(exportsObj.exert_call(opcode, inPtr, raw.length));
    if (raw.length > 0) exportsObj.dealloc(inPtr, raw.length);

    const outPtr = Number((packed >> 32n) & 0xffffffffn);
    const outLen = Number(packed & 0xffffffffn);
    const outBytes = new Uint8Array(exportsObj.memory.buffer, outPtr, outLen).slice();
    if (outLen > 0) exportsObj.dealloc(outPtr, outLen);

    const output = JSON.parse(decoder.decode(outBytes));
    const t1 = typeof performance !== "undefined" ? performance.now() : Date.now();
    return { output, durationMs: t1 - t0 };
  }

  /**
   * @param {number} opcode
   * @param {string} summary
   * @param {unknown} input
   * @param {unknown} output
   * @param {number} durationMs
   * @param {TraceResume[]} resumes
   */
  function emitTrace(opcode, summary, input, output, durationMs, resumes) {
    if (!onTrace) return;
    seq += 1;
    const outObj = /** @type {Record<string, any>} */ (output ?? {});
    const ok = !Array.isArray(outObj.errors) && !outObj.data?.faulted;
    onTrace({
      seq,
      opcode,
      opName: OP_NAMES[/** @type {keyof typeof OP_NAMES} */ (opcode)] ?? `OP_${opcode}`,
      summary,
      ok,
      input,
      output,
      durationMs: Number(durationMs.toFixed(3)),
      resumes,
    });
  }

  /** @param {number} opcode @param {string} textInput @param {string} summary */
  function callSimple(opcode, textInput, summary) {
    const { output, durationMs } = callWasm(opcode, textInput);
    const shownInput = textInput.length > 200 ? `${textInput.slice(0, 200)}...` : textInput;
    emitTrace(opcode, summary, shownInput, output, durationMs, []);
    return output;
  }

  /**
   * @param {number} opcode
   * @param {Record<string, unknown>} req
   * @param {(callReq: Record<string, any>) => Record<string, unknown>} handleOp
   * @param {string} summary
   */
  function drive(opcode, req, handleOp, summary) {
    const first = callWasm(opcode, JSON.stringify(req));
    let out = first.output;
    let totalMs = first.durationMs;
    /** @type {TraceResume[]} */
    const resumes = [];
    let guard = 0;

    while (guard < 64) {
      guard += 1;
      const callReq = out?.call ?? out?.Call?.call ?? out?.data?.call;
      if (!callReq) break;
      const t0 = typeof performance !== "undefined" ? performance.now() : Date.now();
      const envelope = handleOp(callReq);
      const opMs = (typeof performance !== "undefined" ? performance.now() : Date.now()) - t0;
      const resumeReq = { id: callReq.id, envelope, elapsed_ms: Math.max(0, Math.round(opMs)) };
      const hop = callWasm(OP_RESUME, JSON.stringify(resumeReq));
      totalMs += opMs + hop.durationMs;
      const handler = callReq.handler ?? {};
      const opName = String(handler.op ?? handler.Op?.op ?? "op");
      resumes.push({
        id: String(callReq.id ?? ""),
        op: opName,
        ok: !Array.isArray(envelope.errors),
        durationMs: Number((opMs + hop.durationMs).toFixed(3)),
        input: handler.args ?? handler.Op?.args ?? [],
        output: envelope,
      });
      out = hop.output;
    }

    const finalOut = out?.result ?? out?.Done?.result ?? out;
    emitTrace(opcode, summary, req, finalOut, totalMs, resumes);
    return finalOut;
  }

  return {
    abiVersion: () => callSimple(OP_ABI_VERSION, "", "query ABI"),
    clear: () => callSimple(OP_CLEAR, "", "clear state"),
    /** @param {string} jsonl */
    load: (jsonl) =>
      callSimple(OP_LOAD, jsonl, `load ${jsonl.split("\n").filter(Boolean).length} rows`),
    validate: () => callSimple(OP_VALIDATE, "", "static DAG/FSA validate"),
    /** @param {Record<string, unknown>} req @param {(c: Record<string, any>) => Record<string, unknown>} handleOp */
    check: (req, handleOp) => {
      const filters = Array.isArray(req.filters) ? req.filters.map(String) : [];
      return drive(OP_CHECK, req, handleOp, `check ${filters.join(",") || "all"}`);
    },
    /** @param {Record<string, unknown>} req @param {(c: Record<string, any>) => Record<string, unknown>} handleOp */
    probe: (req, handleOp) => drive(OP_PROBE, req, handleOp, `probe ${String(req.state ?? "")}`),
    /** @param {Record<string, unknown>} req @param {(c: Record<string, any>) => Record<string, unknown>} handleOp */
    step: (req, handleOp) =>
      drive(
        OP_STEP,
        req,
        handleOp,
        `${req.dry_run ? "dry-run" : "step"} ${String(req.state ?? "")} -> ${String(req.event ?? "")}`,
      ),
  };
}

/**
 * Normalize OP_PROBE output against outgoing canon edges for UI action masking.
 * @param {Record<string, any>} probeEnvelope
 * @param {Array<Record<string, any>>} canonEdges
 * @param {string} currentState
 */
export function normalizeProbe(probeEnvelope, canonEdges, currentState) {
  const outgoing = canonEdges
    .filter((e) => e.from === currentState && e.enabled !== false)
    .sort((a, b) => Number(b.priority ?? 0) - Number(a.priority ?? 0));

  const data = probeEnvelope?.data ?? {};
  const rawPassable = Array.isArray(data.passable) ? data.passable : [];
  const rawBlocked = data.blocked && typeof data.blocked === "object" ? data.blocked : {};

  /** @type {Map<string, Record<string, any>>} */
  const passMap = new Map();
  for (const item of rawPassable) {
    if (typeof item === "string") passMap.set(item, { edge: item, waived: [] });
    else if (item && typeof item === "object") {
      const key = String(item.edge ?? item.id ?? item.on ?? "");
      if (key) passMap.set(key, item);
    }
  }

  return outgoing.map((edge) => {
    const id = String(edge.id);
    const on = String(edge.on);
    const passInfo = passMap.get(id) ?? passMap.get(on) ?? null;
    /** @type {Array<Record<string, any>>} */
    const errors = Array.isArray(rawBlocked[id])
      ? rawBlocked[id]
      : Array.isArray(rawBlocked[on])
        ? rawBlocked[on]
        : [];
    return {
      id,
      on,
      from: String(edge.from),
      to: String(edge.to),
      desc: String(edge.desc ?? ""),
      gates: Array.isArray(edge.gates) ? edge.gates.map(String) : [],
      effects: Array.isArray(edge.effects) ? edge.effects.map(String) : [],
      passable: Boolean(passInfo),
      waived: Array.isArray(passInfo?.waived) ? passInfo.waived.map(String) : [],
      errors,
    };
  });
}

/**
 * Pure public-information Strategy Bot ("basic" | "bold").
 * Reads ONLY the Fog-of-War public snapshot (never sees hole card or deck).
 * @param {{
 *   state: string,
 *   dealerUpcard: string | null,
 *   playerHands: HandState[],
 *   activeHandIdx: number,
 *   probeEdges: ReturnType<typeof normalizeProbe>,
 * }} snap
 * @param {"basic" | "bold"} [style]
 */
export function pickBasicStrategy(snap, style = "basic") {
  const can = (/** @type {string} */ ev) => snap.probeEdges.some((e) => e.on === ev && e.passable);

  if (snap.state === "betting") return can("deal") ? "deal" : null;
  if (snap.state === "settled") return can("new_hand") ? "new_hand" : null;
  if (snap.state === "insurance_offer") return "decline_insurance";
  if (snap.state !== "player_turn") return null;

  const hand = snap.playerHands[snap.activeHandIdx];
  if (!hand) return "stand";
  const up = snap.dealerUpcard ? cardValue(snap.dealerUpcard) : 10;
  const { total, soft } = scoreHand(hand.cards);

  if (style === "bold") {
    if (can("split") && hand.cards.length === 2) {
      const pv = cardValue(hand.cards[0]);
      if (pv === 11 || pv === 8 || pv === 9 || pv === 7) return "split";
    }
    if (!soft && total >= 9 && total <= 11 && can("double")) return "double";
    if (soft) {
      if (total >= 19) return "stand";
      if (total === 18 && up <= 6 && can("double")) return "double";
      return can("hit") ? "hit" : "stand";
    }
    if (total >= 17) return "stand";
    if (total >= 14 && up <= 6) return "stand";
    return can("hit") ? "hit" : "stand";
  }

  // Optimal Basic Strategy
  if (can("split") && hand.cards.length === 2) {
    const pv = cardValue(hand.cards[0]);
    if (pv === 11 || pv === 8) return "split";
    if (pv === 9 && up !== 7 && up <= 9) return "split";
    if ((pv === 2 || pv === 3 || pv === 7) && up <= 7) return "split";
    if (pv === 6 && up <= 6) return "split";
    if (pv === 4 && (up === 5 || up === 6)) return "split";
  }

  if (can("surrender") && !soft) {
    if (total === 16 && (up === 9 || up === 10 || up === 11)) return "surrender";
    if (total === 15 && up === 10) return "surrender";
  }

  if (soft) {
    if (total >= 19) return "stand";
    if (total === 18) {
      if (up >= 3 && up <= 6 && can("double")) return "double";
      if (up === 2 || up === 7 || up === 8) return "stand";
      return can("hit") ? "hit" : "stand";
    }
    if (total === 17 && up >= 3 && up <= 6 && can("double")) return "double";
    if ((total === 15 || total === 16) && up >= 4 && up <= 6 && can("double")) return "double";
    if ((total === 13 || total === 14) && (up === 5 || up === 6) && can("double")) return "double";
    return can("hit") ? "hit" : "stand";
  }

  if (total >= 17) return "stand";
  if (total >= 13 && total <= 16) return up <= 6 ? "stand" : can("hit") ? "hit" : "stand";
  if (total === 12) return up >= 4 && up <= 6 ? "stand" : can("hit") ? "hit" : "stand";
  if (total === 11 && can("double")) return "double";
  if (total === 10 && up <= 9 && can("double")) return "double";
  if (total === 9 && up >= 3 && up <= 6 && can("double")) return "double";
  return can("hit") ? "hit" : "stand";
}

/**
 * Create the Information-Set FoW Blackjack table controller around pure exert.wasm.
 * Supports both Solo (1 seat) and 3-Seat (Ada Basic AI + You + Max Bold AI) on the exact same 7-state FSA.
 * @param {ReturnType<typeof createExertClient>} client
 * @param {Map<string, string>} ruleFiles
 * @param {{ bankrollCents?: number, betCents?: number, activeOverlays?: string[], tableMode?: "three" | "solo", stepDealer?: boolean, stats?: { wins: number, pushes: number, losses: number } }} [initOpts]
 */
export function createBlackjackTable(client, ruleFiles, initOpts = {}) {
  let privateSeed = "";
  /** @type {string[]} */
  let privateDeck = [];
  let deckIdx = 0;
  /** @type {string[]} */
  let dealerCards = [];
  let dealerRevealed = false;

  /** @type {"three" | "solo"} */
  let tableMode = initOpts.tableMode === "solo" ? "solo" : "three";
  let state = "betting";
  let betCents = initOpts.betCents ?? DEFAULT_BET_CENTS;
  let insuranceBetCents = 0;
  let insuranceDecided = false;
  let insuranceOutcome = "";
  let commitSha256 = "";
  let handCounter = 0;
  const stepDealer = Boolean(initOpts.stepDealer);
  const stats = {
    wins: Math.max(0, Math.trunc(Number(initOpts.stats?.wins ?? 0))),
    pushes: Math.max(0, Math.trunc(Number(initOpts.stats?.pushes ?? 0))),
    losses: Math.max(0, Math.trunc(Number(initOpts.stats?.losses ?? 0))),
  };

  /** @param {number} humanBank @returns {SeatState[]} */
  function createSeats(humanBank) {
    /** @type {SeatState} */
    const you = {
      id: "you",
      name: "You",
      owner: "human",
      aiStyle: null,
      bankrollCents: humanBank,
      defaultBetCents: betCents,
      roundStakedCents: 0,
      roundPayoutCents: 0,
      lastAction: "",
    };
    if (tableMode === "solo") return [you];
    return [
      {
        id: "ai_ada",
        name: "Ada",
        owner: "ai",
        aiStyle: "basic",
        bankrollCents: INITIAL_BANKROLL_CENTS,
        defaultBetCents: 2500,
        roundStakedCents: 0,
        roundPayoutCents: 0,
        lastAction: "",
      },
      you,
      {
        id: "ai_max",
        name: "Max",
        owner: "ai",
        aiStyle: "bold",
        bankrollCents: INITIAL_BANKROLL_CENTS,
        defaultBetCents: 5000,
        roundStakedCents: 0,
        roundPayoutCents: 0,
        lastAction: "",
      },
    ];
  }

  /** @type {SeatState[]} */
  let seats = createSeats(initOpts.bankrollCents ?? INITIAL_BANKROLL_CENTS);
  /** @type {HandState[]} */
  let playerHands = [];
  let activeHandIdx = 0;
  /** @type {HandProof | null} */
  let lastProof = null;
  /** @type {Array<{ hand: number, netCents: number, summary: string, commit: string, sha: string }>} */
  let history = [];
  /** @type {string[]} */
  let activeOverlays = [...(initOpts.activeOverlays ?? [])];
  let rawCanon = "";
  /** @type {ReturnType<typeof composeCanonWithMap>["lines"]} */
  let canonLines = [];
  /** @type {ReturnType<typeof composeCanonWithMap>["recordMap"]} */
  let recordMap = new Map();
  let baselineSha = "";
  let fingerprint = "";
  /** @type {Record<string, any> | null} */
  let loadError = null;
  /** @type {ReturnType<typeof normalizeProbe>} */
  let probeEdges = [];
  /** @type {Record<string, any> | null} */
  let lastCheck = null;
  let banner = "Select chips and click Deal Hand.";

  const humanSeat = () => {
    const found = seats.find((s) => s.id === "you");
    if (!found) throw new Error("Missing human seat");
    return found;
  };
  /** @param {string} id */
  const seatById = (id) => {
    const found = seats.find((s) => s.id === id);
    if (!found) throw new Error(`Unknown seat '${id}'`);
    return found;
  };

  const drawCard = () => {
    if (deckIdx >= privateDeck.length) throw new Error("Deck exhausted");
    const c = privateDeck[deckIdx];
    deckIdx += 1;
    return c;
  };

  const findNextLiveHandIdx = (/** @type {number} */ afterIdx) => {
    for (let i = afterIdx + 1; i < playerHands.length; i += 1) {
      if (!playerHands[i].stood) return i;
    }
    return -1;
  };

  /** Public-only facts passed into exert.wasm (NEVER contains hidden hole card or seed). */
  function buildPublicFacts() {
    const you = humanSeat();
    const active = playerHands[activeHandIdx];
    const activeSeat =
      state === "betting" || state === "insurance_offer" || !active ? you : seatById(active.seatId);

    const pScore = active ? scoreHand(active.cards) : { total: 0, soft: false };
    const seatHandCount = active ? playerHands.filter((h) => h.seatId === active.seatId).length : 1;
    const pCanSplit = Boolean(
      active &&
        seatHandCount === 1 &&
        active.cards.length === 2 &&
        cardValue(active.cards[0]) === cardValue(active.cards[1]),
    );
    const allNatural =
      playerHands.length > 0 && playerHands.every((h) => isNatural(h.cards, h.fromSplit));
    const anyLive = playerHands.some((h) => !h.surrendered && scoreHand(h.cards).total <= 21);
    const dScore = dealerRevealed ? scoreHand(dealerCards) : { total: 0, soft: false };
    const activeWager =
      state === "betting" || state === "insurance_offer" || !active ? betCents : active.wagerCents;

    return {
      bet_cents: activeWager,
      bankroll_cents: activeSeat.bankrollCents,
      commit_sha256: commitSha256,
      player_total: pScore.total,
      player_soft: pScore.soft,
      player_cards_len: active ? active.cards.length : 0,
      player_can_split_pair: pCanSplit,
      hands_count: seatHandCount,
      has_next_hand: findNextLiveHandIdx(activeHandIdx) >= 0,
      active_hand_stood: Boolean(active?.stood),
      player_natural: allNatural,
      any_live_player_hand: anyLive,
      dealer_up_ace: Boolean(dealerCards[0]?.[0] === "A"),
      insurance_decided: insuranceDecided,
      dealer_total: dScore.total,
      dealer_soft: dScore.soft,
    };
  }

  /** @param {string} code @param {string} id @param {string} msg @param {string} hint */
  const fail = (code, id, msg, hint) => ({ errors: [{ code, id, msg: [msg], hint }] });

  /** @param {Record<string, any>} callReq */
  function handleOp(callReq) {
    const id = String(callReq.id ?? "unknown");
    const handler = callReq.handler ?? {};
    const opName = String(handler.op ?? handler.Op?.op ?? "");
    const args = Array.isArray(handler.args)
      ? handler.args
      : Array.isArray(handler.Op?.args)
        ? handler.Op.args
        : [];

    switch (opName) {
      case "check_bet_bounds": {
        const bet = Number(args[0] ?? 0);
        const min = Number(args[1] ?? 1000);
        const max = Number(args[2] ?? 50000);
        if (bet >= min && bet <= max) return { data: { bet } };
        return fail(
          "E_BET_BOUNDS",
          id,
          `wager ${formatCents(bet)} outside table limits (${formatCents(min)}-${formatCents(max)})`,
          "Choose a wager between $10.00 and $500.00.",
        );
      }
      case "check_bankroll": {
        const bank = Number(args[0] ?? 0);
        const need = Number(args[1] ?? 0);
        if (bank >= need) return { data: { bank, need } };
        return fail(
          "E_INSUFFICIENT_BANKROLL",
          id,
          `need ${formatCents(need)} but bankroll is ${formatCents(bank)}`,
          "Lower wager or click Rebuy $1k.",
        );
      }
      case "check_insurance_funds": {
        const bank = Number(args[0] ?? 0);
        const need = Math.floor(Number(args[1] ?? 0) / 2);
        if (bank >= need) return { data: { bank, need } };
        return fail(
          "E_INSUFFICIENT_BANKROLL",
          id,
          `insurance requires ${formatCents(need)} (bankroll ${formatCents(bank)})`,
          "Decline Insurance or rebuy.",
        );
      }
      case "check_const_true":
        return { data: { mode: String(args[0] ?? "on") } };
      case "check_flag": {
        const flag = Boolean(args[0]);
        const name = String(args[1] ?? "flag");
        return flag
          ? { data: { [name]: true } }
          : fail("E_CONDITION_FALSE", id, `${name} is false`, `Requires ${name}=true.`);
      }
      case "check_not_flag": {
        const flag = Boolean(args[0]);
        const name = String(args[1] ?? "flag");
        return !flag
          ? { data: { [name]: false } }
          : fail("E_ALREADY_DECIDED", id, `${name} is already true`, "Already decided.");
      }
      case "check_any_natural": {
        const allNat = Boolean(args[0]);
        const dNat = isNatural(dealerCards, false);
        if (allNat || dNat) return { data: { natural: true } };
        return fail("E_NO_NATURAL", id, "no dealer/table natural 21", "Continue to player turn.");
      }
      case "check_hand_live": {
        const total = Number(args[0] ?? 0);
        const stood = Boolean(args[1]);
        if (!stood && total < 21) return { data: { total } };
        return fail(
          "E_HAND_COMPLETE",
          id,
          stood ? "hand already stood" : `hand total is ${total}`,
          "Hand cannot take another hit.",
        );
      }
      case "check_double": {
        const len = Number(args[0] ?? 0);
        const total = Number(args[1] ?? 0);
        const soft = Boolean(args[2]);
        const mode = String(args[3] ?? "any");
        if (len !== 2) {
          return fail(
            "E_DOUBLE_CARDS",
            id,
            `Double Down requires exactly 2 cards (have ${len})`,
            "Double Down is only available as the first action on a hand.",
          );
        }
        if (mode === "hard_9_11" && (soft || total < 9 || total > 11)) {
          return fail(
            "E_RENO_DOUBLE",
            id,
            `Reno rules allow Double Down only on hard 9-11 (have ${soft ? "soft" : "hard"} ${total})`,
            "Disable '+ Reno 9-11 Double' for Vegas Strip Double on any 2 cards.",
          );
        }
        return { data: { allowed: true, mode } };
      }
      case "check_split": {
        const pair = Boolean(args[0]);
        const count = Number(args[1] ?? 1);
        if (pair && count === 1) return { data: { split: true } };
        return fail(
          "E_CANNOT_SPLIT",
          id,
          count > 1 ? "already split (max 2 hands)" : "initial 2 cards are not an equal-value pair",
          "Split requires an initial pair of equal blackjack value.",
        );
      }
      case "check_surrender": {
        const len = Number(args[0] ?? 0);
        const count = Number(args[1] ?? 1);
        if (len === 2 && count === 1) return { data: { surrender: true } };
        return fail(
          "E_SURRENDER_WINDOW",
          id,
          "Late Surrender is only allowed on an unsplit 2-card hand",
          "Surrender must be chosen before hitting or splitting.",
        );
      }
      case "check_dealer_hit": {
        const total = Number(args[0] ?? 0);
        const soft = Boolean(args[1]);
        const rule = String(args[2] ?? "S17");
        const mustHit = total < 17 || (rule === "H17" && total === 17 && soft);
        if (mustHit) return { data: { total, soft, rule } };
        return fail(
          "E_DEALER_STANDS",
          id,
          `dealer stands on ${soft ? "soft" : "hard"} ${total} (${rule})`,
          "Settle round.",
        );
      }

      // --- Phase-2 Effects ---
      case "commit_and_deal": {
        const humanWager = Number(args[0] ?? betCents);
        insuranceBetCents = 0;
        insuranceDecided = false;
        insuranceOutcome = "";
        lastProof = null;
        dealerRevealed = false;
        handCounter += 1;

        // Auto-rebuy AI seats cleanly before round if low so AI tablemates stay funded
        for (const s of seats) {
          s.roundStakedCents = 0;
          s.roundPayoutCents = 0;
          s.lastAction = "";
          if (s.owner === "ai" && s.bankrollCents < s.defaultBetCents * 2) {
            s.bankrollCents += INITIAL_BANKROLL_CENTS;
          }
        }

        // Deal clockwise: Round 1 to each seat + dealer upcard; Round 2 to each seat + dealer hole
        /** @type {HandState[]} */
        const hands = seats.map((s) => {
          const wager = s.owner === "human" ? humanWager : s.defaultBetCents;
          s.bankrollCents -= wager;
          s.roundStakedCents += wager;
          return {
            seatId: s.id,
            seatName: s.name,
            owner: s.owner,
            aiStyle: s.aiStyle,
            cards: [drawCard()],
            wagerCents: wager,
            doubled: false,
            stood: false,
            fromSplit: false,
            surrendered: false,
            outcome: "",
            payoutCents: 0,
          };
        });
        const d1 = drawCard();
        for (const h of hands) h.cards.push(drawCard());
        const d2 = drawCard();

        // Mark individual natural 21 hands as already stood so multi-seat play skips cleanly to live seats
        for (const h of hands) {
          if (isNatural(h.cards, false)) {
            h.stood = true;
            seatById(h.seatId).lastAction = "Natural 21!";
          }
        }

        playerHands = hands;
        dealerCards = [d1, d2];
        const firstLive = findNextLiveHandIdx(-1);
        activeHandIdx = Math.max(firstLive, 0);
        banner = `Hand #${handCounter} dealt — hole card sealed in worker (SHA-256 committed).`;
        return { data: { dealt: true, hand: handCounter, upcard: d1, seats: seats.length } };
      }
      case "take_insurance": {
        const you = humanSeat();
        const ins = Math.floor(Number(args[0] ?? betCents) / 2);
        you.bankrollCents -= ins;
        you.roundStakedCents += ins;
        insuranceBetCents = ins;
        insuranceDecided = true;
        you.lastAction = `Insured ${formatCents(ins)}`;
        banner = `Took ${formatCents(ins)} Insurance (pays 2:1 if dealer has Blackjack).`;
        return { data: { insurance_cents: ins } };
      }
      case "decline_insurance": {
        insuranceDecided = true;
        humanSeat().lastAction = "No Insurance";
        banner = "Declined Insurance.";
        return { data: { insurance_cents: 0 } };
      }
      case "player_hit": {
        const hand = playerHands[activeHandIdx];
        const card = drawCard();
        hand.cards.push(card);
        const sc = scoreHand(hand.cards);
        const s = seatById(hand.seatId);
        s.lastAction = sc.total > 21 ? `Hit ${card} · Bust` : `Hit ${card} (${sc.total})`;
        banner = `${hand.seatName}: ${s.lastAction}.`;
        return { data: { seat: hand.seatId, card, total: sc.total } };
      }
      case "player_stand": {
        const hand = playerHands[activeHandIdx];
        hand.stood = true;
        const sc = scoreHand(hand.cards);
        const s = seatById(hand.seatId);
        s.lastAction = `Stand ${sc.total}`;
        banner = `${hand.seatName} stands on ${sc.total}.`;
        return { data: { seat: hand.seatId, stood: true } };
      }
      case "player_double": {
        const hand = playerHands[activeHandIdx];
        const s = seatById(hand.seatId);
        s.bankrollCents -= hand.wagerCents;
        s.roundStakedCents += hand.wagerCents;
        hand.wagerCents *= 2;
        hand.doubled = true;
        hand.stood = true;
        const card = drawCard();
        hand.cards.push(card);
        const sc = scoreHand(hand.cards);
        s.lastAction = `Double ${card} (${sc.total})`;
        banner = `${hand.seatName} doubled to ${formatCents(hand.wagerCents)} and drew ${card}.`;
        return { data: { seat: hand.seatId, card, total: sc.total, wager_cents: hand.wagerCents } };
      }
      case "player_split": {
        const hand = playerHands[activeHandIdx];
        const s = seatById(hand.seatId);
        s.bankrollCents -= hand.wagerCents;
        s.roundStakedCents += hand.wagerCents;
        const c0 = hand.cards[0];
        const c1 = hand.cards[1];
        const n0 = drawCard();
        const n1 = drawCard();
        /** @type {HandState[]} */
        const splitPair = [
          {
            seatId: hand.seatId,
            seatName: hand.seatName,
            owner: hand.owner,
            aiStyle: hand.aiStyle,
            cards: [c0, n0],
            wagerCents: hand.wagerCents,
            doubled: false,
            stood: false,
            fromSplit: true,
            surrendered: false,
            outcome: "",
            payoutCents: 0,
          },
          {
            seatId: hand.seatId,
            seatName: hand.seatName,
            owner: hand.owner,
            aiStyle: hand.aiStyle,
            cards: [c1, n1],
            wagerCents: hand.wagerCents,
            doubled: false,
            stood: false,
            fromSplit: true,
            surrendered: false,
            outcome: "",
            payoutCents: 0,
          },
        ];
        playerHands.splice(activeHandIdx, 1, ...splitPair);
        s.lastAction = `Split ${c0[0]}s`;
        banner = `${hand.seatName} split into 2 hands (${c0}+${n0} & ${c1}+${n1}).`;
        return { data: { seat: hand.seatId, split: true } };
      }
      case "player_surrender": {
        const hand = playerHands[activeHandIdx];
        const s = seatById(hand.seatId);
        const refund = Math.floor(hand.wagerCents / 2);
        s.bankrollCents += refund;
        s.roundPayoutCents += refund;
        hand.surrendered = true;
        hand.stood = true;
        hand.outcome = "surrender";
        hand.payoutCents = refund;
        s.lastAction = `Fold +${formatCents(refund)}`;
        banner = `${hand.seatName} surrendered — refunded ${formatCents(refund)}.`;
        return { data: { seat: hand.seatId, surrender: true, refund_cents: refund } };
      }
      case "advance_hand": {
        const nextIdx = findNextLiveHandIdx(activeHandIdx);
        if (nextIdx >= 0) activeHandIdx = nextIdx;
        const nextHand = playerHands[activeHandIdx];
        banner = nextHand ? `Action moves to ${nextHand.seatName}.` : "Advancing hand.";
        return { data: { active_hand: activeHandIdx, seat: nextHand?.seatId ?? "" } };
      }
      case "reveal_hole": {
        dealerRevealed = true;
        const sc = scoreHand(dealerCards);
        banner = `Dealer reveals hole card ${dealerCards[1]} (${sc.soft ? "Soft " : ""}${sc.total}).`;
        return { data: { hole: dealerCards[1], dealer_total: sc.total } };
      }
      case "dealer_draw": {
        const card = drawCard();
        dealerCards.push(card);
        const sc = scoreHand(dealerCards);
        banner = `Dealer draws ${card} (${sc.soft ? "Soft " : ""}${sc.total}).`;
        return { data: { card, dealer_total: sc.total } };
      }
      case "settle_round": {
        dealerRevealed = true;
        const dScore = scoreHand(dealerCards);
        const dNat = isNatural(dealerCards, false);
        const you = humanSeat();

        if (insuranceBetCents > 0) {
          if (dNat) {
            const insPay = insuranceBetCents * 3;
            you.bankrollCents += insPay;
            you.roundPayoutCents += insPay;
            insuranceOutcome = `Insurance won +${formatCents(insuranceBetCents * 2)}`;
          } else {
            insuranceOutcome = `Insurance lost -${formatCents(insuranceBetCents)}`;
          }
        }

        /** @type {string[]} */
        const humanLabels = [];
        for (const hand of playerHands) {
          if (hand.surrendered) {
            if (hand.owner === "human") humanLabels.push("surrender");
            continue;
          }
          const s = seatById(hand.seatId);
          const pScore = scoreHand(hand.cards);
          const pNat = isNatural(hand.cards, hand.fromSplit);
          let payout = 0;
          let outcome = "lose";
          if (pScore.total > 21) {
            outcome = "bust";
            payout = 0;
          } else if (pNat && !dNat) {
            outcome = "blackjack";
            payout = hand.wagerCents + Math.floor((hand.wagerCents * 3) / 2);
          } else if (pNat && dNat) {
            outcome = "push";
            payout = hand.wagerCents;
          } else if (dNat) {
            outcome = "dealer_bj";
            payout = 0;
          } else if (dScore.total > 21 || pScore.total > dScore.total) {
            outcome = "win";
            payout = hand.wagerCents * 2;
          } else if (pScore.total === dScore.total) {
            outcome = "push";
            payout = hand.wagerCents;
          } else {
            outcome = "lose";
            payout = 0;
          }
          hand.outcome = outcome;
          hand.payoutCents = payout;
          s.bankrollCents += payout;
          s.roundPayoutCents += payout;
          if (hand.owner === "human") humanLabels.push(outcome);
        }

        for (const lbl of humanLabels) {
          if (lbl === "win" || lbl === "blackjack") stats.wins += 1;
          else if (lbl === "push") stats.pushes += 1;
          else stats.losses += 1;
        }
        const humanNet = you.roundPayoutCents - you.roundStakedCents;
        lastProof = {
          commitSha256,
          seed: privateSeed,
          deck: [...privateDeck],
          cardsDealt: deckIdx,
        };
        const netLabel = humanNet > 0 ? `+${formatCents(humanNet)}` : formatCents(humanNet);
        banner = `Hand #${handCounter} settled (${humanLabels.join(", ")}) · You ${netLabel}${insuranceOutcome ? ` · ${insuranceOutcome}` : ""}`;
        history = [
          {
            hand: handCounter,
            netCents: humanNet,
            summary: humanLabels.join(" / "),
            commit: commitSha256.slice(0, 10),
            sha: fingerprint.slice(0, 8),
          },
          ...history.slice(0, 29),
        ];
        return { data: { outcomes: humanLabels, net_cents: humanNet, dealer_total: dScore.total } };
      }
      case "reset_round": {
        playerHands = [];
        dealerCards = [];
        dealerRevealed = false;
        activeHandIdx = 0;
        insuranceBetCents = 0;
        insuranceDecided = false;
        insuranceOutcome = "";
        for (const s of seats) {
          s.roundStakedCents = 0;
          s.roundPayoutCents = 0;
          s.lastAction = "";
        }
        commitSha256 = "";
        lastProof = null;
        banner = "Place your wager and click Deal Hand.";
        return { data: { reset: true } };
      }
      default:
        return fail(
          "E_UNKNOWN_OP",
          id,
          `unregistered blackjack op '${opName}'`,
          "Register op in createBlackjackTable().",
        );
    }
  }

  function refreshProbe() {
    if (loadError) {
      probeEdges = [];
      return;
    }
    const meta = parseCanonMeta(rawCanon);
    const probeEnv = client.probe({ state, event: null, facts: buildPublicFacts() }, handleOp);
    probeEdges = normalizeProbe(probeEnv, meta.edges, state);
  }

  function advanceAutomatedStates(drainDealer = !stepDealer) {
    let guard = 0;
    while (guard < 24 && !loadError) {
      guard += 1;
      if (state === "peek") {
        const res = client.step(
          { state, event: "resolve_peek", facts: buildPublicFacts(), dry_run: false },
          handleOp,
        );
        if (res?.data?.to) state = String(res.data.to);
        else break;
      } else if (state === "turn_check") {
        const res = client.step(
          { state, event: "resolve_turn", facts: buildPublicFacts(), dry_run: false },
          handleOp,
        );
        if (res?.data?.to) state = String(res.data.to);
        else break;
      } else if (state === "dealer_turn" && drainDealer) {
        const res = client.step(
          { state, event: "dealer_step", facts: buildPublicFacts(), dry_run: false },
          handleOp,
        );
        if (res?.data?.to) state = String(res.data.to);
        else break;
      } else {
        break;
      }
    }
  }

  /** Execute exactly ONE dealer draw/settle step during dealer_turn for 1-by-1 animation. */
  function stepDealerOnce() {
    if (loadError || state !== "dealer_turn") return getPublicSnapshot();
    const res = client.step(
      { state, event: "dealer_step", facts: buildPublicFacts(), dry_run: false },
      handleOp,
    );
    if (res?.data?.to) state = String(res.data.to);
    refreshProbe();
    return getPublicSnapshot();
  }

  function reloadCanon() {
    /** @type {Array<{ file: string, content: string }>} */
    const sources = [{ file: "base.jsonl", content: ruleFiles.get("base.jsonl") ?? "" }];
    for (const id of activeOverlays) {
      const ov = OVERLAY_CATALOG.find((o) => o.id === id);
      if (ov) sources.push({ file: ov.file, content: ruleFiles.get(ov.file) ?? "" });
    }
    const composed = composeCanonWithMap(sources);
    rawCanon = composed.text;
    canonLines = composed.lines;
    recordMap = composed.recordMap;

    const loaded = client.load(composed.text);
    if (loaded?.errors) {
      loadError = loaded.errors[0] ?? { code: "E_LOAD", msg: ["Load failed"] };
      fingerprint = "";
      probeEdges = [];
      return;
    }
    const validated = client.validate();
    if (validated?.errors) {
      loadError = validated.errors[0] ?? { code: "E_VALIDATE", msg: ["Validation failed"] };
      fingerprint = "";
      probeEdges = [];
      return;
    }
    loadError = null;
    fingerprint = String(loaded?.data?.fingerprint ?? "");
    refreshProbe();
  }

  function initBaseline() {
    const baseText = composeCanonWithMap([
      { file: "base.jsonl", content: ruleFiles.get("base.jsonl") ?? "" },
    ]).text;
    const res = client.load(baseText);
    baselineSha = String(res?.data?.fingerprint ?? "");
    reloadCanon();
  }

  /** @param {"three" | "solo"} mode */
  function setTableMode(mode) {
    const next = mode === "solo" ? "solo" : "three";
    if (next === tableMode && (state === "betting" || state === "settled"))
      return getPublicSnapshot();
    const keepBank = humanSeat().bankrollCents;
    tableMode = next;
    if (state !== "betting") {
      state = "betting";
      playerHands = [];
      dealerCards = [];
      dealerRevealed = false;
      activeHandIdx = 0;
      commitSha256 = "";
      lastProof = null;
    }
    seats = createSeats(keepBank);
    banner =
      tableMode === "three" ? "3-Seat table active (Ada · You · Max)." : "Solo table active.";
    refreshProbe();
    return getPublicSnapshot();
  }

  /** @param {{ seed?: string, fixedTop?: string[] }} [opts] */
  async function deal(opts = {}) {
    if (loadError) return getPublicSnapshot();
    if (state === "settled") act("new_hand");
    if (state !== "betting") return getPublicSnapshot();

    const built = buildShuffledDeck(opts.seed, opts.fixedTop);
    privateSeed = built.seed;
    privateDeck = built.deck;
    deckIdx = 0;
    commitSha256 = await sha256Hex(`${privateSeed}:${privateDeck.join(",")}`);

    const res = client.step(
      { state, event: "deal", facts: buildPublicFacts(), dry_run: false },
      handleOp,
    );
    if (res?.data?.to) {
      state = String(res.data.to);
      advanceAutomatedStates();
    } else if (res?.errors?.[0]) {
      banner = `${res.errors[0].code}: ${res.errors[0].msg?.[0] ?? "Cannot deal"}`;
    }
    refreshProbe();
    return getPublicSnapshot();
  }

  /** @param {string} eventName */
  function act(eventName) {
    if (loadError) return getPublicSnapshot();
    const res = client.step(
      { state, event: eventName, facts: buildPublicFacts(), dry_run: false },
      handleOp,
    );
    if (res?.data?.to) {
      state = String(res.data.to);
      advanceAutomatedStates();
    } else if (res?.errors?.[0]) {
      banner = `${res.errors[0].code}: ${res.errors[0].msg?.[0] ?? "Blocked"}`;
    }
    refreshProbe();
    return getPublicSnapshot();
  }

  /** Execute exactly ONE FoW-safe decision for the currently active AI seat (for smooth browser pacing). */
  function stepAiOnce() {
    if (loadError || state !== "player_turn") return getPublicSnapshot();
    const active = playerHands[activeHandIdx];
    if (active?.owner !== "ai") return getPublicSnapshot();
    const snap = getPublicSnapshot();
    const move = pickBasicStrategy(snap, active.aiStyle ?? "basic");
    if (move) act(move);
    return getPublicSnapshot();
  }

  /** @param {number} cents */
  function setBet(cents) {
    if (state !== "betting" && state !== "settled") return getPublicSnapshot();
    betCents = Math.max(1000, Math.min(50000, Math.trunc(cents)));
    humanSeat().defaultBetCents = betCents;
    refreshProbe();
    return getPublicSnapshot();
  }

  /** @param {string} overlayId */
  function toggleOverlay(overlayId) {
    const has = activeOverlays.includes(overlayId);
    activeOverlays = has
      ? activeOverlays.filter((id) => id !== overlayId)
      : [...activeOverlays, overlayId];
    reloadCanon();
    return getPublicSnapshot();
  }

  /** @param {string[]} overlays */
  function setOverlays(overlays) {
    activeOverlays = [...overlays];
    reloadCanon();
    return getPublicSnapshot();
  }

  /** @param {string[]} filters */
  function runTagCheck(filters) {
    if (loadError) return getPublicSnapshot();
    const res = client.check({ targets: [], filters, facts: buildPublicFacts() }, handleOp);
    lastCheck = { filters, envelope: res };
    return getPublicSnapshot();
  }

  function rebuy() {
    humanSeat().bankrollCents += INITIAL_BANKROLL_CENTS;
    banner = `Rebought ${formatCents(INITIAL_BANKROLL_CENTS)} in chips.`;
    refreshProbe();
    return getPublicSnapshot();
  }

  function resetAll() {
    client.clear();
    state = "betting";
    betCents = DEFAULT_BET_CENTS;
    seats = createSeats(INITIAL_BANKROLL_CENTS);
    playerHands = [];
    dealerCards = [];
    dealerRevealed = false;
    activeHandIdx = 0;
    insuranceBetCents = 0;
    insuranceDecided = false;
    insuranceOutcome = "";
    commitSha256 = "";
    lastProof = null;
    history = [];
    activeOverlays = [];
    lastCheck = null;
    handCounter = 0;
    stats.wins = 0;
    stats.pushes = 0;
    stats.losses = 0;
    banner = "Table reset to $1,000.00 Vegas Strip S17.";
    reloadCanon();
    return getPublicSnapshot();
  }

  /** Play an entire hand to settlement using FoW-safe strategy bots for every seat (used by Auto-Play & 200-hand fuzzer). */
  /** @param {{ seed?: string, fixedTop?: string[] }} [opts] */
  async function playBotHand(opts = {}) {
    if (loadError) return getPublicSnapshot();
    if (state === "settled") act("new_hand");
    if (state === "betting") await deal(opts);
    let guard = 0;
    while (state !== "settled" && state !== "betting" && guard < 40) {
      guard += 1;
      if (state === "dealer_turn") {
        stepDealerOnce();
        continue;
      }
      const snap = getPublicSnapshot();
      const active = snap.playerHands[snap.activeHandIdx];
      const style = active?.owner === "ai" ? (active.aiStyle ?? "basic") : "basic";
      const move = pickBasicStrategy(snap, style);
      if (!move) break;
      act(move);
    }
    return getPublicSnapshot();
  }

  /** Public Information-Set snapshot safe to post across Worker boundary. */
  function getPublicSnapshot() {
    const you = humanSeat();
    const visibleDealer = dealerRevealed
      ? [...dealerCards]
      : dealerCards.length > 0
        ? [dealerCards[0], "??"]
        : [];
    const dealerScore = dealerRevealed
      ? scoreHand(dealerCards)
      : dealerCards.length > 0
        ? scoreHand([dealerCards[0]])
        : { total: 0, soft: false };
    const activeHand = playerHands[activeHandIdx] ?? null;

    return {
      state,
      tableMode,
      bankrollCents: you.bankrollCents,
      betCents,
      roundStakedCents: you.roundStakedCents,
      roundPayoutCents: you.roundPayoutCents,
      insuranceBetCents,
      commitSha256,
      handCounter,
      cardsDealt: deckIdx,
      stats: { ...stats },
      seats: seats.map((s) => ({ ...s })),
      dealerCards: visibleDealer,
      dealerUpcard: dealerCards[0] ?? null,
      dealerRevealed,
      dealerTotal: dealerScore.total,
      dealerSoft: dealerScore.soft,
      playerHands: playerHands.map((h) => ({ ...h, cards: [...h.cards] })),
      activeHandIdx,
      activeSeatId: state === "player_turn" && activeHand ? activeHand.seatId : null,
      activeIsAi: Boolean(state === "player_turn" && activeHand?.owner === "ai"),
      proof: lastProof,
      history: [...history],
      activeOverlays: [...activeOverlays],
      rawCanon,
      canonLines,
      recordEntries: [...recordMap.entries()],
      baselineSha,
      fingerprint,
      loadError,
      probeEdges,
      lastCheck,
      banner,
    };
  }

  return {
    initBaseline,
    reloadCanon,
    setTableMode,
    deal,
    act,
    stepAiOnce,
    stepDealerOnce,
    setBet,
    toggleOverlay,
    setOverlays,
    runTagCheck,
    rebuy,
    resetAll,
    playBotHand,
    getPublicSnapshot,
  };
}
