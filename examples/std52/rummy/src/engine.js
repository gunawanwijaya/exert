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

/**
 * @typedef {{ id: string, op: string, ok: boolean, durationMs: number, input: unknown, output: unknown }} TraceResume
 *
 * @typedef {{ seq: number, opcode: number, opName: string, summary: string, ok: boolean, input: unknown, output: unknown, durationMs: number, resumes: TraceResume[] }} TraceEntry
 */
export const TARGET_MATCH_SCORE = 500;

export const OVERLAY_CATALOG = [
  {
    id: "indo-scoring",
    file: "indo-scoring.jsonl",
    label: "+ Indo Scoring",
    short: "Indo Pts",
    kind: "policy",
    summary: "2-10=5, JQK=10, A=15; melds(+) minus deadwood(-); close bonus +50/+100/+150",
  },
  {
    id: "ace-high-only",
    file: "ace-high-only.jsonl",
    label: "+ Ace High Only",
    short: "Ace High",
    kind: "policy",
    summary: "Allows Q-K-A runs; rejects A-2-3 with E_ACE_LOW_FORBIDDEN",
  },
  {
    id: "no-cross-band",
    file: "no-cross-band.jsonl",
    label: "+ No Cross-Band",
    short: "No 9-T-J",
    kind: "policy",
    summary:
      "Splits runs into Number (2-10) and Court (J-Q-K-A); blocks 9-10-J with E_RUN_CROSS_BAND",
  },
  {
    id: "wajib-turun",
    file: "wajib-turun.jsonl",
    label: "+ Wajib Turun",
    short: "Wajib Turun",
    kind: "policy",
    summary: "Eaten discard card must be melded immediately before discarding",
  },
  {
    id: "dasar-seri",
    file: "dasar-seri.jsonl",
    label: "+ Dasar Seri",
    short: "Seri First",
    kind: "policy",
    summary:
      "Series first (suited run or 4 Aces; 3 Aces = Set only) before Sets, lay-offs, or discarding Aces",
  },
  {
    id: "no-middle-pick",
    file: "no-middle-pick.jsonl",
    label: "+ No Middle Pick",
    short: "Edge Only",
    kind: "policy",
    summary:
      "Targeted card must sit at run edge or in a Set (implies Wajib Turun; scooped cards unrestricted once target melds)",
  },
  {
    id: "no-rediscard",
    file: "no-rediscard.jsonl",
    label: "+ No Rediscard",
    short: "No Rediscard",
    kind: "policy",
    summary: "Blocks discarding the exact top card just eaten from Discard (Classic + house rule)",
  },
  {
    id: "stack-dig",
    file: "stack-dig.jsonl",
    label: "+ Stack Dig (Strict)",
    short: "Dig Strict",
    kind: "policy",
    summary: "Makan Tengah: dig k cards deep only if buried target melds with >= 2 cards in hand",
  },
  {
    id: "bad-kind-override",
    file: "bad-kind-override.jsonl",
    label: "+ Bad Kind Clash",
    short: "Bad Kind",
    kind: "guard",
    summary: "Overrides gate g_pick_depth_ok with kind=fact -> E_OVERLAY_KIND",
  },
];

export const REMI_INDONESIA_OVERLAYS = [
  "indo-scoring",
  "ace-high-only",
  "no-cross-band",
  "wajib-turun",
  "dasar-seri",
  "no-middle-pick",
  "no-rediscard",
  "stack-dig",
];

const RANKS = ["A", "2", "3", "4", "5", "6", "7", "8", "9", "T", "J", "Q", "K"];
const SUITS = ["S", "H", "D", "C"];
const SUIT_ORDER = /** @type {Record<string, number>} */ ({ S: 0, H: 1, C: 2, D: 3 });

/** @returns {string[]} */
export function standardDeck() {
  /** @type {string[]} */
  const out = [];
  for (const s of SUITS) {
    for (const r of RANKS) out.push(r + s);
  }
  return out;
}

/** @param {string} card */
export function rankLow(card) {
  const r = card[0];
  if (r === "A") return 1;
  if (r === "T") return 10;
  if (r === "J") return 11;
  if (r === "Q") return 12;
  if (r === "K") return 13;
  return Number(r) || 0;
}

/** @param {string} card */
export function rankHigh(card) {
  const r = card[0];
  if (r === "A") return 14;
  return rankLow(card);
}

/** @param {string} card */
export function isNumberCard(card) {
  const r = card[0];
  return r !== "A" && r !== "J" && r !== "Q" && r !== "K";
}

/** @param {string} card */
export function isCourtOrAce(card) {
  const r = card[0];
  return r === "J" || r === "Q" || r === "K" || r === "A";
}

/** @param {string[]} cards */
export function isFourAces(cards) {
  if (cards.length !== 4) return false;
  const suits = new Set(cards.map((c) => c[1]));
  return suits.size === 4 && cards.every((c) => c[0] === "A");
}

/** @param {string} card @param {"classic" | "indo"} mode */
export function cardPoints(card, mode) {
  const r = card[0];
  if (mode === "indo") {
    if (r === "A") return 15;
    if (r === "J" || r === "Q" || r === "K") return 10;
    return 5;
  }
  if (r === "A") return 1;
  if (r === "T" || r === "J" || r === "Q" || r === "K") return 10;
  return Number(r) || 0;
}

/** @param {string[]} cards @param {"classic" | "indo"} mode */
export function sumCardPoints(cards, mode) {
  let sum = 0;
  for (const c of cards) sum += cardPoints(c, mode);
  return sum;
}

/** @param {string | null} closingCard @param {"classic" | "indo"} mode */
export function closingBonusPoints(closingCard, mode) {
  if (mode !== "indo") return 0;
  if (!closingCard) return 50;
  const r = closingCard[0];
  if (r === "A") return 150;
  if (r === "J" || r === "Q" || r === "K") return 100;
  return 50;
}

/** @param {string[]} cards @param {"suit" | "rank"} sortMode @param {boolean} aceHigh */
export function sortCards(cards, sortMode, aceHigh) {
  const rVal = aceHigh ? rankHigh : rankLow;
  return [...cards].sort((a, b) => {
    if (sortMode === "rank") {
      const dr = rVal(a) - rVal(b);
      if (dr !== 0) return dr;
      return (SUIT_ORDER[a[1]] ?? 0) - (SUIT_ORDER[b[1]] ?? 0);
    }
    const ds = (SUIT_ORDER[a[1]] ?? 0) - (SUIT_ORDER[b[1]] ?? 0);
    if (ds !== 0) return ds;
    return rVal(a) - rVal(b);
  });
}

/** @param {string[]} cards */
export function classifyMeld(cards) {
  const bad = {
    valid: false,
    kind: /** @type {"set" | "run" | null} */ (null),
    sorted: /** @type {string[]} */ ([]),
    aceLow: false,
    crossBand: false,
    isSeries: false,
  };
  if (cards.length < 3) return bad;
  const uniq = new Set(cards);
  if (uniq.size !== cards.length) return bad;

  if (cards.length <= 4) {
    const r0 = cards[0][0];
    const suits = new Set(cards.map((c) => c[1]));
    if (cards.every((c) => c[0] === r0) && suits.size === cards.length) {
      const sorted = [...cards].sort((a, b) => (SUIT_ORDER[a[1]] ?? 0) - (SUIT_ORDER[b[1]] ?? 0));
      return {
        valid: true,
        kind: /** @type {"set"} */ ("set"),
        sorted,
        aceLow: false,
        crossBand: false,
        isSeries: isFourAces(sorted),
      };
    }
  }

  const s0 = cards[0][1];
  if (!cards.every((c) => c[1] === s0)) return bad;
  const crossBand = cards.some(isNumberCard) && cards.some(isCourtOrAce);

  const byHigh = [...cards].sort((a, b) => rankHigh(a) - rankHigh(b));
  let okHigh = true;
  for (let i = 1; i < byHigh.length; i += 1) {
    if (rankHigh(byHigh[i]) !== rankHigh(byHigh[i - 1]) + 1) {
      okHigh = false;
      break;
    }
  }
  if (okHigh)
    return {
      valid: true,
      kind: /** @type {"run"} */ ("run"),
      sorted: byHigh,
      aceLow: false,
      crossBand,
      isSeries: true,
    };

  const byLow = [...cards].sort((a, b) => rankLow(a) - rankLow(b));
  let okLow = true;
  for (let i = 1; i < byLow.length; i += 1) {
    if (rankLow(byLow[i]) !== rankLow(byLow[i - 1]) + 1) {
      okLow = false;
      break;
    }
  }
  if (okLow)
    return {
      valid: true,
      kind: /** @type {"run"} */ ("run"),
      sorted: byLow,
      aceLow: true,
      crossBand,
      isSeries: true,
    };
  return bad;
}

/** @param {string} card @param {any} meld @param {boolean} aceHighOnly @param {boolean} noCrossBand */
export function canLayoffCard(card, meld, aceHighOnly, noCrossBand) {
  if (meld.cards.includes(card))
    return {
      ok: false,
      sorted: /** @type {string[]} */ ([]),
      aceLow: false,
      crossBandBlocked: false,
    };
  const res = classifyMeld([...meld.cards, card]);
  if (!res.valid || res.kind !== meld.kind)
    return { ok: false, sorted: [], aceLow: false, crossBandBlocked: false };
  if (aceHighOnly && res.aceLow)
    return { ok: false, sorted: [], aceLow: false, crossBandBlocked: false };
  if (noCrossBand && res.crossBand)
    return { ok: false, sorted: [], aceLow: false, crossBandBlocked: true };
  return { ok: true, sorted: res.sorted, aceLow: res.aceLow, crossBandBlocked: false };
}

/** @param {string[]} pool @param {string} requiredCard @param {{ aceHighOnly: boolean, noCrossBand: boolean, seriesOnly: boolean, noMiddlePick?: boolean}} opts */
export function findMeldsContaining(pool, requiredCard, opts) {
  const { aceHighOnly, noCrossBand, seriesOnly, noMiddlePick = false } = opts;
  /** @type {Array<{ kind: "set" | "run", cards: string[], aceLow: boolean, isSeries: boolean }>} */
  const out = [];
  const uniqPool = [...new Set([...pool, requiredCard])];
  const suit = requiredCard[1];
  const suited = uniqPool.filter((c) => c[1] === suit);

  /** @param {string[]} cand */
  const pushRunIfOk = (cand) => {
    if (cand.length < 3 || !cand.includes(requiredCard)) return;
    const cls = classifyMeld(cand);
    if (
      cls.valid &&
      cls.kind === "run" &&
      !(aceHighOnly && cls.aceLow) &&
      !(noCrossBand && cls.crossBand)
    ) {
      out.push({ kind: "run", cards: cls.sorted, aceLow: cls.aceLow, isSeries: true });
    }
  };

  /** @param {string[]} subset @param {boolean} useLow */
  const collectRunsFrom = (subset, useLow) => {
    const valFn = useLow ? rankLow : rankHigh;
    const sorted = [...subset].sort((a, b) => valFn(a) - valFn(b));
    let start = 0;
    while (start < sorted.length) {
      let end = start;
      while (end + 1 < sorted.length && valFn(sorted[end + 1]) === valFn(sorted[end]) + 1) end += 1;
      const chain = sorted.slice(start, end + 1);
      if (chain.length >= 3 && chain.includes(requiredCard)) {
        if (noMiddlePick) {
          const pos = chain.indexOf(requiredCard);
          pushRunIfOk(chain.slice(0, pos + 1));
          pushRunIfOk(chain.slice(pos));
        } else {
          pushRunIfOk(chain);
        }
      }
      start = end + 1;
    }
  };

  if (noCrossBand) {
    collectRunsFrom(suited.filter(isNumberCard(requiredCard) ? isNumberCard : isCourtOrAce), false);
  } else {
    collectRunsFrom(suited, false);
    if (!aceHighOnly) collectRunsFrom(suited, true);
  }

  const sameRank = uniqPool.filter((c) => c[0] === requiredCard[0]);
  if (sameRank.length >= 3) {
    const cls = classifyMeld(sameRank);
    if (cls.valid && cls.kind === "set" && (!seriesOnly || cls.isSeries)) {
      out.push({ kind: "set", cards: cls.sorted, aceLow: false, isSeries: cls.isSeries });
    }
  }

  const seen = new Set();
  return out.filter((m) => {
    const k = m.cards.join(",");
    if (seen.has(k)) return false;
    seen.add(k);
    return true;
  });
}

/** @param {string[]} hand @param {{ aceHighOnly: boolean, noCrossBand: boolean, seriesOnly: boolean, noMiddlePick?: boolean }} opts */
/** @param {string[]} hand @param {{ aceHighOnly: boolean, noCrossBand: boolean, seriesOnly: boolean }} opts */
export function findAllMeldsInHand(hand, opts) {
  /** @type {Array<{ kind: "set" | "run", cards: string[], aceLow: boolean, isSeries: boolean }>} */
  const out = [];
  const seen = new Set();
  for (const c of hand) {
    for (const m of findMeldsContaining(hand, c, opts)) {
      const k = m.cards.join(",");
      if (!seen.has(k)) {
        seen.add(k);
        out.push(m);
      }
    }
  }
  return out;
}

/** @param {any} ctx */
export function analyzeDiscardPick(ctx) {
  const {
    hand,
    discard,
    pickDepth,
    tableMelds,
    aceHighOnly,
    noCrossBand,
    dasarSeri,
    seatHasPureSeri,
  } = ctx;
  if (discard.length === 0 || pickDepth < 1 || pickDepth > discard.length) {
    return {
      targetCard: null,
      scooped: [],
      canMeldHandOnly: false,
      canMeldHandSeri: false,
      canMeldHandEdge: false,
      canMeldHandEdgeSeri: false,
      canLayoffTop: false,
    };
  }
  const idx = discard.length - pickDepth;
  const targetCard = discard[idx];
  const scooped = discard.slice(idx + 1);
  const allowLayoff = !(dasarSeri && !seatHasPureSeri);
  const canLayoffTop =
    allowLayoff &&
    tableMelds.some(
      (/** @type {any} */ m) => canLayoffCard(targetCard, m, aceHighOnly, noCrossBand).ok,
    );
  const handSeris = findMeldsContaining(hand, targetCard, {
    aceHighOnly,
    noCrossBand,
    seriesOnly: true,
    noMiddlePick: false,
  });
  const handAll = findMeldsContaining(hand, targetCard, {
    aceHighOnly,
    noCrossBand,
    seriesOnly: false,
    noMiddlePick: false,
  });
  const handEdgeSeris = findMeldsContaining(hand, targetCard, {
    aceHighOnly,
    noCrossBand,
    seriesOnly: true,
    noMiddlePick: true,
  });
  const handEdgeAll = findMeldsContaining(hand, targetCard, {
    aceHighOnly,
    noCrossBand,
    seriesOnly: false,
    noMiddlePick: true,
  });
  return {
    targetCard,
    scooped,
    canMeldHandOnly: handAll.length > 0,
    canMeldHandSeri: handSeris.length > 0,
    canMeldHandEdge: handEdgeAll.length > 0,
    canMeldHandEdgeSeri: handEdgeSeris.length > 0,
    canLayoffTop,
  };
}

/** @param {string} text @returns {Promise<string>} */
/** @param {string} text @returns {Promise<string>} */
export async function sha256Hex(text) {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

/** @param {any} proof @param {string} expectedCommit @param {string[]} observedCards */
export async function verifyRoundProof(proof, expectedCommit, observedCards) {
  const recomputed = await sha256Hex(`${proof.seed}:${proof.deck.join(",")}`);
  const hashMatches = recomputed === expectedCommit && recomputed === proof.commitSha256;
  const prefix = proof.deck.slice(0, proof.cardsDealt);
  return {
    verified: hashMatches && observedCards.every((c) => prefix.includes(c)),
    recomputed,
    expectedCommit,
  };
}

function seededRandom(/** @type {string} */ seedStr) {
  let h = 2166136261 >>> 0;
  for (let i = 0; i < seedStr.length; i += 1) {
    h ^= seedStr.charCodeAt(i);
    h = Math.imul(h, 16777619) >>> 0;
  }
  let a = h >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), a | 1);
    t = (t + Math.imul(t ^ (t >>> 7), t | 61)) ^ t;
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
    seed = [...buf].map((b) => b.toString(16).padStart(2, "0")).join("");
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
    [rest[i], rest[j]] = [rest[j], rest[i]];
  }
  return { seed, deck: [...fixedTop, ...rest] };
}

/** @param {Array<{ file: string, content: string }>} sources */
export function composeCanonWithMap(sources) {
  /** @type {Array<{ composedLine: number, file: string, fileLine: number, text: string, id: string | null, kind: string | null, override: boolean }>} */
  const lines = [];
  /** @type {Map<string, any>} */
  const recordMap = new Map();
  for (const srcDoc of sources) {
    const rawLines = srcDoc.content.replace(/\r\n/g, "\n").split("\n");
    for (let i = 0; i < rawLines.length; i += 1) {
      const trimmed = rawLines[i].trimEnd();
      if (!trimmed.trim()) continue;
      const composedLine = lines.length + 1;
      const fileLine = i + 1;
      let id = null;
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
              desc: String(rec.desc ?? ""),
              enabled: rec.enabled !== false,
              onDisabled: String(rec.on_disabled ?? "reject"),
              overridden: Boolean(prev),
              history,
            });
          }
        }
      } catch {}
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
  return { text: lines.length ? `${lines.map((l) => l.text).join("\n")}\n` : "", lines, recordMap };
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
  let initial = "ready";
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
    } catch {}
  }
  return { initial, edges: [...edges.values()], states, gates, tools };
}

/** @param {string[] | Uint8Array | ArrayBuffer} source */
export async function loadExertWasm(source) {
  if (source instanceof Uint8Array || source instanceof ArrayBuffer) {
    const buf = source instanceof ArrayBuffer ? source : new Uint8Array(source).buffer;
    const { instance } = await WebAssembly.instantiate(buf, {});
    return { instance, sourceLabel: "bytes", byteLength: buf.byteLength };
  }
  const errors = [];
  for (const url of source) {
    try {
      const res = await fetch(url);
      if (!res.ok) {
        errors.push(`${url} -> HTTP ${res.status}`);
        continue;
      }
      const buf = await res.arrayBuffer();
      const b = new Uint8Array(buf, 0, 4);
      if (buf.byteLength < 4 || b[0] !== 0 || b[1] !== 0x61 || b[2] !== 0x73 || b[3] !== 0x6d) {
        errors.push(`${url} -> non-WASM`);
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

/** @param {WebAssembly.Instance} instance @param {(entry: any) => void} [onTrace] */
export function createExertClient(instance, onTrace) {
  const exp = /** @type {any} */ (instance.exports);
  const enc = new TextEncoder();
  const dec = new TextDecoder();
  let seq = 0;

  /** @param {number} opcode @param {string} textInput */
  function callWasm(opcode, textInput) {
    const t0 = typeof performance !== "undefined" ? performance.now() : Date.now();
    const raw = enc.encode(textInput);
    const inPtr = raw.length > 0 ? exp.alloc(raw.length) : 0;
    if (raw.length > 0) new Uint8Array(exp.memory.buffer, inPtr, raw.length).set(raw);
    const packed = BigInt(exp.exert_call(opcode, inPtr, raw.length));
    if (raw.length > 0) exp.dealloc(inPtr, raw.length);
    const outPtr = Number((packed >> 32n) & 0xffffffffn);
    const outLen = Number(packed & 0xffffffffn);
    const outBytes = new Uint8Array(exp.memory.buffer, outPtr, outLen).slice();
    if (outLen > 0) exp.dealloc(outPtr, outLen);
    const output = JSON.parse(dec.decode(outBytes));
    return {
      output,
      durationMs: (typeof performance !== "undefined" ? performance.now() : Date.now()) - t0,
    };
  }

  /** @param {number} opcode @param {string} summary @param {unknown} input @param {unknown} output @param {number} durationMs @param {any[]} resumes */
  function emitTrace(opcode, summary, input, output, durationMs, resumes) {
    if (!onTrace) return;
    seq += 1;
    const out = /** @type {any} */ (output);
    const ok = !Array.isArray(out?.errors) && !out?.data?.faulted;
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
    emitTrace(
      opcode,
      summary,
      textInput.length > 200 ? `${textInput.slice(0, 200)}...` : textInput,
      output,
      durationMs,
      [],
    );
    return output;
  }

  /** @param {number} opcode @param {Record<string, unknown>} req @param {(c: any) => any} handleOp @param {string} summary */
  function drive(opcode, req, handleOp, summary) {
    const first = callWasm(opcode, JSON.stringify(req));
    let out = first.output;
    let totalMs = first.durationMs;
    /** @type {any[]} */
    const resumes = [];
    let guard = 0;
    while (guard < 64) {
      guard += 1;
      const callReq = out?.call ?? out?.Call?.call ?? out?.data?.call;
      if (!callReq) break;
      const t0 = typeof performance !== "undefined" ? performance.now() : Date.now();
      const envelope = handleOp(callReq);
      const opMs = (typeof performance !== "undefined" ? performance.now() : Date.now()) - t0;
      const hop = callWasm(
        OP_RESUME,
        JSON.stringify({ id: callReq.id, envelope, elapsed_ms: Math.max(0, Math.round(opMs)) }),
      );
      totalMs += opMs + hop.durationMs;
      const h = callReq.handler ?? {};
      resumes.push({
        id: String(callReq.id ?? ""),
        op: String(h.op ?? h.Op?.op ?? "op"),
        ok: !Array.isArray(envelope.errors),
        durationMs: Number((opMs + hop.durationMs).toFixed(3)),
        input: h.args ?? h.Op?.args ?? [],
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
    load: (/** @type {string} */ jsonl) =>
      callSimple(OP_LOAD, jsonl, `load ${jsonl.split("\n").filter(Boolean).length} rows`),
    validate: () => callSimple(OP_VALIDATE, "", "static DAG/FSA validate"),
    check: (/** @type {any} */ req, /** @type {(c: any) => any} */ handleOp) =>
      drive(OP_CHECK, req, handleOp, `check ${(req.filters ?? []).join(",") || "all"}`),
    probe: (/** @type {any} */ req, /** @type {(c: any) => any} */ handleOp) =>
      drive(OP_PROBE, req, handleOp, `probe ${String(req.state ?? "")}`),
    step: (/** @type {any} */ req, /** @type {(c: any) => any} */ handleOp) =>
      drive(
        OP_STEP,
        req,
        handleOp,
        (req.dry_run ? "dry-run " : "step ") +
          String(req.state ?? "") +
          " -> " +
          String(req.event ?? ""),
      ),
  };
}

/** Pick canonical headline eat/dig gate error matching OP_PROBE and inline Discard precedence.
 * @param {Array<{ code?: string, msg?: string[] }>} [errors]
 */
export function primaryEatError(errors) {
  if (!Array.isArray(errors) || errors.length === 0) return null;
  const order = [
    "E_DISCARD_EMPTY",
    "E_STACK_DIG_DISABLED",
    "E_NO_MIDDLE_PICK",
    "E_NEED_PURE_SERI",
    "E_TARGET_UNMELDABLE",
  ];
  for (const code of order) {
    const hit = errors.find((e) => e?.code === code);
    if (hit) return hit;
  }
  return errors[0] ?? null;
}

/** @param {any} probeEnvelope @param {any[]} canonEdges @param {string} currentState */
export function normalizeProbe(probeEnvelope, canonEdges, currentState) {
  const outgoing = canonEdges
    .filter((e) => e.from === currentState && e.enabled !== false)
    .sort((a, b) => Number(b.priority ?? 0) - Number(a.priority ?? 0));
  const data = probeEnvelope?.data ?? {};
  const rawPassable = Array.isArray(data.passable) ? data.passable : [];
  const rawBlocked = data.blocked && typeof data.blocked === "object" ? data.blocked : {};
  /** @type {Map<string, any>} */
  const passMap = new Map();
  for (const item of rawPassable) {
    if (typeof item === "string") passMap.set(item, { edge: item, waived: [] });
    else if (item && typeof item === "object") {
      const k = String(item.edge ?? item.edge_id ?? item.id ?? item.on ?? "");
      if (k) passMap.set(k, item);
    }
  }
  return outgoing.map((edge) => {
    const id = String(edge.id);
    const on = String(edge.on);
    const passInfo = passMap.get(id) ?? passMap.get(on) ?? null;
    const blockedRaw = rawBlocked[id] ?? rawBlocked[on];
    const errors = Array.isArray(blockedRaw)
      ? blockedRaw
      : Array.isArray(blockedRaw?.errors)
        ? blockedRaw.errors
        : blockedRaw?.code
          ? [blockedRaw]
          : [];
    return {
      id,
      on,
      to: String(edge.to),
      desc: String(edge.desc ?? ""),
      passable: Boolean(passInfo),
      waived: Array.isArray(passInfo?.waived) ? passInfo.waived.map(String) : [],
      errors,
    };
  });
}

function buildSeats(
  /** @type {2 | 3 | 4} */ seatCount,
  /** @type {Record<string, number>} */ savedScores = {},
) {
  const t =
    seatCount === 2
      ? [
          { id: "you", name: "You", owner: "human", aiStyle: null },
          { id: "ai_ada", name: "Ada", owner: "ai", aiStyle: "basic" },
        ]
      : seatCount === 3
        ? [
            { id: "you", name: "You", owner: "human", aiStyle: null },
            { id: "ai_ada", name: "Ada", owner: "ai", aiStyle: "basic" },
            { id: "ai_max", name: "Max", owner: "ai", aiStyle: "bold" },
          ]
        : [
            { id: "you", name: "You", owner: "human", aiStyle: null },
            { id: "ai_budi", name: "Budi", owner: "ai", aiStyle: "calm" },
            { id: "ai_ada", name: "Ada", owner: "ai", aiStyle: "basic" },
            { id: "ai_max", name: "Max", owner: "ai", aiStyle: "bold" },
          ];
  return t.map((x) => ({
    ...x,
    cards: [],
    totalScore: Number(savedScores[x.id] ?? 0),
    roundMeldPts: 0,
    roundDelta: 0,
    hasPureSeri: false,
    lastAction: "",
  }));
}

function cardKeepValue(
  /** @type {string} */ card,
  /** @type {string[]} */ hand,
  /** @type {"classic" | "indo"} */ mode,
  /** @type {boolean} */ aceHighOnly,
  /** @type {boolean} */ noCrossBand,
) {
  let syn = 0;
  const rVal = aceHighOnly ? rankHigh : rankLow;
  const myRank = rVal(card);
  const myNum = isNumberCard(card);
  for (const other of hand) {
    if (other === card) continue;
    if (other[0] === card[0]) syn += card[0] === "A" ? 18 : 14;
    if (other[1] === card[1] && (!noCrossBand || isNumberCard(other) === myNum)) {
      const dist = Math.abs(rVal(other) - myRank);
      if (dist === 1) syn += 16;
      else if (dist === 2) syn += 6;
    }
  }
  return syn - cardPoints(card, mode) * 0.65;
}

/** @param {any} view */
export function pickScopedAiMove(view) {
  const {
    state,
    hand,
    tableMelds,
    discard,
    stockCount,
    hasPureSeri,
    eatenCard,
    eatenMustMeld,
    eatenFromDig,
    eatenScooped,
    rediscardBlockedCard,
    rules,
    aiStyle,
  } = view;
  const needSeries = rules.dasarSeri && !hasPureSeri;
  const isNoMid = Boolean(rules.noMiddlePick);
  if (state === "draw_phase") {
    const maxDig =
      rules.digMode === "off" ? 1 : Math.min(discard.length, aiStyle === "bold" ? 4 : 2);
    let bestDepth = 0;
    let bestScore = -Infinity;
    for (let depth = 1; depth <= maxDig; depth += 1) {
      const info = analyzeDiscardPick({
        hand,
        discard,
        pickDepth: depth,
        tableMelds,
        aceHighOnly: rules.aceHighOnly,
        noCrossBand: rules.noCrossBand,
        dasarSeri: rules.dasarSeri,
        seatHasPureSeri: hasPureSeri,
      });
      if (!info.targetCard) continue;
      const mustSeri = needSeries && (depth > 1 || rules.wajibTurun || isNoMid);
      const hasMeld = isNoMid
        ? mustSeri
          ? info.canMeldHandEdgeSeri
          : info.canMeldHandEdge
        : mustSeri
          ? info.canMeldHandSeri
          : info.canMeldHandOnly;
      const immediateUse = depth > 1 ? hasMeld : hasMeld || (!mustSeri && info.canLayoffTop);
      if (!immediateUse) continue;
      const sc =
        cardPoints(info.targetCard, rules.scoringMode) * 2 +
        12 -
        (depth - 1) * (aiStyle === "bold" ? 4 : 8);
      if (sc > bestScore) {
        bestScore = sc;
        bestDepth = depth;
      }
    }
    if (bestDepth > 0 || stockCount === 0)
      return { event: "eat_discard", pickDepth: Math.max(1, bestDepth) };
    return { event: "draw_stock" };
  }
  if (eatenMustMeld && eatenCard && hand.includes(eatenCard)) {
    const scoopedSet = new Set(eatenScooped);
    const pool = eatenFromDig
      ? hand.filter((/** @type {string} */ c) => c === eatenCard || !scoopedSet.has(c))
      : hand;
    const seri = findMeldsContaining(pool, eatenCard, {
      aceHighOnly: rules.aceHighOnly,
      noCrossBand: rules.noCrossBand,
      seriesOnly: true,
      noMiddlePick: isNoMid,
    });
    if (seri.length > 0) return { event: "meld", cards: seri[0].cards };
    if (!needSeries) {
      const any = findMeldsContaining(pool, eatenCard, {
        aceHighOnly: rules.aceHighOnly,
        noCrossBand: rules.noCrossBand,
        seriesOnly: false,
        noMiddlePick: isNoMid,
      });
      if (any.length > 0) return { event: "meld", cards: any[0].cards };
      if (!eatenFromDig) {
        for (const tm of tableMelds) {
          if (canLayoffCard(eatenCard, tm, rules.aceHighOnly, rules.noCrossBand).ok)
            return { event: "layoff", cards: [eatenCard], targetMeldId: tm.id };
        }
      }
    }
  }
  const melds = findAllMeldsInHand(hand, {
    aceHighOnly: rules.aceHighOnly,
    noCrossBand: rules.noCrossBand,
    seriesOnly: needSeries,
  });
  if (melds.length > 0) {
    melds.sort((a, b) =>
      needSeries && a.isSeries !== b.isSeries
        ? a.isSeries
          ? -1
          : 1
        : sumCardPoints(b.cards, rules.scoringMode) - sumCardPoints(a.cards, rules.scoringMode),
    );
    return { event: "meld", cards: melds[0].cards };
  }
  if (!needSeries) {
    for (const c of hand) {
      for (const tm of tableMelds) {
        if (canLayoffCard(c, tm, rules.aceHighOnly, rules.noCrossBand).ok)
          return { event: "layoff", cards: [c], targetMeldId: tm.id };
      }
    }
  }
  const pool = hand.filter(
    (/** @type {string} */ c) =>
      !(rules.noRediscard && hand.length > 1 && c === rediscardBlockedCard) &&
      !(needSeries && c[0] === "A"),
  );
  const usePool = pool.length > 0 ? pool : hand;
  const best = [...usePool].sort(
    (a, b) =>
      cardKeepValue(a, hand, rules.scoringMode, rules.aceHighOnly, rules.noCrossBand) -
      cardKeepValue(b, hand, rules.scoringMode, rules.aceHighOnly, rules.noCrossBand),
  )[0];
  return { event: "discard", cards: [best] };
}

/** @param {any} snap */
/** @param {any} snap */
export function computePlayerHint(snap) {
  if (
    !snap ||
    snap.loadError ||
    snap.activeIsAi ||
    snap.state === "ready" ||
    snap.state === "settled"
  )
    return null;
  const hand = snap.humanHand ?? [];
  const discard = snap.discardPile ?? [];
  const tableMelds = snap.tableMelds ?? [];
  const stockCount = Number(snap.stockCount ?? 0);
  const mv = pickScopedAiMove({
    state: snap.state,
    hand,
    tableMelds,
    discard,
    stockCount,
    hasPureSeri: Boolean(snap.humanHasPureSeri),
    eatenCard: snap.eatenCard ?? null,
    eatenMustMeld: Boolean(snap.eatenMustMeld),
    eatenFromDig: Boolean(snap.eatenFromDig),
    eatenScooped: snap.eatenScooped ?? [],
    rediscardBlockedCard: snap.rediscardBlockedCard ?? null,
    rules: snap.rules,
    aiStyle: "basic",
  });
  if (mv.event === "draw_stock") {
    return {
      event: "draw_stock",
      label: "DRAW STOCK",
      reason: "No legal edge meld from Discard.",
      cards: /** @type {string[]} */ ([]),
      pickDepth: 1,
      targetMeldId: "",
    };
  }
  if (mv.event === "eat_discard") {
    const pickDepth = mv.pickDepth ?? 1;
    const info = analyzeDiscardPick({
      hand,
      discard,
      pickDepth,
      tableMelds,
      aceHighOnly: Boolean(snap.rules?.aceHighOnly),
      noCrossBand: Boolean(snap.rules?.noCrossBand),
      dasarSeri: Boolean(snap.rules?.dasarSeri),
      seatHasPureSeri: Boolean(snap.humanHasPureSeri),
    });
    const needSeri = Boolean(snap.rules?.dasarSeri) && !snap.humanHasPureSeri;
    const isNoMid = Boolean(snap.rules?.noMiddlePick);
    const mustSeri = needSeri && (pickDepth > 1 || Boolean(snap.rules?.wajibTurun) || isNoMid);
    const handMeldOk = isNoMid
      ? mustSeri
        ? info.canMeldHandEdgeSeri
        : info.canMeldHandEdge
      : mustSeri
        ? info.canMeldHandSeri
        : info.canMeldHandOnly;
    const layoffOk = pickDepth === 1 && !mustSeri && info.canLayoffTop;
    if (!handMeldOk && !layoffOk) {
      if (stockCount > 0)
        return {
          event: "draw_stock",
          label: "DRAW STOCK",
          reason: "No legal edge meld from Discard.",
          cards: /** @type {string[]} */ ([]),
          pickDepth: 1,
          targetMeldId: "",
        };
      return null;
    }
    const t = discard[discard.length - pickDepth] ?? "";
    return {
      event: "eat_discard",
      label: pickDepth > 1 ? `DIG ${pickDepth} (${t})` : `EAT ${t}`,
      reason: handMeldOk
        ? "Forms a legal edge meld with >= 2 cards in hand."
        : "Extends an open table meld via lay-off.",
      cards: /** @type {string[]} */ ([]),
      pickDepth,
      targetMeldId: "",
    };
  }
  const cards = mv.cards ?? [];
  if (mv.event === "meld") {
    return {
      event: "meld",
      label: `MELD ${cards.join(" ")}`,
      reason: "Bank meld points.",
      cards,
      pickDepth: 1,
      targetMeldId: "",
    };
  }
  if (mv.event === "layoff") {
    return {
      event: "layoff",
      label: `LAY OFF ${cards[0] ?? ""}`,
      reason: "Extend open meld.",
      cards,
      pickDepth: 1,
      targetMeldId: mv.targetMeldId ?? "",
    };
  }
  return {
    event: "discard",
    label: `THROW ${cards[0] ?? ""}`,
    reason: "Lowest synergy deadwood.",
    cards,
    pickDepth: 1,
    targetMeldId: "",
  };
}

/** @param {any} client @param {Map<string, string>} ruleFiles @param {any} [initOpts] */
export function createRummyTable(client, ruleFiles, initOpts = {}) {
  const initialSeatCount =
    initOpts.seatCount === 2 || initOpts.seatCount === 3 ? initOpts.seatCount : 4;
  let secretSeed = "";
  /** @type {string[]} */
  let secretDeck = [];
  /** @type {string[]} */
  let stock = [];
  let cardsDealt = 0;
  /** @type {Set<string>} */
  const publicAiCards = new Set();

  const s = {
    state: "ready",
    seatCount: initialSeatCount,
    seats: /** @type {any[]} */ (buildSeats(initialSeatCount, initOpts.savedScores)),
    dealerIdx: 0,
    activeSeatIdx: 0,
    roundCounter: Math.max(0, Number(initOpts.roundCounter ?? 0)),
    activeOverlays: [...(initOpts.activeOverlays ?? REMI_INDONESIA_OVERLAYS)],
    baselineSha: "",
    fingerprint: "",
    rawCanon: "",
    /** @type {any[]} */
    canonLines: [],
    /** @type {any[]} */
    recordEntries: [],
    /** @type {any[]} */
    canonEdges: [],
    /** @type {any} */
    loadError: null,
    commitSha256: "",
    /** @type {string[]} */
    discard: [],
    /** @type {any[]} */
    tableMelds: [],
    meldSeq: 0,
    eatenCard: /** @type {string | null} */ (null),
    eatenMustMeld: false,
    eatenFromDig: false,
    /** @type {string[]} */
    eatenScooped: [],
    rediscardBlockedCard: /** @type {string | null} */ (null),
    turnEnded: false,
    closingCard: /** @type {string | null} */ (null),
    winnerSeatId: /** @type {string | null} */ (null),
    matchWinnerId: /** @type {string | null} */ (null),
    settledReason: "",
    /** @type {string[]} */
    selectedCards: [],
    selectedMeldId: "",
    selectedPickDepth: 1,
    /** @type {any[]} */
    probeEdges: [],
    /** @type {any} */
    lastCheck: null,
    /** @type {any} */
    proof: null,
    banner: "Press Deal Round to commit SHA-256 deck and begin.",
    /** @type {any[]} */
    history: [],
    lastAnim: { seq: 0, kind: "", seatId: "", card: "", count: 0 },
  };

  function getActiveRules() {
    const set = new Set(s.activeOverlays);
    return {
      scoringMode: /** @type {"classic" | "indo"} */ (set.has("indo-scoring") ? "indo" : "classic"),
      aceHighOnly: set.has("ace-high-only"),
      noCrossBand: set.has("no-cross-band"),
      wajibTurun: set.has("wajib-turun"),
      dasarSeri: set.has("dasar-seri"),
      noMiddlePick: set.has("no-middle-pick"),
      noRediscard: set.has("no-rediscard"),
      digMode: /** @type {"off" | "strict"} */ (set.has("stack-dig") ? "strict" : "off"),
    };
  }

  function activeSeat() {
    return s.seats[s.activeSeatIdx] ?? s.seats[0];
  }

  function resolveLayoffTarget(
    /** @type {string[]} */ selected,
    /** @type {string} */ explicitId,
    /** @type {boolean} */ aceHighOnly,
    /** @type {boolean} */ noCrossBand,
  ) {
    if (selected.length !== 1) return { meld: null, crossBandBlocked: false };
    const card = selected[0];
    if (explicitId) {
      const m = s.tableMelds.find((/** @type {any} */ x) => x.id === explicitId);
      if (!m) return { meld: null, crossBandBlocked: false };
      const chk = canLayoffCard(card, m, aceHighOnly, noCrossBand);
      return { meld: chk.ok ? m : null, crossBandBlocked: chk.crossBandBlocked };
    }
    let sawCross = false;
    for (const m of s.tableMelds) {
      const chk = canLayoffCard(card, m, aceHighOnly, noCrossBand);
      if (chk.ok) return { meld: m, crossBandBlocked: false };
      if (chk.crossBandBlocked) sawCross = true;
    }
    return { meld: null, crossBandBlocked: sawCross };
  }

  function buildFacts() {
    const seat = /** @type {any} */ (activeSeat());
    const rules = getActiveRules();
    const hand = /** @type {string[]} */ (seat ? seat.cards : []);
    const selected = s.selectedCards.filter((c) => hand.includes(c));
    const meldInfo = classifyMeld(selected);
    const layoffRes = resolveLayoffTarget(
      selected,
      s.selectedMeldId,
      rules.aceHighOnly,
      rules.noCrossBand,
    );
    const pickInfo = analyzeDiscardPick({
      hand,
      discard: s.discard,
      pickDepth: s.selectedPickDepth,
      tableMelds: s.tableMelds,
      aceHighOnly: rules.aceHighOnly,
      noCrossBand: rules.noCrossBand,
      dasarSeri: rules.dasarSeri,
      seatHasPureSeri: Boolean(seat?.hasPureSeri),
    });
    const scoopedSet = new Set(s.eatenScooped);
    const eatenInMeld = Boolean(
      s.eatenCard &&
        meldInfo.valid &&
        meldInfo.kind === "run" &&
        meldInfo.sorted.includes(s.eatenCard),
    );
    const eatenPos = eatenInMeld && s.eatenCard ? meldInfo.sorted.indexOf(s.eatenCard) : -1;
    return {
      scoring_mode: rules.scoringMode,
      dasar_seri_active: rules.dasarSeri,
      wajib_turun_active: rules.wajibTurun || rules.noMiddlePick,
      commit_sha256: s.commitSha256,
      stock_len: stock.length,
      discard_len: s.discard.length,
      pick_depth: s.selectedPickDepth,
      can_meld_hand_only: pickInfo.canMeldHandOnly,
      can_meld_hand_seri: pickInfo.canMeldHandSeri,
      can_meld_hand_edge: pickInfo.canMeldHandEdge,
      can_meld_hand_edge_seri: pickInfo.canMeldHandEdgeSeri,
      can_layoff_top: pickInfo.canLayoffTop,
      seat_has_pure_seri: Boolean(seat?.hasPureSeri),
      eaten_must_meld: s.eatenMustMeld,
      eaten_from_dig: s.eatenFromDig,
      selected_valid_meld: meldInfo.valid,
      selected_is_series: meldInfo.valid && meldInfo.isSeries,
      selected_has_ace_low: meldInfo.valid && meldInfo.kind === "run" && meldInfo.aceLow,
      selected_cross_band: meldInfo.valid && meldInfo.kind === "run" && meldInfo.crossBand,
      selected_includes_eaten: Boolean(s.eatenCard && selected.includes(s.eatenCard)),
      selected_eaten_is_middle:
        eatenInMeld && eatenPos > 0 && eatenPos < meldInfo.sorted.length - 1,
      selected_dig_hand_cards: selected.filter((c) => c !== s.eatenCard && !scoopedSet.has(c))
        .length,
      selected_valid_layoff: Boolean(layoffRes.meld) || layoffRes.crossBandBlocked,
      selected_layoff_cross_band: layoffRes.crossBandBlocked,
      selected_count: selected.length,
      selected_is_ace: selected.length === 1 && selected[0][0] === "A",
      selected_is_rediscard: Boolean(
        selected.length === 1 && s.rediscardBlockedCard && selected[0] === s.rediscardBlockedCard,
      ),
      hand_len: hand.length,
      turn_ended: s.turnEnded,
    };
  }

  function settleCurrentRound() {
    const rules = getActiveRules();
    const closer = s.seats.find((/** @type {any} */ x) => x.cards.length === 0) ?? null;
    if (rules.scoringMode === "indo") {
      for (const seat of s.seats) {
        const dw = sumCardPoints(seat.cards, "indo");
        const bonus =
          closer && closer.id === seat.id ? closingBonusPoints(s.closingCard, "indo") : 0;
        seat.roundDelta = seat.roundMeldPts - dw + bonus;
        seat.totalScore += seat.roundDelta;
      }
      if (closer) {
        const bonus = closingBonusPoints(s.closingCard, "indo");
        s.winnerSeatId = closer.id;
        s.settledReason = `${closer.name} closed (+${bonus} bonus)`;
      } else {
        const best = [...s.seats].sort((a, b) => b.roundDelta - a.roundDelta)[0];
        s.winnerSeatId = best?.id ?? null;
        s.settledReason = "Stock exhausted";
      }
    } else {
      const dws = new Map(
        s.seats.map((/** @type {any} */ x) => [x.id, sumCardPoints(x.cards, "classic")]),
      );
      const winner =
        closer ?? [...s.seats].sort((a, b) => (dws.get(a.id) ?? 0) - (dws.get(b.id) ?? 0))[0];
      const winDw = dws.get(winner.id) ?? 0;
      let earned = 0;
      for (const seat of s.seats) {
        if (seat.id === winner.id) continue;
        earned += Math.max(0, (dws.get(seat.id) ?? 0) - winDw);
        seat.roundDelta = 0;
      }
      winner.roundDelta = earned;
      winner.totalScore += earned;
      s.winnerSeatId = winner.id;
      s.settledReason = closer ? `${winner.name} went out (+${earned} pts)` : "Stock exhausted";
    }
    const leaders = [...s.seats].sort((a, b) => b.totalScore - a.totalScore);
    if (leaders[0] && leaders[0].totalScore >= TARGET_MATCH_SCORE) s.matchWinnerId = leaders[0].id;
    s.proof = { commitSha256: s.commitSha256, seed: secretSeed, deck: [...secretDeck], cardsDealt };
    const you = s.seats.find((/** @type {any} */ x) => x.owner === "human");
    s.banner =
      "Round #" +
      s.roundCounter +
      " settled · " +
      s.settledReason +
      " · You " +
      ((you?.roundDelta ?? 0) >= 0 ? "+" : "") +
      (you?.roundDelta ?? 0);
    s.history = [
      {
        round: s.roundCounter,
        summary: s.settledReason,
        youDelta: you?.roundDelta ?? 0,
        sha: s.fingerprint.slice(0, 8),
        commit: s.commitSha256.slice(0, 8),
      },
      ...s.history.slice(0, 29),
    ];
  }

  /** @param {any} callReq */
  function handleOp(callReq) {
    const h = callReq.handler ?? {};
    const opName = String(h.op ?? h.Op?.op ?? "");
    const args = Array.isArray(h.args) ? h.args : Array.isArray(h.Op?.args) ? h.Op.args : [];
    const ok = () => ({ data: { ok: true } });
    const fail = (/** @type {string} */ code, /** @type {string} */ msg) => ({
      errors: [{ code, msg: [msg] }],
    });
    const seat = activeSeat();
    const rules = getActiveRules();

    switch (opName) {
      case "check_gt_zero":
        return Number(args[0]) > 0
          ? ok()
          : fail(String(args[1] ?? "E_EMPTY"), String(args[2] ?? "Empty"));
      case "check_eq_zero":
        return Number(args[0]) === 0
          ? ok()
          : fail(String(args[1] ?? "E_NONZERO"), String(args[2] ?? "Non-zero"));
      case "check_eq_one":
        return Number(args[0]) === 1
          ? ok()
          : fail(String(args[1] ?? "E_COUNT"), String(args[2] ?? "Need 1"));
      case "check_flag":
        return args[0] === true || args[0] === "true"
          ? ok()
          : fail(String(args[1] ?? "E_FLAG"), String(args[2] ?? "Condition not met"));
      case "check_pick_depth": {
        const depth = Number(args[0]);
        const dLen = Number(args[1]);
        if (depth < 1 || depth > dLen) return fail("E_PICK_RANGE", "Out of range");
        if (String(args[2] ?? "top_only") === "top_only" && depth > 1)
          return fail("E_STACK_DIG_DISABLED", "Enable Stack Dig (Strict)");
        return ok();
      }
      case "check_dig_meldable":
        return Number(args[0]) <= 1 || args[1] === true || args[1] === "true"
          ? ok()
          : fail("E_TARGET_UNMELDABLE", "Strict Dig requires >= 2 hand cards");
      case "check_wajib_eat": {
        if (String(args[3] ?? "off") !== "on") return ok();
        const okEat =
          Number(args[0]) > 1
            ? args[1] === true || args[1] === "true"
            : args[1] === true || args[1] === "true" || args[2] === true || args[2] === "true";
        return okEat ? ok() : fail("E_TARGET_UNMELDABLE", "Wajib Turun requires meld or lay-off");
      }
      case "check_eat_seri": {
        if (String(args[4] ?? "off") !== "on" || args[1] === true || args[1] === "true")
          return ok();
        if (Number(args[0]) <= 1 && !(args[3] === true || args[3] === "true")) return ok();
        return args[2] === true || args[2] === "true"
          ? ok()
          : fail("E_NEED_PURE_SERI", "Dasar Seri: opening meld must be a Series");
      }
      case "check_ace_run":
        return String(args[1] ?? "ace_low_ok") === "ace_high_only" &&
          (args[0] === true || args[0] === "true")
          ? fail("E_ACE_LOW_FORBIDDEN", "A-2-3 forbidden")
          : ok();
      case "check_run_band":
        return String(args[1] ?? "cross_ok") === "no_cross" &&
          (args[0] === true || args[0] === "true")
          ? fail("E_RUN_CROSS_BAND", "9-10-J cross-band forbidden")
          : ok();
      case "check_dasar_seri_meld":
        return String(args[2] ?? "off") === "on" &&
          !(args[0] === true || args[0] === "true") &&
          !(args[1] === true || args[1] === "true")
          ? fail("E_NEED_PURE_SERI", "Dasar Seri: meld Series before Set")
          : ok();
      case "check_eaten_first":
        return (args[0] === true || args[0] === "true") && !(args[1] === true || args[1] === "true")
          ? fail("E_MELD_EATEN_FIRST", "Must meld eaten card first")
          : ok();
      case "check_dig_two_in_hand":
        return (args[0] === true || args[0] === "true") &&
          (args[1] === true || args[1] === "true") &&
          Number(args[2] ?? 0) < 2
          ? fail("E_NEED_TWO_IN_HAND", "Need >= 2 cards in hand")
          : ok();
      case "check_dig_no_layoff":
        return (args[0] === true || args[0] === "true") && (args[1] === true || args[1] === "true")
          ? fail("E_DIG_MUST_MELD_HAND", "Dig must meld with >= 2 hand cards")
          : ok();
      case "check_dasar_seri":
        return String(args[1] ?? "off") === "on" && !(args[0] === true || args[0] === "true")
          ? fail("E_NEED_PURE_SERI", "Dasar Seri: lay off after Series")
          : ok();
      case "check_no_rediscard":
        return String(args[2] ?? "off") === "on" &&
          (args[0] === true || args[0] === "true") &&
          Number(args[1]) > 1
          ? fail("E_NO_REDISCARD", "No Rediscard")
          : ok();
      case "check_wajib_turun":
        return args[0] === true || args[0] === "true"
          ? fail("E_MUST_MELD_EATEN", "Meld eaten card before discard")
          : ok();
      case "check_no_ace_discard":
        return String(args[2] ?? "off") === "on" &&
          !(args[0] === true || args[0] === "true") &&
          (args[1] === true || args[1] === "true")
          ? fail(
              "E_NO_ACE_DISCARD_BEFORE_SERI",
              "Dasar Seri: cannot discard Aces before laying down an opening Series",
            )
          : ok();
      case "check_no_middle_pick_meld":
        return String(args[2] ?? "off") === "on" &&
          (args[0] === true || args[0] === "true") &&
          (args[1] === true || args[1] === "true")
          ? fail(
              "E_NO_MIDDLE_PICK",
              "No Middle Pick: eaten card must be at the run edge (or in a Set), not the middle",
            )
          : ok();
      case "check_no_middle_pick_eat": {
        if (String(args[9] ?? "off") !== "on") return ok();
        const depth = Number(args[0]);
        const dasarActive = args[1] === true || args[1] === "true";
        const hasSeri = args[2] === true || args[2] === "true";
        const anyMeld = args[3] === true || args[3] === "true";
        const anySeri = args[4] === true || args[4] === "true";
        const edgeMeld = args[5] === true || args[5] === "true";
        const edgeSeri = args[6] === true || args[6] === "true";
        const layoffTop = args[7] === true || args[7] === "true";
        const wajib = args[8] === true || args[8] === "true";
        if (depth <= 1 && (layoffTop || !wajib)) return ok();
        const needSeri = dasarActive && !hasSeri;
        if (needSeri) {
          if (edgeSeri) return ok();
          if (anySeri)
            return fail(
              "E_NO_MIDDLE_PICK",
              "No Middle Pick: eaten card must sit at the run edge (or 4 Aces), not the middle",
            );
          return ok();
        }
        if (edgeMeld) return ok();
        if (anyMeld)
          return fail(
            "E_NO_MIDDLE_PICK",
            "No Middle Pick: eaten card must sit at the run edge (or in a Set), not the middle",
          );
        return ok();
      }
      case "commit_and_deal": {
        const handSize = s.seatCount === 2 ? 10 : 7;
        s.roundCounter += 1;
        s.tableMelds = [];
        s.meldSeq = 0;
        s.discard = [];
        s.eatenCard = null;
        s.eatenMustMeld = false;
        s.eatenFromDig = false;
        s.eatenScooped = [];
        s.rediscardBlockedCard = null;
        s.turnEnded = false;
        s.closingCard = null;
        s.winnerSeatId = null;
        s.settledReason = "";
        s.selectedCards = [];
        s.selectedMeldId = "";
        s.selectedPickDepth = 1;
        s.proof = null;
        publicAiCards.clear();
        for (const x of s.seats) {
          x.cards = [];
          x.roundMeldPts = 0;
          x.roundDelta = 0;
          x.hasPureSeri = false;
          x.lastAction = "Dealt";
        }
        let cur = 0;
        for (let r = 0; r < handSize; r += 1) {
          for (let i = 0; i < s.seats.length; i += 1) {
            s.seats[(s.dealerIdx + i) % s.seats.length].cards.push(secretDeck[cur]);
            cur += 1;
          }
        }
        const up = secretDeck[cur];
        cur += 1;
        s.discard.push(up);
        cardsDealt = cur;
        stock = secretDeck.slice(cur);
        s.activeSeatIdx = s.dealerIdx;
        const opener = activeSeat();
        s.banner = `Round #${s.roundCounter} · ${opener.owner === "human" ? "Your turn — Draw from Stock or Eat Discard" : `${opener.name} to draw`}`;
        s.lastAnim = {
          seq: s.lastAnim.seq + 1,
          kind: "deal",
          seatId: activeSeat().id,
          card: up,
          count: handSize,
        };
        return ok();
      }
      case "draw_stock": {
        const c = stock.shift();
        if (!c) return fail("E_STOCK_EMPTY", "Stock empty");
        cardsDealt += 1;
        seat.cards.push(c);
        s.eatenCard = null;
        s.eatenMustMeld = false;
        s.eatenFromDig = false;
        s.eatenScooped = [];
        s.rediscardBlockedCard = null;
        s.turnEnded = false;
        s.selectedCards = [];
        s.selectedMeldId = "";
        seat.lastAction = "Drew stock";
        s.banner =
          seat.owner === "human"
            ? "Drew from Stock — meld, lay off, or Throw 1 card."
            : `${seat.name} drew from Stock`;
        s.lastAnim = {
          seq: s.lastAnim.seq + 1,
          kind: "draw_stock",
          seatId: seat.id,
          card: seat.owner === "human" ? c : "??",
          count: 1,
        };
        return ok();
      }
      case "eat_discard": {
        const depth = Math.max(1, Math.min(s.discard.length, Number(args[0] ?? 1)));
        const pulled = s.discard.splice(s.discard.length - depth, depth);
        const target = pulled[0];
        seat.cards.push(...pulled);
        if (seat.owner === "ai") for (const c of pulled) publicAiCards.add(c);
        s.eatenCard = target;
        s.eatenMustMeld = depth > 1 || rules.wajibTurun || rules.noMiddlePick;
        s.eatenFromDig = depth > 1;
        s.eatenScooped = pulled.slice(1);
        s.rediscardBlockedCard = depth === 1 ? target : null;
        s.turnEnded = false;
        s.selectedCards = [];
        s.selectedMeldId = "";
        s.selectedPickDepth = 1;
        seat.lastAction = depth > 1 ? `Dug ${depth} (${target})` : `Ate ${target}`;
        s.banner =
          seat.owner === "human"
            ? s.eatenMustMeld
              ? `Ate ${target} — meld it first${depth > 1 ? " with >= 2 hand cards." : "."}`
              : `Ate ${target} — meld, lay off, or Throw 1 card.`
            : `${seat.name} ${depth > 1 ? `dug ${depth} for ${target}` : `ate ${target}`}`;
        s.lastAnim = {
          seq: s.lastAnim.seq + 1,
          kind: "eat_discard",
          seatId: seat.id,
          card: target,
          count: depth,
        };
        return ok();
      }
      case "apply_meld": {
        const sel = s.selectedCards.filter((c) => seat.cards.includes(c));
        const cls = classifyMeld(sel);
        if (!cls.valid || !cls.kind) return fail("E_INVALID_MELD", "Invalid meld");
        const rem = new Set(cls.sorted);
        seat.cards = seat.cards.filter((/** @type {string} */ c) => !rem.has(c));
        for (const c of cls.sorted) publicAiCards.delete(c);
        s.meldSeq += 1;
        s.tableMelds.push({
          id: `m${s.meldSeq}`,
          kind: cls.kind,
          isSeries: cls.isSeries,
          ownerSeatId: seat.id,
          ownerName: seat.name,
          cards: cls.sorted,
          aceLow: cls.aceLow,
        });
        const pts = sumCardPoints(cls.sorted, rules.scoringMode);
        seat.roundMeldPts += pts;
        if (cls.isSeries) seat.hasPureSeri = true;
        if (s.eatenCard && rem.has(s.eatenCard)) {
          s.eatenMustMeld = false;
          s.eatenFromDig = false;
          s.eatenScooped = [];
        }
        s.selectedCards = [];
        s.selectedMeldId = "";
        seat.lastAction =
          (cls.kind === "run" ? "Seri " : cls.isSeries ? "4A Seri " : "Set ") +
          cls.sorted.join(" ");
        s.banner = `${seat.name} melded ${seat.lastAction} (+${pts})`;
        s.lastAnim = {
          seq: s.lastAnim.seq + 1,
          kind: "meld",
          seatId: seat.id,
          card: cls.sorted[0],
          count: cls.sorted.length,
        };
        return ok();
      }
      case "apply_layoff": {
        const sel = s.selectedCards.filter((c) => seat.cards.includes(c));
        const res = resolveLayoffTarget(
          sel,
          s.selectedMeldId,
          rules.aceHighOnly,
          rules.noCrossBand,
        );
        if (!res.meld || sel.length !== 1) return fail("E_INVALID_LAYOFF", "Invalid lay-off");
        const c = sel[0];
        const next = canLayoffCard(c, res.meld, rules.aceHighOnly, rules.noCrossBand);
        if (!next.ok) return fail("E_INVALID_LAYOFF", "Invalid lay-off");
        seat.cards = seat.cards.filter((/** @type {string} */ x) => x !== c);
        publicAiCards.delete(c);
        res.meld.cards = next.sorted;
        res.meld.aceLow = next.aceLow;
        seat.roundMeldPts += cardPoints(c, rules.scoringMode);
        if (s.eatenCard === c) {
          s.eatenMustMeld = false;
          s.eatenFromDig = false;
          s.eatenScooped = [];
        }
        s.selectedCards = [];
        s.selectedMeldId = "";
        seat.lastAction = `Laid off ${c}`;
        s.banner = `${seat.name} laid off ${c} onto ${res.meld.ownerName}`;
        s.lastAnim = {
          seq: s.lastAnim.seq + 1,
          kind: "layoff",
          seatId: seat.id,
          card: c,
          count: 1,
        };
        return ok();
      }
      case "apply_discard": {
        const sel = s.selectedCards.filter((c) => seat.cards.includes(c));
        if (sel.length !== 1) return fail("E_SELECT_ONE_CARD", "Select 1 card");
        const c = sel[0];
        seat.cards = seat.cards.filter((/** @type {string} */ x) => x !== c);
        publicAiCards.delete(c);
        s.discard.push(c);
        s.turnEnded = true;
        if (seat.cards.length === 0) s.closingCard = c;
        s.eatenCard = null;
        s.eatenMustMeld = false;
        s.eatenFromDig = false;
        s.eatenScooped = [];
        s.rediscardBlockedCard = null;
        s.selectedCards = [];
        s.selectedMeldId = "";
        seat.lastAction = `Threw ${c}`;
        s.banner = `${seat.name} discarded ${c}`;
        s.lastAnim = {
          seq: s.lastAnim.seq + 1,
          kind: "discard",
          seatId: seat.id,
          card: c,
          count: 1,
        };
        return ok();
      }
      case "advance_seat": {
        s.activeSeatIdx = (s.activeSeatIdx + 1) % s.seats.length;
        s.turnEnded = false;
        s.eatenCard = null;
        s.eatenMustMeld = false;
        s.eatenFromDig = false;
        s.eatenScooped = [];
        s.rediscardBlockedCard = null;
        s.selectedCards = [];
        s.selectedMeldId = "";
        s.selectedPickDepth = 1;
        s.banner =
          activeSeat().owner === "human"
            ? "Your turn — Draw from Stock or Eat Discard."
            : `${activeSeat().name} to draw`;
        return ok();
      }
      case "settle_round":
        settleCurrentRound();
        return ok();
      case "reset_round": {
        s.discard = [];
        s.tableMelds = [];
        s.eatenCard = null;
        s.eatenMustMeld = false;
        s.eatenFromDig = false;
        s.eatenScooped = [];
        s.rediscardBlockedCard = null;
        s.turnEnded = false;
        s.closingCard = null;
        s.winnerSeatId = null;
        s.settledReason = "";
        s.selectedCards = [];
        s.selectedMeldId = "";
        s.selectedPickDepth = 1;
        s.proof = null;
        publicAiCards.clear();
        s.commitSha256 = "";
        secretSeed = "";
        secretDeck = [];
        stock = [];
        cardsDealt = 0;
        for (const x of s.seats) {
          x.cards = [];
          x.roundMeldPts = 0;
          x.roundDelta = 0;
          x.hasPureSeri = false;
          x.lastAction = "";
        }
        if (s.matchWinnerId) {
          s.matchWinnerId = null;
          s.roundCounter = 0;
          for (const x of s.seats) x.totalScore = 0;
        } else s.dealerIdx = (s.dealerIdx + 1) % s.seats.length;
        s.banner = "Ready for next round shuffle.";
        return ok();
      }
      default:
        return fail("E_UNKNOWN_OP", `Unknown op ${opName}`);
    }
  }

  function refreshProbe() {
    if (s.loadError) {
      s.probeEdges = [];
      return;
    }
    s.probeEdges = normalizeProbe(
      client.probe({ state: s.state, facts: buildFacts() }, handleOp),
      s.canonEdges,
      s.state,
    );
  }

  function stepEvent(/** @type {string} */ event) {
    if (s.loadError) return { ok: false, error: s.loadError };
    const stepRes = client.step(
      { state: s.state, event, facts: buildFacts(), dry_run: false },
      handleOp,
    );
    if (Array.isArray(stepRes?.errors) && stepRes.errors.length > 0) {
      refreshProbe();
      return { ok: false, error: stepRes.errors[0] };
    }
    if (typeof stepRes?.data?.to === "string") s.state = stepRes.data.to;
    let g = 0;
    while (s.state === "turn_check" && g < 6) {
      g += 1;
      const rt = client.step(
        { state: s.state, event: "resolve_turn", facts: buildFacts(), dry_run: false },
        handleOp,
      );
      if (typeof rt?.data?.to === "string") s.state = rt.data.to;
      else break;
    }
    refreshProbe();
    return { ok: true, error: null };
  }

  function initBaseline() {
    s.baselineSha = String(client.load(ruleFiles.get("base.jsonl") ?? "")?.data?.fingerprint ?? "");
  }
  function reloadCanon() {
    const allowed = new Set(OVERLAY_CATALOG.map((o) => o.id));
    s.activeOverlays = OVERLAY_CATALOG.map((o) => o.id).filter(
      (id) => allowed.has(id) && s.activeOverlays.includes(id),
    );
    const sources = [{ file: "base.jsonl", content: ruleFiles.get("base.jsonl") ?? "" }];
    for (const id of s.activeOverlays) {
      const ov = OVERLAY_CATALOG.find((o) => o.id === id);
      if (ov && ruleFiles.has(ov.file))
        sources.push({ file: ov.file, content: ruleFiles.get(ov.file) ?? "" });
    }
    const composed = composeCanonWithMap(sources);
    s.rawCanon = composed.text;
    s.canonLines = composed.lines;
    s.recordEntries = [...composed.recordMap.entries()];
    const meta = parseCanonMeta(composed.text);
    s.canonEdges = meta.edges;
    const loadRes = client.load(composed.text);
    if (Array.isArray(loadRes?.errors) && loadRes.errors.length > 0) {
      s.loadError = loadRes.errors[0];
      s.fingerprint = "";
      s.probeEdges = [];
      return false;
    }
    s.loadError = null;
    s.fingerprint = String(loadRes?.data?.fingerprint ?? "");
    client.validate();
    refreshProbe();
    return true;
  }

  /** @param {any} [opts] */
  async function deal(opts = {}) {
    if (s.loadError) return { ok: false };
    if (s.state === "settled") stepEvent("new_round");
    if (s.state !== "ready") {
      const saved = s.dealerIdx;
      s.state = "ready";
      handleOp({ handler: { op: "reset_round", args: [] } });
      s.dealerIdx = saved;
    }
    if (Array.isArray(opts.fixedTop) && opts.fixedTop.length > 0) s.dealerIdx = 0;
    const built = buildShuffledDeck(opts.seed, opts.fixedTop ?? []);
    secretSeed = built.seed;
    secretDeck = built.deck;
    s.commitSha256 = await sha256Hex(`${secretSeed}:${secretDeck.join(",")}`);
    return stepEvent("deal");
  }

  function setSelection(/** @type {any} */ sel) {
    if (Array.isArray(sel.cards)) s.selectedCards = [...sel.cards];
    if (typeof sel.targetMeldId === "string") s.selectedMeldId = sel.targetMeldId;
    if (typeof sel.pickDepth === "number")
      s.selectedPickDepth = Math.max(
        1,
        Math.min(Math.max(1, s.discard.length), Math.trunc(sel.pickDepth)),
      );
    refreshProbe();
  }

  function act(/** @type {string} */ event, /** @type {any} */ sel = undefined) {
    if (sel) setSelection(sel);
    return stepEvent(event);
  }

  function stepAi() {
    if (s.loadError || (s.state !== "draw_phase" && s.state !== "meld_phase")) return { ok: false };
    const seat = activeSeat();
    if (seat?.owner !== "ai") return { ok: false };
    const rules = getActiveRules();
    const mv = pickScopedAiMove({
      state: s.state,
      hand: [...seat.cards],
      tableMelds: s.tableMelds.map((/** @type {any} */ m) => ({ ...m, cards: [...m.cards] })),
      discard:
        rules.digMode === "off"
          ? s.discard.length
            ? [s.discard[s.discard.length - 1]]
            : []
          : [...s.discard],
      stockCount: stock.length,
      hasPureSeri: seat.hasPureSeri,
      eatenCard: s.eatenCard,
      eatenMustMeld: s.eatenMustMeld,
      eatenFromDig: s.eatenFromDig,
      eatenScooped: [...s.eatenScooped],
      rediscardBlockedCard: s.rediscardBlockedCard,
      rules,
      aiStyle: seat.aiStyle ?? "basic",
    });
    return mv.event === "draw_stock"
      ? act("draw_stock")
      : mv.event === "eat_discard"
        ? act("eat_discard", { pickDepth: mv.pickDepth })
        : mv.event === "meld"
          ? act("meld", { cards: mv.cards })
          : mv.event === "layoff"
            ? act("layoff", { cards: mv.cards, targetMeldId: mv.targetMeldId })
            : act("discard", { cards: mv.cards });
  }

  function stepAnyBot() {
    if (activeSeat().owner === "ai") return stepAi();
    const seat = activeSeat();
    const rules = getActiveRules();
    const mv = pickScopedAiMove({
      state: s.state,
      hand: [...seat.cards],
      tableMelds: s.tableMelds.map((/** @type {any} */ m) => ({ ...m, cards: [...m.cards] })),
      discard:
        rules.digMode === "off"
          ? s.discard.length
            ? [s.discard[s.discard.length - 1]]
            : []
          : [...s.discard],
      stockCount: stock.length,
      hasPureSeri: seat.hasPureSeri,
      eatenCard: s.eatenCard,
      eatenMustMeld: s.eatenMustMeld,
      eatenFromDig: s.eatenFromDig,
      eatenScooped: [...s.eatenScooped],
      rediscardBlockedCard: s.rediscardBlockedCard,
      rules,
      aiStyle: "basic",
    });
    return mv.event === "draw_stock"
      ? act("draw_stock")
      : mv.event === "eat_discard"
        ? act("eat_discard", { pickDepth: mv.pickDepth })
        : mv.event === "meld"
          ? act("meld", { cards: mv.cards })
          : mv.event === "layoff"
            ? act("layoff", { cards: mv.cards, targetMeldId: mv.targetMeldId })
            : act("discard", { cards: mv.cards });
  }

  function toggleOverlay(/** @type {string} */ id) {
    s.activeOverlays = s.activeOverlays.includes(id)
      ? s.activeOverlays.filter((x) => x !== id)
      : [...s.activeOverlays, id];
    reloadCanon();
  }
  function setDigMode(/** @type {"off" | "strict"} */ mode) {
    s.activeOverlays = [
      ...s.activeOverlays.filter((x) => x !== "stack-dig"),
      ...(mode === "strict" ? ["stack-dig"] : []),
    ];
    s.selectedPickDepth = 1;
    reloadCanon();
  }
  function setOverlays(/** @type {string[]} */ ovs) {
    s.activeOverlays = [...ovs];
    s.selectedPickDepth = 1;
    reloadCanon();
  }
  function setSeatCount(/** @type {2 | 3 | 4} */ sc) {
    s.seatCount = sc;
    s.seats = buildSeats(sc);
    s.state = "ready";
    handleOp({ handler: { op: "reset_round", args: [] } });
    s.dealerIdx = 0;
    s.activeSeatIdx = 0;
    s.roundCounter = 0;
    s.matchWinnerId = null;
    refreshProbe();
  }
  function checkTags(/** @type {string[]} */ filters) {
    if (s.loadError) return null;
    const env = client.check({ filters, facts: buildFacts() }, handleOp);
    s.lastCheck = { filters, envelope: env };
    return env;
  }
  function resetAll() {
    s.activeOverlays = [...REMI_INDONESIA_OVERLAYS];
    s.seats = buildSeats(s.seatCount);
    s.roundCounter = 0;
    s.matchWinnerId = null;
    s.history = [];
    s.lastCheck = null;
    s.state = "ready";
    handleOp({ handler: { op: "reset_round", args: [] } });
    s.dealerIdx = 0;
    s.activeSeatIdx = 0;
    reloadCanon();
  }

  function getPublicSnapshot() {
    const rules = getActiveRules();
    const isSettled = s.state === "settled";
    const human = s.seats.find((/** @type {any} */ x) => x.owner === "human") ?? s.seats[0];
    const active = activeSeat();
    const sortedRanks = [...s.seats].sort((a, b) => b.totalScore - a.totalScore);
    const rankById = new Map(sortedRanks.map((/** @type {any} */ x, i) => [x.id, i + 1]));
    const legalLayoffMeldIds =
      s.state === "meld_phase" &&
      active.owner === "human" &&
      s.selectedCards.length === 1 &&
      !(rules.dasarSeri && !human.hasPureSeri) &&
      !(s.eatenMustMeld && s.eatenFromDig) &&
      (!s.eatenMustMeld || s.selectedCards[0] === s.eatenCard)
        ? s.tableMelds
            .filter(
              (/** @type {any} */ m) =>
                canLayoffCard(s.selectedCards[0], m, rules.aceHighOnly, rules.noCrossBand).ok,
            )
            .map((/** @type {any} */ m) => m.id)
        : [];
    const digPreview =
      s.state === "draw_phase" && active.owner === "human" && rules.digMode !== "off"
        ? s.discard.map((card, idx) => {
            const depth = s.discard.length - idx;
            const info = analyzeDiscardPick({
              hand: human.cards,
              discard: s.discard,
              pickDepth: depth,
              tableMelds: s.tableMelds,
              aceHighOnly: rules.aceHighOnly,
              noCrossBand: rules.noCrossBand,
              dasarSeri: rules.dasarSeri,
              seatHasPureSeri: human.hasPureSeri,
            });
            const needSeri = rules.dasarSeri && !human.hasPureSeri;
            const mustCheck = depth > 1 || rules.wajibTurun || rules.noMiddlePick;
            let passable = true;
            let reason =
              depth === 1 ? `Eat top ${card}` : `Dig ${depth} (meld ${card} w/ >=2 hand cards)`;
            if (mustCheck && !(depth === 1 && info.canLayoffTop)) {
              if (needSeri) {
                if (rules.noMiddlePick && !info.canMeldHandEdgeSeri && info.canMeldHandSeri) {
                  passable = false;
                  reason = "E_NO_MIDDLE_PICK";
                } else if (!info.canMeldHandSeri) {
                  passable = false;
                  reason = "E_NEED_PURE_SERI";
                }
              } else if (rules.noMiddlePick && !info.canMeldHandEdge && info.canMeldHandOnly) {
                passable = false;
                reason = "E_NO_MIDDLE_PICK";
              } else if (!info.canMeldHandOnly) {
                passable = false;
                reason = "E_TARGET_UNMELDABLE";
              }
            }
            return { depth, card, passable, reason };
          })
        : [];
    return {
      state: s.state,
      seatCount: s.seatCount,
      roundCounter: s.roundCounter,
      targetScore: TARGET_MATCH_SCORE,
      activeSeatId: active?.id ?? "you",
      activeIsAi: Boolean(
        active?.owner === "ai" && (s.state === "draw_phase" || s.state === "meld_phase"),
      ),
      rules,
      activeOverlays: [...s.activeOverlays],
      baselineSha: s.baselineSha,
      fingerprint: s.fingerprint,
      rawCanon: s.rawCanon,
      canonLines: s.canonLines,
      recordEntries: s.recordEntries,
      loadError: s.loadError,
      commitSha256: s.commitSha256,
      stockCount: stock.length,
      discardCount: s.discard.length,
      topDiscard: s.discard.length ? s.discard[s.discard.length - 1] : null,
      discardPile:
        isSettled || rules.digMode !== "off"
          ? [...s.discard]
          : s.discard.length
            ? [s.discard[s.discard.length - 1]]
            : [],
      tableMelds: s.tableMelds.map((/** @type {any} */ m) => ({ ...m, cards: [...m.cards] })),
      humanHand: [...human.cards],
      humanDeadwoodPts: sumCardPoints(human.cards, rules.scoringMode),
      humanHasPureSeri: human.hasPureSeri,
      selectedCards: active.owner === "human" ? [...s.selectedCards] : [],
      selectedMeldId: active.owner === "human" ? s.selectedMeldId : "",
      selectedPickDepth: s.selectedPickDepth,
      legalLayoffMeldIds,
      digPreview,
      eatenCard: active.owner === "human" ? s.eatenCard : null,
      eatenMustMeld: active.owner === "human" ? s.eatenMustMeld : false,
      eatenFromDig: active.owner === "human" ? s.eatenFromDig : false,
      eatenScooped: active.owner === "human" ? [...s.eatenScooped] : [],
      rediscardBlockedCard: active.owner === "human" ? s.rediscardBlockedCard : null,
      seats: s.seats.map((/** @type {any} */ x) => ({
        id: x.id,
        name: x.name,
        owner: x.owner,
        aiStyle: x.aiStyle,
        cardCount: x.cards.length,
        totalScore: x.totalScore,
        roundMeldPts: x.roundMeldPts,
        roundDelta: x.roundDelta,
        deadwoodPts:
          isSettled || x.owner === "human" ? sumCardPoints(x.cards, rules.scoringMode) : null,
        revealedCards: isSettled ? [...x.cards] : null,
        hasPureSeri: x.hasPureSeri,
        lastAction: x.lastAction,
        rank: rankById.get(x.id) ?? 1,
      })),
      winnerSeatId: s.winnerSeatId,
      matchWinnerId: s.matchWinnerId,
      settledReason: s.settledReason,
      probeEdges: s.probeEdges,
      lastCheck: s.lastCheck,
      proof: isSettled ? s.proof : null,
      banner: s.banner,
      history: s.history,
      lastAnim: s.lastAnim,
    };
  }

  function debugInspectSecrets() {
    return {
      seed: secretSeed,
      stock: [...stock],
      aiHands: s.seats
        .filter((/** @type {any} */ x) => x.owner === "ai")
        .flatMap((/** @type {any} */ x) => x.cards)
        .filter((/** @type {string} */ c) => !publicAiCards.has(c)),
      buriedDiscards: s.discard.slice(0, Math.max(0, s.discard.length - 1)),
      totalCardCount:
        stock.length +
        s.discard.length +
        s.tableMelds.reduce(
          (/** @type {number} */ a, /** @type {any} */ m) => a + m.cards.length,
          0,
        ) +
        s.seats.reduce((/** @type {number} */ a, /** @type {any} */ x) => a + x.cards.length, 0),
    };
  }

  return {
    initBaseline,
    reloadCanon,
    deal,
    setSelection,
    act,
    stepAi,
    stepAnyBot,
    toggleOverlay,
    setDigMode,
    setOverlays,
    setSeatCount,
    checkTags,
    resetAll,
    getPublicSnapshot,
    debugInspectSecrets,
  };
}
