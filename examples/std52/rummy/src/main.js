// @ts-check
import { topology } from "lmnop/davis/da/topology";
import { graph } from "lmnop/davis/vis/graph";
import { lmn } from "lmnop/lmn";
import { op } from "lmnop/op";
import {
  applyDeckAttrs,
  clearDeckPrefs,
  createCardEl,
  createVersoFace,
  loadDeckPrefs,
  renderDeckControls,
  saveDeckPrefs,
  THEME_MODES,
} from "../../kit/cards.js";
import {
  computePlayerHint,
  OVERLAY_CATALOG,
  parseCanonMeta,
  primaryEatError,
  REMI_INDONESIA_OVERLAYS,
  sortCards,
  TARGET_MATCH_SCORE,
  verifyRoundProof,
} from "./engine.js";
import {
  clearPersistedState,
  loadPersistedState,
  RUMMY_SCENARIOS,
  resolveTechSpec,
  savePersistedState,
} from "./guide.js";
import { highlightJson } from "./highlight.js";

function brandMark(size = 20) {
  return lmn(
    "svg",
    { viewBox: "0 0 64 64", width: size, height: size, fill: "none", "aria-hidden": "true" },
    [
      lmn("rect", {
        x: 7.8,
        y: 7.8,
        width: 48.4,
        height: 10.4,
        rx: 5.2,
        stroke: "#2274E0",
        "stroke-width": 3.6,
      }),
      lmn("circle", { cx: 13, cy: 13, r: 7, fill: "#2274E0" }),
      lmn("rect", {
        x: 7.8,
        y: 26.8,
        width: 34.4,
        height: 10.4,
        rx: 5.2,
        stroke: "#E86A17",
        "stroke-width": 3.6,
      }),
      lmn("circle", { cx: 13, cy: 32, r: 7, fill: "#E86A17" }),
      lmn("rect", {
        x: 7.8,
        y: 45.8,
        width: 48.4,
        height: 10.4,
        rx: 5.2,
        stroke: "#009E73",
        "stroke-width": 3.6,
      }),
      lmn("circle", { cx: 13, cy: 51, r: 7, fill: "#009E73" }),
    ],
  );
}

/**
 * @param {ReturnType<typeof parseCanonMeta>} meta
 * @param {string} currentState
 * @param {Array<{ id: string, on: string, passable: boolean, waived: string[] }>} probeEdges
 * @param {"fsa" | "all"} layerMode
 * @param {"TB" | "LR"} direction
 * @param {string | null} inspectedKey
 */
function buildRummyLayout(meta, currentState, probeEdges, layerMode, direction, inspectedKey) {
  /** @type {import("lmnop/davis/da/topology").TopologyNodeInput[]} */
  const nodes = [];
  /** @type {import("lmnop/davis/da/topology").TopologyEdgeInput[]} */
  const edges = [];
  /** @type {Set<string>} */
  const seenNodes = new Set();
  const probeById = new Map(probeEdges.map((p) => [p.id, p]));

  /** @param {string} id @param {string} kind @param {string} extraCls @param {string} [sub] */
  const addNode = (id, kind, extraCls, sub = "") => {
    const key = `${kind}:${id}`;
    if (seenNodes.has(key)) return key;
    seenNodes.add(key);
    const width = Math.min(220, Math.max(114, Math.round(id.length * 8 + 38)));
    nodes.push({
      id: key,
      label: id,
      width,
      height: 42,
      class: ["rm-gnode", `kind-${kind}`, extraCls, inspectedKey === key ? "is-inspected" : ""]
        .filter(Boolean)
        .join(" "),
      attrs: { "data-kind": kind, "data-sub": sub, "data-node-id": id },
    });
    return key;
  };

  for (const [id] of meta.states) {
    addNode(
      id,
      "state",
      id === currentState ? "is-current" : "",
      id === currentState ? "current" : "state",
    );
  }

  for (const rec of meta.edges) {
    const eid = String(rec.id);
    const fromKey = addNode(
      String(rec.from),
      "state",
      String(rec.from) === currentState ? "is-current" : "",
    );
    const toKey = addNode(
      String(rec.to),
      "state",
      String(rec.to) === currentState ? "is-current" : "",
    );
    const p = probeById.get(eid);
    const edgeStatus = p ? (p.passable ? "is-passable" : "is-blocked") : "";
    const prefix = edgeStatus === "is-blocked" ? "✕ " : edgeStatus === "is-passable" ? "✓ " : "";

    if (layerMode === "fsa") {
      edges.push({
        id: `${fromKey}|${eid}|${toKey}`,
        from: fromKey,
        to: toKey,
        label: `${prefix}${String(rec.on)}`,
        arrow: "forward",
        class: ["rm-gedge", edgeStatus].filter(Boolean).join(" "),
      });
      continue;
    }

    const eKey = addNode(eid, "edge", edgeStatus, String(rec.on));
    edges.push({
      id: `${fromKey}|from|${eKey}`,
      from: fromKey,
      to: eKey,
      label: `${prefix}${String(rec.on)}`,
      arrow: "forward",
      class: ["rm-gedge", edgeStatus].filter(Boolean).join(" "),
    });
    edges.push({
      id: `${eKey}|to|${toKey}`,
      from: eKey,
      to: toKey,
      label: "to",
      arrow: "forward",
      class: ["rm-gedge", edgeStatus].filter(Boolean).join(" "),
    });
    if (Array.isArray(rec.gates)) {
      for (const gId of rec.gates) {
        const gRec = meta.gates.get(String(gId));
        const gDisabled = gRec?.enabled === false;
        const gKey = addNode(
          String(gId),
          "gate",
          gDisabled ? "is-disabled" : "",
          gDisabled ? "disabled" : "gate",
        );
        edges.push({
          id: `${eKey}|gate|${gKey}`,
          from: eKey,
          to: gKey,
          arrow: "forward",
          class: "rm-gedge is-gate",
        });
      }
    }
  }

  return topology(
    { nodes, edges },
    direction === "TB"
      ? { direction: "TB", nodeWidth: 150, nodeHeight: 42, rankGap: 66, nodeGap: 22 }
      : { direction: "LR", nodeWidth: 158, nodeHeight: 42, rankGap: 98, nodeGap: 24 },
  );
}

/** @param {HTMLElement} el @param {import("lmnop/davis/da/topology").PositionedNode} node */
function patchGraphNode(el, node) {
  el.className = node.class ?? "rm-gnode";
  el.dataset.nodeId = String(node.attrs?.["data-node-id"] ?? "");
  el.dataset.kind = String(node.attrs?.["data-kind"] ?? "state");
  el.title = "Click to inspect rule wiring & JSONL line";
  const sub = String(node.attrs?.["data-sub"] ?? node.attrs?.["data-kind"] ?? "");
  el.replaceChildren(
    lmn("span", { class: "rm-gnode-label" }, node.label ?? node.id),
    sub ? lmn("span", { class: "rm-gnode-sub" }, sub) : "",
  );
}

/** @param {number} seatCount @param {number} idx */
const MINI_SUIT = /** @type {Record<string, string>} */ ({ S: "♠", H: "♥", C: "♣", D: "♦" });

/** Render a crisp colored playing-card mini badge (e.g. QH -> [Q♥], TS -> [10♠]).
 * @param {string} code
 */
function renderCardBadge(code) {
  const c = String(code ?? "").trim();
  if (c.length < 2) return lmn("span", { class: "card-mini is-blk" }, c);
  const r = c[0] === "T" ? "10" : c[0];
  const suit = c[1];
  const sym = MINI_SUIT[suit] ?? suit;
  const isRed = suit === "H" || suit === "D";
  return lmn("span", { class: `card-mini ${isRed ? "is-red" : "is-blk"}`, "data-card-badge": c }, [
    r,
    lmn("span", { class: "cm-suit" }, sym),
  ]);
}

/** Convert plain text containing std52 codes (e.g. 'Threw QH') into inline nodes with colored badges.
 * @param {string} text
 * @returns {Array<string | HTMLElement>}
 */
function renderCardText(text) {
  const raw = String(text ?? "");
  const parts = raw.split(/\b([A2-9TJQK][SHDC])\b/g);
  /** @type {Array<string | HTMLElement>} */
  const out = [];
  for (let i = 0; i < parts.length; i += 1) {
    const part = parts[i];
    if (!part) continue;
    if (i % 2 === 1) out.push(renderCardBadge(part));
    else out.push(part);
  }
  return out;
}

/** Map clockwise opponent seat index to edge-hugging compass class.
 * 2P: top center | 3P: top-left & top-right | 4P: west, north, east.
 * @param {number} seatCount
 * @param {number} idx
 */
function compassPosForOpponent(seatCount, idx) {
  if (seatCount === 2) return "pos-north";
  if (seatCount === 3) return idx === 1 ? "pos-tl" : "pos-tr";
  if (idx === 1) return "pos-west";
  if (idx === 2) return "pos-north";
  return "pos-east";
}

/** @param {string[]} active */
function isRemiPreset(active) {
  const set = new Set(active);
  return REMI_INDONESIA_OVERLAYS.every((id) => set.has(id)) && !set.has("bad-kind-override");
}

/** @param {string[]} active */
function isClassicPreset(active) {
  return active.length === 0;
}

/**
 * Translate raw engine gate codes (E_*) into concise Play-mode guidance.
 * Raw codes remain attached via data-err-code for Engine/CDP verification.
 * @param {string} code
 * @param {string[]} [msg]
 */
function humanizeGateError(code, msg = []) {
  switch (code) {
    case "E_TARGET_UNMELDABLE":
      return "Can't eat this card — need 2 matching cards in hand to meld.";
    case "E_NEED_TWO_IN_HAND":
      return "Dig blocked — need at least 2 matching cards already in hand.";
    case "E_DIG_MUST_MELD_HAND":
      return "Dug target must meld immediately with 2+ cards from hand.";
    case "E_NO_MIDDLE_PICK":
      return "Middle pick blocked — target must sit at a run edge or in a Set.";
    case "E_ACE_LOW_FORBIDDEN":
      return "Ace High Only — meld Q-K-A instead of A-2-3.";
    case "E_NEED_PURE_SERI":
      return "Open with a Pure Series (suited run or 4 Aces) first.";
    case "E_RUN_CROSS_BAND":
      return "No cross-band runs — keep 2–10 separate from J-Q-K-A.";
    case "E_NO_ACE_DISCARD_BEFORE_SERI":
      return "Can't discard an Ace before opening your first Series.";
    case "E_MUST_MELD_EATEN":
      return "Must meld the eaten card before discarding.";
    case "E_NO_REDISCARD":
      return "Can't discard the same card you just ate this turn.";
    default: {
      const cleaned = msg
        .join(" ")
        .replace(/\bE_[A-Z0-9_]+\b[:\s-]*/g, "")
        .trim();
      return cleaned || "Move blocked by active house rules.";
    }
  }
}

/**
 * Compute exact whole-card slot count so fans never slice a card in half.
 * Reserves edge space for tucked ghost anchors (44% exposed each) whenever total > capacity.
 * @param {{
 *   total: number,
 *   availPx: number,
 *   cardPx: number,
 *   stepFactor: number,
 *   maxSlots: number,
 *   minSlots?: number,
 * }} cfg
 */
function computeDiscreteSlots(cfg) {
  const { total, availPx, cardPx, stepFactor, maxSlots, minSlots = 3 } = cfg;
  if (total <= 0) return 0;
  const stepPx = cardPx * stepFactor;
  const fullW = cardPx + Math.max(0, total - 1) * stepPx;
  if (total <= maxSlots && fullW <= availPx) return total;

  const ghostBudget = cardPx * 0.44 * 2;
  const fitWithGhosts = Math.floor((availPx - ghostBudget - cardPx) / Math.max(1, stepPx)) + 1;
  return Math.max(minSlots, Math.min(maxSlots, Math.min(total, fitWithGhosts)));
}

/**
 * Format 1-based range string for ghost anchor tags ("1..3" or single "1").
 * @param {number} from1
 * @param {number} to1
 */
function formatGhostRange(from1, to1) {
  return from1 >= to1 ? String(from1) : `${from1}..${to1}`;
}

/**
 * Render a tucked z-index:0 dashed ghost card anchor for discrete ±1 pagination.
 * @param {{
 *   dir: "prev" | "next",
 *   from1: number,
 *   to1: number,
 *   label: string,
 *   onStep: () => void,
 * }} cfg
 */
function renderGhostAnchor(cfg) {
  const isPrev = cfg.dir === "prev";
  const rangeTxt = formatGhostRange(cfg.from1, cfg.to1);
  const tagTxt = isPrev ? `‹ ${rangeTxt}` : `${rangeTxt} ›`;
  return lmn(
    "button",
    {
      type: "button",
      class: `fan-ghost-btn is-${cfg.dir}`,
      "data-ghost-dir": cfg.dir,
      "aria-label": `${cfg.label} (${rangeTxt})`,
      title: `${cfg.label} (${rangeTxt})`,
      do: ({ on }) =>
        on("click", (ev) => {
          ev.stopPropagation();
          cfg.onStep();
        }),
    },
    [
      lmn("span", { class: "fan-ghost-card", "aria-hidden": "true" }, [
        lmn("span", { class: "fan-ghost-chev" }, isPrev ? "‹" : "›"),
      ]),
      lmn("span", { class: "fan-ghost-tag" }, tagTxt),
    ],
  );
}

async function boot() {
  const root = document.getElementById("app");
  if (!root) return;

  const persisted = loadPersistedState();
  const deckPrefs = loadDeckPrefs("rummy_deck_prefs_v1");
  const initialTheme = deckPrefs?.themeMode ?? (persisted?.theme === "light" ? "light" : "dark");
  const initialSize = persisted?.cardSize ?? "m";
  const initialVerso = persisted?.cardVerso ?? "navy";
  const initialStock = deckPrefs?.cardStock ?? "auto";
  const initialFace = deckPrefs?.cardFace ?? "corner";
  const initialDeckColors = deckPrefs?.deckColors ?? "2";
  applyDeckAttrs({
    themeMode: initialTheme,
    cardStock: initialStock,
    cardFace: initialFace,
    cardVerso: initialVerso,
    deckColors: initialDeckColors,
  });

  const reducedMotionMq = window.matchMedia("(prefers-reduced-motion: reduce)");
  const colorSchemeMq = window.matchMedia("(prefers-color-scheme: dark)");

  const store = op.state({
    ready: false,
    busy: false,
    bootError: "",
    theme: initialTheme,
    cardSize: initialSize,
    cardVerso: initialVerso,
    cardStock: initialStock,
    cardFace: initialFace,
    deckColors: initialDeckColors,
    uiMode: persisted?.uiMode ?? /** @type {"play" | "engine"} */ ("play"),
    sortMode: persisted?.sortMode ?? /** @type {"suit" | "rank"} */ ("suit"),
    showHints: persisted?.showHints ?? true,
    autoPlay: false,
    autoSpeed: /** @type {"1x" | "fast"} */ ("1x"),
    menuOpen: false,
    handCursor: 0,
    handKeyNav: false,
    deckOpen: false,
    scenariosOpen: false,
    rulesOpen: false,
    techSpecId: /** @type {string | null} */ (null),
    graphLayer: persisted?.graphLayer ?? /** @type {"fsa" | "all"} */ ("fsa"),
    graphDir: persisted?.graphDir ?? /** @type {"TB" | "LR"} */ ("TB"),
    inspectorTab: persisted?.inspectorTab ?? /** @type {"trace" | "canon" | "history"} */ ("trace"),
    mobileEngineTab: /** @type {"table" | "graph" | "inspector"} */ ("table"),
    highlightLine: 0,
    inspectedNodeKey: /** @type {string | null} */ (null),
    proofStatus: /** @type {Record<string, { verified: boolean, recomputed: string }>} */ ({}),
    meta: { abi: 0, version: "", wasmBytes: 0, wasmSource: "" },
    snapshot: /** @type {any} */ (null),
    traces: /** @type {import("./engine.js").TraceEntry[]} */ ([]),
    revision: 0,
  });

  // Worker RPC bridge (strict 3-way FoW)
  const worker = new Worker("./dealer.worker.js", { type: "module" });
  let nextReqId = 1;
  /** @type {Map<number, { resolve: (v: any) => void, reject: (e: Error) => void }>} */
  const pending = new Map();

  worker.onmessage = (ev) => {
    const msg = ev.data ?? {};
    const entry = pending.get(Number(msg.reqId));
    if (!entry) return;
    pending.delete(Number(msg.reqId));
    if (msg.ok) entry.resolve(msg.payload);
    else entry.reject(new Error(String(msg.payload ?? "Worker error")));
  };
  worker.onerror = (err) => {
    store.bootError = err.message || "Worker crashed";
    store.revision += 1;
  };

  /** @param {Record<string, unknown>} payload */
  function rpc(payload) {
    const reqId = nextReqId;
    nextReqId += 1;
    return new Promise((resolve, reject) => {
      pending.set(reqId, { resolve, reject });
      worker.postMessage({ ...payload, reqId });
    });
  }

  let aiTimer = 0;
  let lastAnimSeq = 0;
  let discardWinStart = 0;
  let handWinStart = 0;
  let lastSelDepth = 1;
  let lastHandCursor = -1;
  let lastRoundForWin = -1;
  let resizeRaf = 0;
  window.addEventListener("resize", () => {
    if (resizeRaf) return;
    resizeRaf = requestAnimationFrame(() => {
      resizeRaf = 0;
      store.revision += 1;
    });
  });

  function persistNow() {
    const snap = store.snapshot;
    /** @type {Record<string, number>} */
    const savedScores = {};
    if (snap?.seats) {
      for (const seat of snap.seats) savedScores[seat.id] = seat.totalScore;
    }
    saveDeckPrefs(
      {
        themeMode: store.theme,
        cardStock: store.cardStock,
        cardFace: store.cardFace,
        deckColors: store.deckColors,
      },
      "rummy_deck_prefs_v1",
    );
    savePersistedState({
      seatCount: snap?.seatCount ?? 4,
      activeOverlays: snap?.activeOverlays ?? [...REMI_INDONESIA_OVERLAYS],
      savedScores,
      roundCounter: snap?.roundCounter ?? 0,
      sortMode: store.sortMode,
      showHints: store.showHints,
      uiMode: store.uiMode,
      theme: applyDeckAttrs({
        themeMode: store.theme,
        cardStock: store.cardStock,
        cardFace: store.cardFace,
        cardVerso: store.cardVerso,
        deckColors: store.deckColors,
      }).resolvedTheme,
      cardSize: store.cardSize,
      cardVerso: store.cardVerso,
      graphLayer: store.graphLayer,
      graphDir: store.graphDir,
      inspectorTab: store.inspectorTab,
      coachOpen: false,
      scenarioId: "",
    });
  }

  /** @param {any} payload */
  function applyWorkerPayload(payload) {
    if (payload.meta) store.meta = payload.meta;
    if (payload.snapshot) store.snapshot = payload.snapshot;
    if (Array.isArray(payload.traces)) store.traces = payload.traces;
    store.ready = true;
    store.bootError = "";

    const snap = store.snapshot;
    if (snap && (snap.state !== "draw_phase" || snap.activeIsAi || snap.rules?.digMode === "off")) {
    }
    if (snap?.state === "settled" && snap.proof && !store.proofStatus[snap.commitSha256]) {
      const commit = String(snap.commitSha256);
      const observed = [
        ...(snap.tableMelds ?? []).flatMap((/** @type {any} */ m) => m.cards ?? []),
        ...(snap.discardPile ?? []),
        ...(snap.seats ?? []).flatMap((/** @type {any} */ x) => x.revealedCards ?? []),
      ];
      verifyRoundProof(snap.proof, commit, observed).then((res) => {
        store.proofStatus = {
          ...store.proofStatus,
          [commit]: { verified: res.verified, recomputed: res.recomputed },
        };
        store.revision += 1;
      });
    }
    if (snap?.state === "settled" && store.autoPlay) {
      store.autoPlay = false;
    }

    persistNow();
    store.revision += 1;
    scheduleLoop();
  }

  /** @param {Record<string, unknown>} payload */
  async function send(payload) {
    if (store.busy) return;
    store.busy = true;
    try {
      const res = await rpc(payload);
      store.busy = false;
      applyWorkerPayload(res);
    } catch (err) {
      store.busy = false;
      store.bootError = err instanceof Error ? err.message : String(err);
      store.revision += 1;
    }
  }

  function stopAutoPlay() {
    if (aiTimer) {
      window.clearTimeout(aiTimer);
      aiTimer = 0;
    }
    store.autoPlay = false;
  }

  function scheduleLoop() {
    if (aiTimer) {
      window.clearTimeout(aiTimer);
      aiTimer = 0;
    }
    const snap = store.snapshot;
    if (!snap || snap.loadError) return;
    const isFast = store.autoPlay && store.autoSpeed === "fast";
    const stepDelay = isFast ? 65 : 420;

    if (snap.activeIsAi && (snap.state === "draw_phase" || snap.state === "meld_phase")) {
      aiTimer = window.setTimeout(() => {
        void send({ type: "step_ai" });
      }, stepDelay);
      return;
    }

    if (store.autoPlay) {
      if (snap.state === "ready" || snap.state === "settled") {
        aiTimer = window.setTimeout(
          () => {
            void send({ type: "deal" });
          },
          isFast ? 65 : 320,
        );
      } else if (snap.state === "draw_phase" || snap.state === "meld_phase") {
        aiTimer = window.setTimeout(() => {
          void send({ type: "step_bot" });
        }, stepDelay);
      }
    }
  }

  function closePopovers() {
    store.menuOpen = false;
    store.deckOpen = false;
    store.scenariosOpen = false;
    store.techSpecId = null;
    store.revision += 1;
  }

  /** @param {string} evName */
  function probeFor(evName) {
    const snap = store.snapshot;
    if (!snap || !Array.isArray(snap.probeEdges)) return null;
    return snap.probeEdges.find((/** @type {any} */ e) => e.on === evName) ?? null;
  }

  /** @param {string} cardCode */
  function toggleCardSelection(cardCode) {
    const snap = store.snapshot;
    if (!snap || snap.activeIsAi || (snap.state !== "meld_phase" && snap.state !== "draw_phase")) {
      return;
    }
    const cur = Array.isArray(snap.selectedCards) ? [...snap.selectedCards] : [];
    const idx = cur.indexOf(cardCode);
    if (idx >= 0) cur.splice(idx, 1);
    else cur.push(cardCode);
    void send({ type: "select", cards: cur, targetMeldId: "" });
  }

  // ---- Static DOM Shell ----
  const headerSlot = lmn("header", { class: "top-bar" });
  const playStage = lmn("section", {
    class: "play-stage std52-stage",
    "data-ref": "playStage",
    "data-card-size": initialSize,
  });
  const feltWrap = lmn("div", { class: "rummy-felt std52-felt is-4p", "data-ref": "rummyFelt" });
  const oppBand = lmn("div", { class: "opp-compass-layer", "data-ref": "oppLayer" });
  const centerCore = lmn("div", { class: "table-core", "data-ref": "tableCore" });
  const handPod = lmn("div", { class: "hand-pod", "data-ref": "handPod" });
  const fxLayer = lmn("div", { class: "fx-layer", "data-ref": "fxLayer", "aria-hidden": "true" });
  const controlRail = lmn("aside", { class: "control-rail", "data-ref": "controlRail" });

  // Persistent rail footer so rapid Auto ticks never detach buttons mid-click
  const railBody = lmn("div", { class: "rail-body" });
  const autoBtnLbl = lmn("span", {}, "▶ Auto");
  const autoBtn = lmn(
    "button",
    {
      type: "button",
      class: "foot-btn",
      "data-ref": "autoBtn",
      do: ({ on }) =>
        on("click", () => {
          if (store.autoPlay) {
            stopAutoPlay();
          } else {
            store.autoPlay = true;
          }
          store.revision += 1;
          scheduleLoop();
        }),
    },
    [autoBtnLbl, lmn("kbd", { class: "kbd-hint" }, "A")],
  );
  const autoSpeedBtn = lmn(
    "button",
    {
      type: "button",
      class: "foot-btn foot-speed-btn",
      "data-ref": "autoSpeedBtn",
      title: "Toggle Auto & AI playback speed (1× watchable vs Fast)",
      do: ({ on }) =>
        on("click", () => {
          store.autoSpeed = store.autoSpeed === "1x" ? "fast" : "1x";
          store.revision += 1;
          if (store.autoPlay) scheduleLoop();
        }),
    },
    "1×",
  );
  const railFootProof = lmn("div", { class: "rail-foot-proof" });
  const railFoot = lmn("div", { class: "rail-foot" }, [
    lmn("div", { class: "rail-foot-left" }, [autoBtn, autoSpeedBtn]),
    railFootProof,
  ]);
  controlRail.append(railBody, railFoot);

  feltWrap.append(oppBand, centerCore, handPod, fxLayer);
  playStage.append(feltWrap, controlRail);

  // Engine Workbench DOM
  const engineStage = lmn("section", {
    class: "engine-stage",
    "data-ref": "engineStage",
    hidden: true,
  });
  const engineMobTabs = lmn("div", { class: "engine-mob-tabs", "data-ref": "engineMobTabs" });
  const engineGrid = lmn("div", { class: "engine-grid" });
  const engLeft = lmn("div", { class: "eng-pane eng-left", "data-ref": "engLeft" });
  const engCenter = lmn("div", { class: "eng-pane eng-center", "data-ref": "engCenter" });
  const engGraphHead = lmn("div", { class: "eng-pane-head", "data-ref": "engGraphHead" });
  const engGraphHost = lmn("div", { class: "eng-graph-host", "data-ref": "engGraphHost" });
  engGraphHost.addEventListener("click", (ev) => {
    const el = ev.target instanceof Element ? ev.target.closest(".rm-gnode") : null;
    if (!(el instanceof HTMLElement)) return;
    const kind = el.dataset.kind || "state";
    const nodeId = el.dataset.nodeId || "";
    if (!nodeId) return;
    const key = `${kind}:${nodeId}`;
    store.inspectedNodeKey = key;
    store.techSpecId = `node:${key}`;
    store.revision += 1;
  });
  engCenter.append(engGraphHead, engGraphHost);
  const engRight = lmn("div", { class: "eng-pane eng-right", "data-ref": "engRight" });
  engineGrid.append(engLeft, engCenter, engRight);
  engineStage.append(engineMobTabs, engineGrid);

  // Popovers
  const deckPopover = lmn("div", {
    class: "deck-popover",
    "data-ref": "deckPopover",
    hidden: true,
  });
  const scenariosPopover = lmn("div", {
    class: "scenarios-popover",
    "data-ref": "scenariosPopover",
    hidden: true,
  });
  const techPopover = lmn("div", {
    class: "tech-popover",
    "data-ref": "techPopover",
    hidden: true,
  });

  const shell = lmn("div", { class: "app-shell" }, [
    headerSlot,
    lmn("main", { class: "main-stage" }, [playStage, engineStage]),
    deckPopover,
    scenariosPopover,
    techPopover,
  ]);
  root.replaceChildren(shell);

  /** @type {import("lmnop/davis/vis/graph").VisGraphElement | null} */
  let graphVisRef = null;
  let lastGraphSig = "";

  colorSchemeMq.addEventListener("change", () => {
    if (store.theme === "system") {
      applyDeckAttrs({
        themeMode: store.theme,
        cardStock: store.cardStock,
        cardFace: store.cardFace,
        cardVerso: store.cardVerso,
        deckColors: store.deckColors,
      });
      store.revision += 1;
    }
  });

  // Close header dropdown menu on outside click (menuCloseOutside)
  window.addEventListener("click", (ev) => {
    if (!store.menuOpen) return;
    const target = ev.target instanceof Element ? ev.target : null;
    if (target?.closest("[data-ref='headerMenu']") || target?.closest("[data-ref='menuBtn']")) {
      return;
    }
    store.menuOpen = false;
    store.revision += 1;
  });

  // ---- Keyboard shortcuts gated strictly by OP_PROBE ----
  window.addEventListener("keydown", (ev) => {
    if (ev.target instanceof HTMLInputElement || ev.target instanceof HTMLTextAreaElement) return;
    if (ev.metaKey || ev.ctrlKey || ev.altKey) return;
    const key = ev.key.toLowerCase();

    if (key === "escape") {
      if (store.autoPlay) {
        stopAutoPlay();
        store.revision += 1;
        return;
      }
      if (store.menuOpen || store.deckOpen || store.scenariosOpen || store.techSpecId) {
        closePopovers();
        return;
      }
      if ((store.snapshot?.selectedCards?.length ?? 0) > 0) {
        void send({ type: "select", cards: [], targetMeldId: "" });
      }
      return;
    }

    const snap = store.snapshot;
    if (!snap || snap.loadError) return;

    if (key === "a") {
      if (store.autoPlay) stopAutoPlay();
      else store.autoPlay = true;
      store.revision += 1;
      scheduleLoop();
      return;
    }

    if (store.busy) return;

    if (snap.activeIsAi) return;

    if (ev.code === "Space" && (snap.state === "ready" || snap.state === "settled")) {
      ev.preventDefault();
      void send({ type: "deal" });
      return;
    }
    if (snap.state === "draw_phase") {
      const maxDepth =
        snap.rules?.digMode !== "off"
          ? Number(snap.discardCount ?? 0)
          : Math.min(1, Number(snap.discardCount ?? 0));
      const curDepth = Math.max(
        1,
        Math.min(Math.max(1, maxDepth), Number(snap.selectedPickDepth ?? 1)),
      );
      if (ev.key === "ArrowRight" && maxDepth > 1) {
        ev.preventDefault();
        const next = Math.min(maxDepth, curDepth + 1);
        if (next !== curDepth) void send({ type: "select", pickDepth: next });
        return;
      }
      if (ev.key === "ArrowLeft" && maxDepth > 1) {
        ev.preventDefault();
        const next = Math.max(1, curDepth - 1);
        if (next !== curDepth) void send({ type: "select", pickDepth: next });
        return;
      }
      if (ev.key >= "1" && ev.key <= "9") {
        const n = Number(ev.key);
        if (n <= maxDepth) {
          ev.preventDefault();
          void send({ type: "select", pickDepth: n });
        }
        return;
      }
      if (key === "d" && probeFor("draw_stock")?.passable) {
        void send({ type: "act", event: "draw_stock" });
        return;
      }
      if ((key === "e" || ev.key === "Enter") && probeFor("eat_discard")?.passable) {
        ev.preventDefault();
        void send({ type: "act", event: "eat_discard", pickDepth: curDepth });
        return;
      }
    }
    if (snap.state === "meld_phase") {
      const hand = sortCards(
        snap.humanHand ?? [],
        store.sortMode,
        Boolean(snap.rules?.aceHighOnly),
      );
      const len = hand.length;
      if (len > 0) {
        const cur = Math.max(0, Math.min(len - 1, store.handCursor));
        if (ev.key === "ArrowRight") {
          ev.preventDefault();
          store.handCursor = Math.min(len - 1, store.handKeyNav ? cur + 1 : 0);
          store.handKeyNav = true;
          store.revision += 1;
          return;
        }
        if (ev.key === "ArrowLeft") {
          ev.preventDefault();
          store.handCursor = Math.max(0, store.handKeyNav ? cur - 1 : len - 1);
          store.handKeyNav = true;
          store.revision += 1;
          return;
        }
        if (ev.code === "Space" || ev.key === "Enter") {
          ev.preventDefault();
          const idx = Math.max(0, Math.min(len - 1, store.handCursor));
          store.handCursor = idx;
          store.handKeyNav = true;
          toggleCardSelection(hand[idx]);
          return;
        }
        if ((ev.key >= "1" && ev.key <= "9") || ev.key === "0") {
          const idx = ev.key === "0" ? 9 : Number(ev.key) - 1;
          if (idx < len) {
            ev.preventDefault();
            store.handCursor = idx;
            store.handKeyNav = true;
            toggleCardSelection(hand[idx]);
          }
          return;
        }
      }
      if (key === "m" && probeFor("meld")?.passable) {
        void send({ type: "act", event: "meld" });
        return;
      }
      if (key === "l" && probeFor("layoff")?.passable) {
        void send({ type: "act", event: "layoff" });
        return;
      }
      if (key === "t" && probeFor("discard")?.passable) {
        void send({ type: "act", event: "discard" });
      }
    }
  });

  // ---- Reactive Render Loop ----
  function renderHeader() {
    const snap = store.snapshot;
    const shaShort = snap?.fingerprint ? snap.fingerprint.slice(0, 8) : "err";
    const seatCount = snap?.seatCount ?? 4;

    headerSlot.replaceChildren(
      lmn("div", { class: "tb-left" }, [
        lmn("span", { class: "brand" }, [
          brandMark(20),
          lmn("strong", {}, "exert"),
          lmn("span", { class: "brand-sub" }, "Rummy"),
        ]),
        lmn("div", { class: "seg-group" }, [
          lmn(
            "button",
            {
              type: "button",
              class: `seg-btn ${store.uiMode === "play" ? "is-active" : ""}`,
              "data-mode": "play",
              do: ({ on }) =>
                on("click", () => {
                  store.uiMode = "play";
                  persistNow();
                  store.revision += 1;
                }),
            },
            "Play",
          ),
          lmn(
            "button",
            {
              type: "button",
              class: `seg-btn ${store.uiMode === "engine" ? "is-active" : ""}`,
              "data-mode": "engine",
              do: ({ on }) =>
                on("click", () => {
                  store.uiMode = "engine";
                  persistNow();
                  store.revision += 1;
                  requestAnimationFrame(() => graphVisRef?.fit?.());
                }),
            },
            "Engine",
          ),
        ]),
        lmn("div", { class: "seg-group tb-seats-desktop", title: "Clockwise Seats (std52)" }, [
          ...[2, 3, 4].map((n) =>
            lmn(
              "button",
              {
                type: "button",
                class: `seg-btn ${seatCount === n ? "is-active" : ""}`,
                "data-seats": String(n),
                do: ({ on }) =>
                  on("click", () => {
                    store.autoPlay = false;
                    void send({ type: "set_seat_count", seatCount: n });
                  }),
              },
              `${n}P`,
            ),
          ),
        ]),
      ]),
      lmn("div", { class: "tb-right" }, [
        lmn(
          "button",
          {
            type: "button",
            class: `tb-btn menu-toggle-btn ${store.menuOpen ? "is-on" : ""}`,
            "data-ref": "menuBtn",
            "aria-label": "Menu",
            "aria-expanded": store.menuOpen ? "true" : "false",
            title: "Menu (Hints, Deck, Scenarios, Theme, Reset)",
            do: ({ on }) =>
              on("click", (ev) => {
                ev.stopPropagation();
                store.menuOpen = !store.menuOpen;
                if (store.menuOpen) {
                  store.deckOpen = false;
                  store.scenariosOpen = false;
                }
                store.revision += 1;
              }),
          },
          [
            lmn("span", { class: "menu-ico", "aria-hidden": "true" }, "☰"),
            lmn("span", { class: "menu-lbl" }, "Menu"),
          ],
        ),
        lmn(
          "div",
          {
            class: "header-menu-pop",
            "data-ref": "headerMenu",
            hidden: !store.menuOpen,
          },
          [
            lmn("div", { class: "menu-seats-row" }, [
              lmn("span", { class: "menu-sec-lbl" }, "Seats"),
              lmn("div", { class: "seg-group" }, [
                ...[2, 3, 4].map((n) =>
                  lmn(
                    "button",
                    {
                      type: "button",
                      class: `seg-btn ${seatCount === n ? "is-active" : ""}`,
                      "data-menu-seats": String(n),
                      do: ({ on }) =>
                        on("click", () => {
                          store.autoPlay = false;
                          store.menuOpen = false;
                          void send({ type: "set_seat_count", seatCount: n });
                        }),
                    },
                    `${n}P`,
                  ),
                ),
              ]),
            ]),
            lmn("div", { class: "menu-items-col" }, [
              lmn(
                "button",
                {
                  type: "button",
                  role: "switch",
                  "aria-checked": store.showHints ? "true" : "false",
                  class: `menu-item is-switch ${store.showHints ? "is-on" : ""}`,
                  "data-ref": "hintsBtn",
                  do: ({ on }) =>
                    on("click", () => {
                      store.showHints = !store.showHints;
                      persistNow();
                      store.revision += 1;
                    }),
                },
                [
                  lmn("span", { class: "mi-lbl" }, "Hints"),
                  lmn("span", { class: "mi-right" }, [
                    lmn("span", { class: "mi-state" }, store.showHints ? "On" : "Off"),
                    lmn(
                      "span",
                      {
                        class: `mi-switch ${store.showHints ? "is-on" : ""}`,
                        "aria-hidden": "true",
                      },
                      [lmn("span", { class: "mi-knob" })],
                    ),
                  ]),
                ],
              ),
              lmn("div", { class: "deck-ctrl-row", "data-ref": "themeGroup" }, [
                lmn("span", { class: "deck-ctrl-lbl" }, "Theme"),
                lmn(
                  "div",
                  { class: "seg-group deck-seg-ctrl" },
                  THEME_MODES.map((tm) =>
                    lmn(
                      "button",
                      {
                        type: "button",
                        class: `seg-btn ${store.theme === tm.id ? "is-active" : ""}`,
                        "data-set-theme": tm.id,
                        do: ({ on }) =>
                          on("click", () => {
                            store.theme = tm.id;
                            applyDeckAttrs({
                              themeMode: store.theme,
                              cardStock: store.cardStock,
                              cardFace: store.cardFace,
                              cardVerso: store.cardVerso,
                              deckColors: store.deckColors,
                            });
                            persistNow();
                            store.revision += 1;
                          }),
                      },
                      tm.label,
                    ),
                  ),
                ),
              ]),
              ...renderDeckControls({
                cardSize: store.cardSize,
                cardVerso: store.cardVerso,
                cardStock: store.cardStock,
                cardFace: store.cardFace,
                deckColors: store.deckColors,
                onSize: (sz) => {
                  store.cardSize = sz;
                  persistNow();
                  store.revision += 1;
                },
                onVerso: (v) => {
                  store.cardVerso = v;
                  applyDeckAttrs({
                    themeMode: store.theme,
                    cardStock: store.cardStock,
                    cardFace: store.cardFace,
                    cardVerso: store.cardVerso,
                    deckColors: store.deckColors,
                  });
                  persistNow();
                  store.revision += 1;
                },
                onStock: (st) => {
                  store.cardStock = st;
                  applyDeckAttrs({
                    themeMode: store.theme,
                    cardStock: store.cardStock,
                    cardFace: store.cardFace,
                    cardVerso: store.cardVerso,
                    deckColors: store.deckColors,
                  });
                  persistNow();
                  store.revision += 1;
                },
                onFace: (fc) => {
                  store.cardFace = fc;
                  applyDeckAttrs({
                    themeMode: store.theme,
                    cardStock: store.cardStock,
                    cardFace: store.cardFace,
                    cardVerso: store.cardVerso,
                    deckColors: store.deckColors,
                  });
                  persistNow();
                  store.revision += 1;
                },
                onColors: (cm) => {
                  store.deckColors = cm;
                  applyDeckAttrs({
                    themeMode: store.theme,
                    cardStock: store.cardStock,
                    cardFace: store.cardFace,
                    cardVerso: store.cardVerso,
                    deckColors: store.deckColors,
                  });
                  persistNow();
                  store.revision += 1;
                },
              }),
              lmn("div", { class: "menu-divider", role: "separator" }),
              lmn(
                "details",
                {
                  class: "menu-details",
                  "data-ref": "scenariosDetails",
                  open: store.scenariosOpen,
                },
                [
                  lmn(
                    "summary",
                    {
                      class: "menu-item is-details-sum",
                      "data-ref": "scenariosBtn",
                      do: ({ on }) =>
                        on("click", (ev) => {
                          ev.preventDefault();
                          store.scenariosOpen = !store.scenariosOpen;
                          store.revision += 1;
                        }),
                    },
                    [
                      lmn("span", { class: "mi-lbl" }, "Scenarios"),
                      lmn("span", { class: "mi-state" }, String(RUMMY_SCENARIOS.length)),
                    ],
                  ),
                  lmn(
                    "div",
                    { class: "scen-list menu-scen-list" },
                    RUMMY_SCENARIOS.map((sc) =>
                      lmn(
                        "button",
                        {
                          type: "button",
                          class: "scen-btn",
                          "data-scenario": sc.id,
                          do: ({ on }) =>
                            on("click", () => {
                              store.autoPlay = false;
                              store.menuOpen = false;
                              store.scenariosOpen = false;
                              void send({
                                type: "scenario",
                                seatCount: sc.seatCount,
                                overlays: sc.overlays,
                                seed: sc.seed,
                                fixedTop: sc.fixedTop,
                                autoDeal: sc.autoDeal !== false,
                              });
                            }),
                        },
                        [lmn("strong", {}, sc.title), lmn("span", {}, sc.summary)],
                      ),
                    ),
                  ),
                ],
              ),
              lmn("div", { class: "menu-divider", role: "separator" }),
              lmn(
                "button",
                {
                  type: "button",
                  class: "menu-item is-danger",
                  "data-ref": "resetBtn",
                  do: ({ on }) =>
                    on("click", () => {
                      store.autoPlay = false;
                      store.menuOpen = false;
                      clearPersistedState();
                      clearDeckPrefs("rummy_deck_prefs_v1");
                      void send({ type: "reset_all" });
                    }),
                },
                "Reset",
              ),
              lmn(
                "button",
                {
                  type: "button",
                  class: "menu-meta-plain",
                  "data-ref": "metaChip",
                  title: "Inspect compiled House Canon SHA",
                  do: ({ on }) =>
                    on("click", () => {
                      store.menuOpen = false;
                      store.scenariosOpen = false;
                      store.techSpecId = store.techSpecId === "feat:sha" ? null : "feat:sha";
                      store.revision += 1;
                    }),
                },
                `exert ${store.meta.version || "v0.8"} · ABI v${store.meta.abi || 2} · FoW · sha=${shaShort}`,
              ),
            ]),
          ],
        ),
      ]),
    );
  }

  function renderFelt() {
    const snap = store.snapshot;
    if (!snap) return;

    playStage.dataset.cardSize = store.cardSize;
    feltWrap.className = `rummy-felt std52-felt is-${snap.seatCount}p`;

    const isSettled = snap.state === "settled";
    const proofCheck = snap.commitSha256 ? store.proofStatus[snap.commitSha256] : null;
    const drawProbe = probeFor("draw_stock");
    const eatProbe = probeFor("eat_discard");
    const legalLayoffSet = new Set(snap.legalLayoffMeldIds ?? []);
    /** @type {Map<string, any[]>} */
    const meldsBySeat = new Map();
    for (const m of snap.tableMelds ?? []) {
      const list = meldsBySeat.get(m.ownerSeatId) ?? [];
      list.push(m);
      meldsBySeat.set(m.ownerSeatId, list);
    }

    /** Render compact per-seat Open Melds attached to that seat's space.
     * @param {string} seatId
     * @param {string} extraCls
     */
    const renderSeatMelds = (seatId, extraCls = "") => {
      const list = meldsBySeat.get(seatId) ?? [];
      if (list.length === 0) return "";
      return lmn(
        "div",
        { class: `seat-melds ${extraCls}`, "data-seat-melds": seatId },
        list.map((/** @type {any} */ meld) => {
          const canLayHere = legalLayoffSet.has(meld.id);
          return lmn(
            "button",
            {
              type: "button",
              class: `meld-group ${canLayHere ? "is-layoff-target" : ""}`,
              "data-meld-id": meld.id,
              disabled: !canLayHere,
              title: canLayHere
                ? `Click to lay off ${snap.selectedCards[0]} onto ${meld.ownerName}'s ${meld.kind}`
                : `${meld.ownerName}'s ${meld.kind === "run" ? "Seri" : "Set"} (${meld.cards.join(" ")})`,
              do: ({ on }) =>
                on("click", () => {
                  if (!canLayHere) return;
                  void send({
                    type: "act",
                    event: "layoff",
                    cards: snap.selectedCards,
                    targetMeldId: meld.id,
                  });
                }),
            },
            [
              lmn("div", { class: "meld-meta" }, [
                lmn(
                  "span",
                  { class: "meld-kind" },
                  meld.kind === "run" ? "SERI" : meld.isSeries ? "4A SERI" : "SET",
                ),
              ]),
              lmn(
                "div",
                { class: "meld-cards" },
                meld.cards.map((/** @type {string} */ c) => renderCardBadge(c)),
              ),
            ],
          );
        }),
      );
    };

    // 1. Edge-Hugging Opponent Compass Slots (Summary Tile + Per-Seat Open Melds)
    const opponents = snap.seats
      .map((/** @type {any} */ seat, /** @type {number} */ idx) => ({ seat, idx }))
      .filter((/** @type {any} */ x) => x.seat.owner === "ai");

    oppBand.replaceChildren(
      ...opponents.map((/** @type {{ seat: any, idx: number }} */ { seat, idx }) => {
        const posCls = compassPosForOpponent(snap.seatCount, idx);
        const isActive =
          snap.activeSeatId === seat.id &&
          (snap.state === "draw_phase" || snap.state === "meld_phase");
        const isWinner = isSettled && snap.winnerSeatId === seat.id;
        const seriPill = snap.rules.dasarSeri
          ? lmn(
              "span",
              { class: `opp-pill ${seat.hasPureSeri ? "is-seri-ok" : "is-seri-wait"}` },
              seat.hasPureSeri ? "Seri ✓" : "No Seri",
            )
          : "";
        return lmn("div", { class: `seat-slot ${posCls}`, "data-seat-slot": seat.id }, [
          lmn(
            "div",
            {
              class: `opp-pod ${posCls} ${isActive ? "is-active" : ""} ${isWinner ? "is-winner" : ""}`,
              "data-seat": seat.id,
            },
            [
              lmn("div", { class: "opp-head" }, [
                lmn("span", { class: "opp-name-grp" }, [
                  lmn("strong", {}, seat.name),
                  seat.aiStyle
                    ? lmn("span", { class: "ai-badge" }, seat.aiStyle.toUpperCase())
                    : "",
                ]),
                lmn("span", { class: "opp-rank" }, `#${seat.rank}`),
              ]),
              lmn("div", { class: "opp-body" }, [
                lmn("div", { class: "opp-card-box", title: "Cards in hand (sealed in worker)" }, [
                  createVersoFace(false),
                  lmn("span", { class: "opp-card-num" }, `×${seat.cardCount}`),
                ]),
                lmn("div", { class: "opp-meta-rows" }, [
                  lmn("div", { class: "opp-score-row" }, [
                    lmn(
                      "span",
                      { class: "opp-pill is-total", title: "Match score (Race to 500)" },
                      String(seat.totalScore),
                    ),
                    lmn(
                      "span",
                      { class: "opp-pill is-meld", title: "Melded points this round" },
                      `+${seat.roundMeldPts}`,
                    ),
                  ]),
                  isSettled && Array.isArray(seat.revealedCards)
                    ? lmn("div", { class: "opp-status-row opp-foot", "data-ref": "oppReveal" }, [
                        seriPill,
                        lmn(
                          "span",
                          { class: seat.revealedCards.length === 0 ? "rev-closed" : "rev-delta" },
                          seat.revealedCards.length === 0
                            ? `Closed (${seat.roundDelta >= 0 ? "+" : ""}${seat.roundDelta})`
                            : `Deadwood (${seat.roundDelta >= 0 ? "+" : ""}${seat.roundDelta})`,
                        ),
                      ])
                    : lmn("div", { class: "opp-status-row opp-foot" }, [
                        seriPill,
                        isActive ? lmn("span", { class: "turn-dot" }) : "",
                        lmn(
                          "span",
                          { class: "opp-act" },
                          isActive ? ["Thinking..."] : renderCardText(seat.lastAction || "Waiting"),
                        ),
                      ]),
                ]),
              ]),
              isSettled && Array.isArray(seat.revealedCards) && seat.revealedCards.length > 0
                ? lmn(
                    "div",
                    { class: "opp-deadwood-row", "data-ref": "oppDeadwood" },
                    seat.revealedCards.map((/** @type {string} */ c) => renderCardBadge(c)),
                  )
                : "",
            ],
          ),
          renderSeatMelds(seat.id, "is-opp"),
        ]);
      }),
    );

    // 2. Dead-Center Arena: ONLY Stock + Option B Single-Row Top-7 Sliding Window Discard
    const isHumanDraw = snap.state === "draw_phase" && !snap.activeIsAi;
    const canClickStock = isHumanDraw && Boolean(drawProbe?.passable);
    const isStrictDig = snap.rules.digMode !== "off";
    const selDepth = Math.max(
      1,
      Math.min(Math.max(1, snap.discardCount), Number(snap.selectedPickDepth ?? 1)),
    );

    const isReadyState = snap.state === "ready" && !snap.loadError;
    const canInteractStock = canClickStock || (isReadyState && !store.busy);
    const stockDisplayCount = isReadyState ? 52 : snap.stockCount;

    const stockBtn = lmn("div", { class: "stock-col" }, [
      lmn("span", { class: "pile-lbl" }, "STOCK"),
      lmn(
        "button",
        {
          type: "button",
          class: `pile-box stock-box ${canInteractStock ? "is-clickable" : ""}`,
          "data-ref": "stockPile",
          disabled: !canInteractStock,
          title: isReadyState
            ? "Click or press Space to Deal Round"
            : canClickStock
              ? "Draw 1 sealed card from Stock (D)"
              : `Stock (${snap.stockCount} left)`,
          do: ({ on }) =>
            on("click", () => {
              if (isReadyState) void send({ type: "deal" });
              else void send({ type: "act", event: "draw_stock" });
            }),
        },
        [
          lmn("div", { class: "pile-card-wrap" }, [
            stockDisplayCount > 0
              ? lmn("div", { class: "shoe-stack" }, [createVersoFace(false)])
              : lmn("div", { class: "pile-empty" }, "0"),
            stockDisplayCount > 0
              ? lmn("span", { class: "pile-count" }, String(stockDisplayCount))
              : "",
          ]),
        ],
      ),
    ]);

    const previewByDepth = new Map(
      (Array.isArray(snap.digPreview) ? snap.digPreview : []).map((/** @type {any} */ item) => [
        item.depth,
        item,
      ]),
    );
    const rtlCards = [...(snap.discardPile ?? [])]
      .reverse()
      .map((/** @type {string} */ card, /** @type {number} */ i) => {
        const depth = i + 1;
        const pv = previewByDepth.get(depth);
        const passable = pv ? Boolean(pv.passable) : depth === 1 && Boolean(eatProbe?.passable);
        const reason = pv
          ? String(pv.reason)
          : depth === 1
            ? (primaryEatError(eatProbe?.errors)?.code ?? `Eat ${card}`)
            : "Dig disabled";
        return { depth, card, passable, reason };
      });

    /**
     * @param {{ depth: number, card: string, passable: boolean, reason: string }} item
     * @param {number} idx
     * @param {Array<unknown>} arr
     */
    const renderDiscardSlot = (item, idx, arr) => {
      const isTarget = isHumanDraw && item.depth === selDepth;
      const isScoop = isHumanDraw && selDepth > 1 && item.depth < selDepth;
      const isDim = isHumanDraw && !item.passable && !isTarget;
      const canInteract = isHumanDraw && (item.depth === 1 || isStrictDig);
      const slotZ = arr.length - idx;
      return lmn(
        "div",
        {
          class: [
            "rtl-slot",
            item.depth === 1 ? "is-slot-top" : "",
            isTarget ? "is-slot-target" : "",
            isScoop ? "is-slot-scoop" : "",
          ]
            .filter(Boolean)
            .join(" "),
          style: `--slot-z:${slotZ}`,
          "data-slot-z": String(slotZ),
        },
        [
          lmn(
            "button",
            {
              type: "button",
              class: [
                "rtl-card-btn",
                item.depth === 1 ? "is-top" : "is-buried",
                isTarget ? "is-dig-target" : "",
                isScoop ? "is-dig-scoop" : "",
                isDim ? "is-dim" : "",
                isHumanDraw ? (item.passable ? "is-legal" : "is-blocked") : "",
              ]
                .filter(Boolean)
                .join(" "),
              "data-dig-depth": String(item.depth),
              "data-dig-selected": isTarget ? "1" : "0",
              disabled: !canInteract,
              title: item.reason,
              do: ({ on }) => {
                on("click", () => {
                  if (!canInteract) return;
                  if (item.passable && (item.depth === 1 || item.depth === selDepth)) {
                    void send({ type: "act", event: "eat_discard", pickDepth: item.depth });
                  } else {
                    void send({ type: "select", pickDepth: item.depth });
                  }
                });
                on("contextmenu", (ev) => {
                  ev.preventDefault();
                  if (canInteract && item.passable) {
                    void send({ type: "act", event: "eat_discard", pickDepth: item.depth });
                  }
                });
              },
            },
            [
              createCardEl(item.card, "lg", snap.roundCounter, false),
              lmn(
                "span",
                {
                  class: [
                    "rtl-depth-tag",
                    item.depth === 1 ? "is-top-tag" : "",
                    isTarget || isScoop ? "is-active" : "",
                  ]
                    .filter(Boolean)
                    .join(" "),
                },
                `${isTarget && !item.passable ? "✕ " : ""}${item.depth === 1 ? "1·TOP" : String(item.depth)}`,
              ),
            ],
          ),
        ],
      );
    };

    const remPx = Number.parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
    const isNarrow = window.innerWidth <= 960;
    const feltW =
      feltWrap.clientWidth > 120
        ? feltWrap.clientWidth
        : isNarrow
          ? window.innerWidth - 16
          : Math.max(480, window.innerWidth - 310);
    const cardWRem = isNarrow
      ? 4
      : store.cardSize === "s"
        ? 4.25
        : store.cardSize === "l"
          ? 6.5
          : 5.25;
    const handCardPx = cardWRem * remPx;
    const discardCardPx = isNarrow
      ? 4 * remPx
      : Math.max(4 * remPx, Math.min(5.5 * remPx, handCardPx * 0.88));
    const isSplitFace = store.cardFace === "split";

    if (snap.roundCounter !== lastRoundForWin) {
      lastRoundForWin = snap.roundCounter;
      discardWinStart = 0;
      handWinStart = 0;
      lastSelDepth = 1;
      lastHandCursor = -1;
    }

    /** @type {HTMLElement} */
    let discardEl;
    if (isStrictDig) {
      const discardAvailPx = Math.max(180, feltW - discardCardPx - (isNarrow ? 44 : 72));
      const discardSlots = computeDiscreteSlots({
        total: rtlCards.length,
        availPx: discardAvailPx,
        cardPx: discardCardPx,
        stepFactor: isSplitFace ? 0.76 : 0.66,
        maxSlots: 7,
        minSlots: 3,
      });
      const maxDiscardStart = Math.max(0, rtlCards.length - discardSlots);
      if (isHumanDraw && selDepth !== lastSelDepth) {
        lastSelDepth = selDepth;
        const selIdx = selDepth - 1;
        if (selIdx < discardWinStart) discardWinStart = selIdx;
        else if (selIdx >= discardWinStart + discardSlots) {
          discardWinStart = selIdx - discardSlots + 1;
        }
      }
      discardWinStart = Math.max(0, Math.min(maxDiscardStart, discardWinStart));

      const visibleDiscard = rtlCards.slice(discardWinStart, discardWinStart + discardSlots);
      const hasPrevDiscard = discardWinStart > 0;
      const hasNextDiscard = discardWinStart + visibleDiscard.length < rtlCards.length;
      const stepDiscard = (/** @type {number} */ delta) => {
        const next = Math.max(0, Math.min(maxDiscardStart, discardWinStart + delta));
        if (next === discardWinStart) return;
        discardWinStart = next;
        store.revision += 1;
      };

      let discardSwipeX = 0;
      let discardSwipeY = 0;

      discardEl = lmn("div", { class: "discard-rtl-zone", "data-ref": "discardPile" }, [
        lmn("div", { class: "discard-rtl-head" }, [
          lmn("span", { class: "pile-lbl" }, [
            "DISCARD · ",
            snap.topDiscard ? renderCardBadge(snap.topDiscard) : "—",
            ` (${snap.discardCount})`,
          ]),
          isHumanDraw && snap.discardCount > 1
            ? lmn("span", { class: "rtl-keys-hint" }, "← → / 1-9 · Enter")
            : "",
        ]),
        visibleDiscard.length > 0
          ? lmn("div", { class: "discard-track" }, [
              lmn(
                "div",
                {
                  class: "discard-row-main",
                  "data-ref": "discardRtlRow",
                  "data-win-slots": String(discardSlots),
                  do: ({ on }) => {
                    on(
                      "wheel",
                      (ev) => {
                        if (maxDiscardStart <= 0) return;
                        const delta =
                          Math.abs(ev.deltaX) > Math.abs(ev.deltaY) ? ev.deltaX : ev.deltaY;
                        if (Math.abs(delta) < 4) return;
                        ev.preventDefault();
                        stepDiscard(delta > 0 ? 1 : -1);
                      },
                      { passive: false },
                    );
                    on(
                      "touchstart",
                      (ev) => {
                        if (ev.touches.length !== 1) return;
                        discardSwipeX = ev.touches[0].clientX;
                        discardSwipeY = ev.touches[0].clientY;
                      },
                      { passive: true },
                    );
                    on(
                      "touchend",
                      (ev) => {
                        if (maxDiscardStart <= 0 || ev.changedTouches.length !== 1) return;
                        const dx = ev.changedTouches[0].clientX - discardSwipeX;
                        const dy = ev.changedTouches[0].clientY - discardSwipeY;
                        if (Math.abs(dx) >= 28 && Math.abs(dx) > Math.abs(dy) * 1.2) {
                          stepDiscard(dx < 0 ? 1 : -1);
                        }
                      },
                      { passive: true },
                    );
                  },
                },
                [
                  hasPrevDiscard
                    ? renderGhostAnchor({
                        dir: "prev",
                        from1: 1,
                        to1: discardWinStart,
                        label: "Slide discard left 1 card",
                        onStep: () => stepDiscard(-1),
                      })
                    : "",
                  ...visibleDiscard.map(renderDiscardSlot),
                  hasNextDiscard
                    ? renderGhostAnchor({
                        dir: "next",
                        from1: discardWinStart + visibleDiscard.length + 1,
                        to1: rtlCards.length,
                        label: "Slide discard right 1 card",
                        onStep: () => stepDiscard(1),
                      })
                    : "",
                ],
              ),
            ])
          : lmn("div", { class: "discard-track" }, [
              lmn("div", { class: "discard-row-main" }, [lmn("div", { class: "pile-empty" }, "—")]),
            ]),
      ]);
    } else {
      const canClickTop = isHumanDraw && Boolean(eatProbe?.passable);
      discardEl = lmn("div", { class: "discard-group", "data-ref": "discardPile" }, [
        lmn("span", { class: "pile-lbl" }, [
          "DISCARD · ",
          snap.topDiscard ? renderCardBadge(snap.topDiscard) : "—",
        ]),
        lmn(
          "button",
          {
            type: "button",
            class: `pile-box discard-box ${canClickTop ? "is-clickable" : ""}`,
            disabled: !canClickTop,
            title: canClickTop
              ? `Eat top discard ${snap.topDiscard ?? ""} (E)`
              : `Discard (${snap.discardCount} cards)`,
            do: ({ on }) =>
              on("click", () => void send({ type: "act", event: "eat_discard", pickDepth: 1 })),
          },
          [
            lmn("div", { class: "pile-card-wrap" }, [
              snap.topDiscard
                ? createCardEl(snap.topDiscard, "lg", snap.roundCounter, false)
                : lmn("div", { class: "pile-empty" }, "—"),
              snap.discardCount > 0
                ? lmn("span", { class: "pile-count" }, String(snap.discardCount))
                : "",
            ]),
          ],
        ),
      ]);
    }

    centerCore.replaceChildren(
      lmn("div", { class: "center-status-bar" }, [
        isSettled
          ? lmn("div", { class: "settle-strip", "data-ref": "settleStrip" }, [
              lmn(
                "span",
                { class: "settle-msg", "data-ref": "tableBanner" },
                renderCardText(snap.banner || snap.settledReason || "Round settled"),
              ),
              lmn(
                "span",
                {
                  class: `proof-pill ${proofCheck?.verified ? "is-ok" : ""}`,
                  "data-ref": "settledProof",
                },
                proofCheck?.verified ? "SHA-256 VERIFIED ✓" : "Verifying SHA-256...",
              ),
            ])
          : lmn(
              "span",
              { class: "table-banner", "data-ref": "tableBanner" },
              renderCardText(snap.banner),
            ),
      ]),
      lmn("div", { class: "piles-strip" }, [stockBtn, discardEl]),
    );

    // 3. South Compact Interactive Player Hand Pod (Option A keyboard cursor + 1-9/0 toggle)
    const humanSeat =
      snap.seats.find((/** @type {any} */ x) => x.owner === "human") ?? snap.seats[0];
    const isYourTurn =
      snap.activeSeatId === humanSeat.id &&
      (snap.state === "draw_phase" || snap.state === "meld_phase");
    const sortedHand = sortCards(
      snap.humanHand ?? [],
      store.sortMode,
      Boolean(snap.rules.aceHighOnly),
    );
    const selSet = new Set(snap.selectedCards ?? []);
    const discardProbe = probeFor("discard");

    handPod.className = `hand-pod ${isYourTurn ? "is-your-turn" : ""}`;
    handPod.replaceChildren(
      lmn("div", { class: "hand-head" }, [
        lmn("div", { class: "hand-left-cluster" }, [
          lmn("div", { class: "hand-id" }, [
            lmn("strong", {}, "You"),
            lmn("span", { class: "opp-rank" }, `#${humanSeat.rank}`),
            lmn(
              "span",
              { class: "hm-chip is-tot", title: "Match score (Race to 500)" },
              String(humanSeat.totalScore),
            ),
            lmn(
              "span",
              { class: "hm-chip is-pos", title: "Melded points this round" },
              `+${humanSeat.roundMeldPts}`,
            ),
            lmn(
              "span",
              {
                class: `hm-chip ${snap.humanDeadwoodPts > 0 ? "is-neg" : "is-zero"}`,
                title: "Deadwood points in hand",
              },
              `-${snap.humanDeadwoodPts}`,
            ),
            snap.rules.dasarSeri
              ? lmn(
                  "span",
                  {
                    class: `opp-pill ${humanSeat.hasPureSeri ? "is-seri-ok" : "is-seri-wait"}`,
                    "data-ref": "youSeriBadge",
                  },
                  humanSeat.hasPureSeri ? "Seri ✓" : "Need Seri",
                )
              : "",
          ]),
          renderSeatMelds(humanSeat.id, "is-you"),
        ]),
        lmn("div", { class: "hand-metrics" }, [
          isYourTurn && snap.state === "meld_phase" && sortedHand.length > 0
            ? lmn("span", { class: "hand-keys-hint" }, "← → · Space")
            : "",
          snap.eatenMustMeld && snap.eatenCard
            ? lmn("span", { class: "eaten-lock-badge" }, [
                "Must meld ",
                renderCardBadge(snap.eatenCard),
              ])
            : "",
          lmn(
            "button",
            {
              type: "button",
              class: "sort-btn",
              "data-ref": "sortBtn",
              disabled: sortedHand.length < 2,
              do: ({ on }) =>
                on("click", () => {
                  store.sortMode = store.sortMode === "suit" ? "rank" : "suit";
                  persistNow();
                  store.revision += 1;
                }),
            },
            `Sort: ${store.sortMode === "suit" ? "Suit" : "Rank"}`,
          ),
        ]),
      ]),
      (() => {
        const handAvailPx = Math.max(
          200,
          Math.min(isNarrow ? feltW : 900, feltW) - (isNarrow ? 18 : 34),
        );
        const handStep = isSplitFace ? 0.76 : sortedHand.length >= 6 ? 0.68 : 0.76;
        const handSlots = computeDiscreteSlots({
          total: sortedHand.length,
          availPx: handAvailPx,
          cardPx: handCardPx,
          stepFactor: handStep,
          maxSlots: Math.max(sortedHand.length, 20),
          minSlots: 3,
        });
        const maxHandStart = Math.max(0, sortedHand.length - handSlots);
        if (store.handKeyNav && store.handCursor !== lastHandCursor) {
          lastHandCursor = store.handCursor;
          if (store.handCursor < handWinStart) handWinStart = store.handCursor;
          else if (store.handCursor >= handWinStart + handSlots) {
            handWinStart = store.handCursor - handSlots + 1;
          }
        }
        handWinStart = Math.max(0, Math.min(maxHandStart, handWinStart));
        const visibleHand = sortedHand.slice(handWinStart, handWinStart + handSlots);
        const hasPrevHand = handWinStart > 0;
        const hasNextHand = handWinStart + visibleHand.length < sortedHand.length;
        const stepHand = (/** @type {number} */ delta) => {
          const next = Math.max(0, Math.min(maxHandStart, handWinStart + delta));
          if (next === handWinStart) return;
          handWinStart = next;
          store.revision += 1;
        };

        let handSwipeX = 0;
        let handSwipeY = 0;

        return lmn(
          "div",
          {
            class: `rummy-hand-row ${sortedHand.length >= 6 ? "is-fanned" : ""} ${sortedHand.length === 0 ? "is-empty" : ""}`,
            "data-ref": "handRow",
            "data-win-slots": String(handSlots),
            do: ({ on }) => {
              on(
                "wheel",
                (ev) => {
                  if (maxHandStart <= 0) return;
                  const delta = Math.abs(ev.deltaX) > Math.abs(ev.deltaY) ? ev.deltaX : ev.deltaY;
                  if (Math.abs(delta) < 4) return;
                  ev.preventDefault();
                  stepHand(delta > 0 ? 1 : -1);
                },
                { passive: false },
              );
              on(
                "touchstart",
                (ev) => {
                  if (ev.touches.length !== 1) return;
                  handSwipeX = ev.touches[0].clientX;
                  handSwipeY = ev.touches[0].clientY;
                },
                { passive: true },
              );
              on(
                "touchend",
                (ev) => {
                  if (maxHandStart <= 0 || ev.changedTouches.length !== 1) return;
                  const dx = ev.changedTouches[0].clientX - handSwipeX;
                  const dy = ev.changedTouches[0].clientY - handSwipeY;
                  if (Math.abs(dx) >= 28 && Math.abs(dx) > Math.abs(dy) * 1.2) {
                    stepHand(dx < 0 ? 1 : -1);
                  }
                },
                { passive: true },
              );
            },
          },
          sortedHand.length === 0
            ? [
                lmn(
                  "div",
                  { class: "hand-empty" },
                  snap.state === "settled"
                    ? humanSeat.cardCount === 0
                      ? "You closed the round! Press Space for Next Round."
                      : "Round settled. Press Space for Next Round."
                    : "Press Deal Round (Space) or click Stock to begin.",
                ),
              ]
            : [
                hasPrevHand
                  ? renderGhostAnchor({
                      dir: "prev",
                      from1: 1,
                      to1: handWinStart,
                      label: "Slide hand left 1 card",
                      onStep: () => stepHand(-1),
                    })
                  : "",
                ...visibleHand.map((code, vi) => {
                  const idx = handWinStart + vi;
                  const isSelected = selSet.has(code);
                  const isEaten = snap.eatenMustMeld && snap.eatenCard === code;
                  const isHumanMeld = isYourTurn && snap.state === "meld_phase";
                  const clampedCursor = Math.max(
                    0,
                    Math.min(sortedHand.length - 1, store.handCursor),
                  );
                  const isKbFocus = isHumanMeld && store.handKeyNav && idx === clampedCursor;
                  const isNoRediscard =
                    snap.rules.noRediscard &&
                    snap.rediscardBlockedCard === code &&
                    sortedHand.length > 1;
                  const keyLabel = idx < 9 ? String(idx + 1) : idx === 9 ? "0" : String(idx + 1);
                  return lmn(
                    "button",
                    {
                      type: "button",
                      class: [
                        "hand-card-btn",
                        isKbFocus ? "is-kb-focus" : "",
                        isSelected ? "is-selected" : "",
                        isEaten ? "is-eaten-lock" : "",
                      ]
                        .filter(Boolean)
                        .join(" "),
                      "data-hand-card": code,
                      "data-hand-idx": String(idx),
                      style: `--hand-z:${vi + 1}`,
                      "aria-pressed": isSelected ? "true" : "false",
                      title: isEaten
                        ? `${code} — Mandatory: must meld this eaten card first`
                        : isNoRediscard
                          ? `${code} — No Rediscard this turn`
                          : `Click or Space to select ${code}`,
                      do: ({ on }) => {
                        on("click", () => {
                          store.handCursor = idx;
                          store.handKeyNav = false;
                          toggleCardSelection(code);
                        });
                        on("dblclick", () => {
                          if (
                            snap.state === "meld_phase" &&
                            !snap.activeIsAi &&
                            isSelected &&
                            snap.selectedCards.length === 1 &&
                            discardProbe?.passable
                          ) {
                            void send({ type: "act", event: "discard", cards: [code] });
                          }
                        });
                        on("contextmenu", (ev) => {
                          ev.preventDefault();
                          if (snap.state !== "meld_phase" || snap.activeIsAi || !isSelected) return;
                          const selLen = snap.selectedCards?.length ?? 0;
                          if (selLen === 1 && probeFor("discard")?.passable) {
                            void send({ type: "act", event: "discard" });
                          } else if (selLen >= 3 && probeFor("meld")?.passable) {
                            void send({ type: "act", event: "meld" });
                          }
                        });
                      },
                    },
                    [
                      createCardEl(code, "lg", snap.roundCounter, false),
                      isEaten ? lmn("span", { class: "card-tag-eat" }, "EAT") : "",
                      lmn(
                        "span",
                        {
                          class: `hand-key-tag ${isSelected || isKbFocus ? "is-active" : ""} ${idx >= 10 ? "is-extra-idx" : ""}`,
                        },
                        keyLabel,
                      ),
                    ],
                  );
                }),
                hasNextHand
                  ? renderGhostAnchor({
                      dir: "next",
                      from1: handWinStart + visibleHand.length + 1,
                      to1: sortedHand.length,
                      label: "Slide hand right 1 card",
                      onStep: () => stepHand(1),
                    })
                  : "",
              ],
        );
      })(),
    );

    // Full table WAAPI animations on persistent .fx-layer (survives DOM re-renders)
    if (snap.lastAnim && snap.lastAnim.seq !== lastAnimSeq) {
      lastAnimSeq = snap.lastAnim.seq;
      const skipFx = reducedMotionMq.matches || (store.autoPlay && store.autoSpeed === "fast");
      if (!skipFx && typeof HTMLElement.prototype.animate === "function") {
        const anim = snap.lastAnim;
        const feltRect = feltWrap.getBoundingClientRect();
        const stockEl = /** @type {HTMLElement | null} */ (
          centerCore.querySelector("[data-ref='stockPile'] .pile-card-wrap") ??
            centerCore.querySelector("[data-ref='stockPile']")
        );
        const discardTopEl = /** @type {HTMLElement | null} */ (
          centerCore.querySelector("[data-dig-depth='1'] .bj-card") ??
            centerCore.querySelector(".discard-box .bj-card") ??
            centerCore.querySelector("[data-ref='discardPile']")
        );
        const seatAnchor = (/** @type {string} */ sid) =>
          sid === "you"
            ? /** @type {HTMLElement | null} */ (
                handPod.querySelector("[data-ref='handRow']") ?? handPod
              )
            : /** @type {HTMLElement | null} */ (
                oppBand.querySelector(`[data-seat='${sid}'] .opp-card-box`) ??
                  oppBand.querySelector(`[data-seat='${sid}']`)
              );

        /**
         * @param {{
         *   card: string,
         *   fromEl: HTMLElement | null,
         *   toEl: HTMLElement | null,
         *   faceDown?: boolean,
         *   delayMs?: number,
         *   durationMs?: number,
         *   startScale?: number,
         *   endScale?: number,
         *   hideTarget?: HTMLElement | null,
         *   pulseTarget?: HTMLElement | null,
         * }} fx
         */
        const launchFxCard = (fx) => {
          if (!fx.fromEl || !fx.toEl || feltRect.width < 10) return;
          const fr = fx.fromEl.getBoundingClientRect();
          const tr = fx.toEl.getBoundingClientRect();
          if (fr.width < 4 || tr.width < 4) return;

          while (fxLayer.children.length > 18) {
            fxLayer.firstElementChild?.remove();
          }

          const cw = discardCardPx;
          const ch = cw * 1.4;
          const sx = fr.left + fr.width / 2 - feltRect.left - cw / 2;
          const sy = fr.top + fr.height / 2 - feltRect.top - ch / 2;
          const ex = tr.left + tr.width / 2 - feltRect.left - cw / 2;
          const ey = tr.top + tr.height / 2 - feltRect.top - ch / 2;
          const s0 = fx.startScale ?? 0.86;
          const s1 = fx.endScale ?? 1;
          const delayMs = fx.delayMs ?? 0;
          const durationMs = fx.durationMs ?? 240;

          const cardCode = fx.faceDown ? "??" : fx.card || "??";
          const ghost = lmn(
            "div",
            {
              class: "fx-card",
              style: `--cw:${cw.toFixed(1)}px;width:${cw.toFixed(1)}px;`,
            },
            [createCardEl(cardCode, "lg", snap.roundCounter, Boolean(fx.faceDown))],
          );
          fxLayer.appendChild(ghost);

          const hideEl = fx.hideTarget ?? null;
          if (hideEl) hideEl.style.opacity = "0";

          let cleaned = false;
          const cleanup = () => {
            if (cleaned) return;
            cleaned = true;
            ghost.remove();
            if (hideEl?.isConnected) hideEl.style.opacity = "";
            if (fx.pulseTarget?.isConnected) {
              fx.pulseTarget.animate(
                [
                  { transform: "scale(1)" },
                  { transform: "scale(1.06)", offset: 0.45 },
                  { transform: "scale(1)" },
                ],
                { duration: 180, easing: "ease-out" },
              );
            }
          };

          const wa = ghost.animate(
            [
              {
                opacity: 0.25,
                transform: `translate3d(${sx.toFixed(1)}px, ${sy.toFixed(1)}px, 0) scale(${s0}) rotate(-7deg)`,
              },
              {
                opacity: 1,
                offset: 0.16,
                transform: `translate3d(${(sx + (ex - sx) * 0.14).toFixed(1)}px, ${(sy + (ey - sy) * 0.14 - 8).toFixed(1)}px, 0) scale(${((s0 + s1) * 0.52).toFixed(2)}) rotate(-3deg)`,
              },
              {
                opacity: 1,
                transform: `translate3d(${ex.toFixed(1)}px, ${ey.toFixed(1)}px, 0) scale(${s1}) rotate(0deg)`,
              },
            ],
            {
              duration: durationMs,
              delay: delayMs,
              easing: "cubic-bezier(0.22, 0.9, 0.28, 1)",
              fill: "both",
            },
          );
          wa.onfinish = cleanup;
          wa.oncancel = cleanup;
          window.setTimeout(cleanup, durationMs + delayMs + 90);
        };

        if (anim.kind === "deal") {
          let delay = 0;
          for (let round = 0; round < 2; round += 1) {
            for (const seat of snap.seats ?? []) {
              launchFxCard({
                card: "??",
                fromEl: stockEl,
                toEl: seatAnchor(seat.id),
                faceDown: true,
                delayMs: delay,
                durationMs: 210,
                startScale: 0.9,
                endScale: seat.owner === "human" ? 0.95 : 0.62,
              });
              delay += 38;
            }
          }
          launchFxCard({
            card: anim.card,
            fromEl: stockEl,
            toEl: discardTopEl,
            faceDown: false,
            delayMs: delay + 20,
            durationMs: 230,
            hideTarget: discardTopEl,
          });
        } else if (anim.kind === "draw_stock") {
          const isHuman = anim.seatId === "you";
          const humanCard = isHuman
            ? /** @type {HTMLElement | null} */ (
                handPod.querySelector(`[data-hand-card='${anim.card}'] .bj-card`)
              )
            : null;
          const dest = humanCard ?? seatAnchor(anim.seatId);
          launchFxCard({
            card: isHuman ? anim.card : "??",
            fromEl: stockEl,
            toEl: dest,
            faceDown: !isHuman,
            durationMs: 240,
            endScale: isHuman ? 1 : 0.62,
            hideTarget: humanCard,
            pulseTarget: isHuman ? null : dest,
          });
        } else if (anim.kind === "eat_discard") {
          const isHuman = anim.seatId === "you";
          const humanCard = isHuman
            ? /** @type {HTMLElement | null} */ (
                handPod.querySelector(`[data-hand-card='${anim.card}'] .bj-card`)
              )
            : null;
          const dest = humanCard ?? seatAnchor(anim.seatId);
          const copies = Math.min(3, Math.max(1, Number(anim.count || 1)));
          for (let i = 0; i < copies; i += 1) {
            launchFxCard({
              card: i === 0 ? anim.card : "??",
              fromEl: discardTopEl,
              toEl: dest,
              faceDown: i > 0,
              delayMs: i * 35,
              durationMs: 240,
              endScale: isHuman ? 1 : 0.62,
              hideTarget: i === 0 ? humanCard : null,
              pulseTarget: i === 0 && !isHuman ? dest : null,
            });
          }
        } else if (anim.kind === "meld" || anim.kind === "layoff") {
          const fromEl = seatAnchor(anim.seatId);
          const seatMeldsHost =
            anim.seatId === "you"
              ? handPod
              : /** @type {HTMLElement | null} */ (
                  oppBand.querySelector(`[data-seat='${anim.seatId}']`)?.closest(".seat-slot") ??
                    oppBand
                );
          const meldEls = seatMeldsHost
            ? Array.from(seatMeldsHost.querySelectorAll(".meld-group"))
            : [];
          const toMeld =
            /** @type {HTMLElement | null} */ (meldEls[meldEls.length - 1] ?? null) ??
            /** @type {HTMLElement | null} */ (feltWrap.querySelector(".meld-group")) ??
            fromEl;
          const copies = Math.min(3, Math.max(1, Number(anim.count || 1)));
          for (let i = 0; i < copies; i += 1) {
            launchFxCard({
              card: anim.card,
              fromEl,
              toEl: toMeld,
              faceDown: false,
              delayMs: i * 40,
              durationMs: 240,
              startScale: 0.9,
              endScale: 0.56,
              pulseTarget: i === copies - 1 ? toMeld : null,
            });
          }
        } else if (anim.kind === "discard") {
          const fromEl = seatAnchor(anim.seatId);
          launchFxCard({
            card: anim.card,
            fromEl,
            toEl: discardTopEl,
            faceDown: false,
            durationMs: 230,
            startScale: anim.seatId === "you" ? 1 : 0.68,
            endScale: 1,
            hideTarget: discardTopEl,
          });
        }
      }
    }
  }

  function renderControlRail() {
    const snap = store.snapshot;
    if (!snap) return;

    const classicOn = isClassicPreset(snap.activeOverlays);
    const remiOn = isRemiPreset(snap.activeOverlays);
    const digMode = snap.rules.digMode;
    const isHumanTurn = !snap.activeIsAi && !snap.loadError;

    const drawProbe = probeFor("draw_stock");
    const eatProbe = probeFor("eat_discard");
    const meldProbe = probeFor("meld");
    const layoffProbe = probeFor("layoff");
    const discardProbe = probeFor("discard");

    // Race to 500 Leaderboard
    const rankedSeats = [...snap.seats].sort((a, b) => b.totalScore - a.totalScore);
    const raceBlock = lmn("div", { class: "rail-card race-card", "data-ref": "raceLeaderboard" }, [
      lmn("div", { class: "rail-head" }, [
        lmn("span", { class: "sec-label" }, `RACE TO ${TARGET_MATCH_SCORE}`),
        lmn("span", { class: "rail-meta" }, `Round #${snap.roundCounter}`),
      ]),
      lmn(
        "div",
        { class: "race-list" },
        rankedSeats.map((seat) => {
          const pct = Math.max(
            0,
            Math.min(100, Math.round((seat.totalScore / TARGET_MATCH_SCORE) * 100)),
          );
          const isLead = seat.rank === 1 && seat.totalScore > 0;
          return lmn("div", { class: `race-row ${seat.owner === "human" ? "is-you" : ""}` }, [
            lmn("div", { class: "race-top" }, [
              lmn("span", { class: "race-name" }, `#${seat.rank} ${seat.name}`),
              lmn("span", { class: "race-pts" }, [
                lmn("strong", {}, String(seat.totalScore)),
                snap.state === "settled"
                  ? lmn(
                      "span",
                      { class: `race-delta ${seat.roundDelta >= 0 ? "is-pos" : "is-neg"}` },
                      ` (${seat.roundDelta >= 0 ? "+" : ""}${seat.roundDelta})`,
                    )
                  : "",
              ]),
            ]),
            lmn("div", { class: "race-bar" }, [
              lmn("div", {
                class: `race-fill ${isLead ? "is-lead" : ""}`,
                style: `width:${pct}%`,
              }),
            ]),
          ]);
        }),
      ),
    ]);

    // Presets + 3-Way Stack Dig + Individual Rule Chips
    const rulesCard = lmn("div", { class: "rail-card rules-card" }, [
      lmn("div", { class: "rail-head" }, [
        lmn("span", { class: "sec-label" }, "RULEBOOK & STACK DIG"),
        lmn(
          "button",
          {
            type: "button",
            class: "link-btn",
            "data-ref": "toggleRulesBtn",
            do: ({ on }) =>
              on("click", () => {
                store.rulesOpen = !store.rulesOpen;
                store.revision += 1;
              }),
          },
          store.rulesOpen ? "Hide Rules" : `Overlays (${snap.activeOverlays.length})`,
        ),
      ]),
      lmn("div", { class: "preset-row" }, [
        lmn(
          "button",
          {
            type: "button",
            class: `preset-btn ${classicOn ? "is-active" : ""}`,
            "data-preset": "classic",
            do: ({ on }) => on("click", () => void send({ type: "set_overlays", overlays: [] })),
          },
          "Classic",
        ),
        lmn(
          "button",
          {
            type: "button",
            class: `preset-btn ${remiOn ? "is-active" : ""}`,
            "data-preset": "remi",
            do: ({ on }) =>
              on(
                "click",
                () => void send({ type: "set_overlays", overlays: [...REMI_INDONESIA_OVERLAYS] }),
              ),
          },
          "Remi Indonesia",
        ),
      ]),
      lmn("div", { class: "dig-seg-row" }, [
        lmn("span", { class: "dig-seg-lbl" }, "Dig"),
        lmn("div", { class: "seg-group dig-seg-group" }, [
          .../** @type {const} */ (["off", "strict"]).map((mode) =>
            lmn(
              "button",
              {
                type: "button",
                class: `seg-btn ${digMode === mode ? "is-active" : ""}`,
                "data-dig-mode": mode,
                do: ({ on }) =>
                  on("click", () => void send({ type: "set_dig_mode", digMode: mode })),
              },
              mode === "off" ? "Off" : "Strict",
            ),
          ),
        ]),
      ]),
      store.rulesOpen
        ? lmn(
            "div",
            { class: "overlay-chips" },
            OVERLAY_CATALOG.filter((o) => o.id !== "stack-dig").map((ov) => {
              const on = snap.activeOverlays.includes(ov.id);
              return lmn(
                "button",
                {
                  type: "button",
                  class: `ov-chip ${on ? "is-on" : ""} ${ov.kind === "guard" ? "is-guard" : ""}`,
                  "data-overlay": ov.id,
                  title: ov.summary,
                  do: ({ on: listen }) =>
                    listen("click", () => void send({ type: "toggle_overlay", overlayId: ov.id })),
                },
                ov.short,
              );
            }),
          )
        : "",
    ]);

    // Fixed-Height Coach / Gate Error Box
    const hint = store.showHints ? computePlayerHint(snap) : null;
    const selCount = snap.selectedCards?.length ?? 0;
    let gateError = "";
    let gateErrorCode = "";
    if (snap.loadError) {
      gateErrorCode = String(snap.loadError.code ?? "E_LOAD");
      gateError = humanizeGateError(gateErrorCode, snap.loadError.msg ?? []);
    } else if (
      snap.state === "meld_phase" &&
      isHumanTurn &&
      selCount >= 3 &&
      !meldProbe?.passable
    ) {
      const err = meldProbe?.errors?.[0];
      if (err) {
        gateErrorCode = String(err.code ?? "");
        gateError = humanizeGateError(gateErrorCode, err.msg ?? []);
      }
    } else if (
      snap.state === "meld_phase" &&
      isHumanTurn &&
      selCount === 1 &&
      layoffProbe?.errors?.[0]?.code === "E_RUN_CROSS_BAND"
    ) {
      const err = layoffProbe.errors[0];
      gateErrorCode = String(err.code ?? "");
      gateError = humanizeGateError(gateErrorCode, err.msg ?? []);
    } else if (
      snap.state === "meld_phase" &&
      isHumanTurn &&
      selCount === 1 &&
      !discardProbe?.passable
    ) {
      const err = discardProbe?.errors?.[0];
      if (err) {
        gateErrorCode = String(err.code ?? "");
        gateError = humanizeGateError(gateErrorCode, err.msg ?? []);
      }
    } else if (
      snap.state === "draw_phase" &&
      isHumanTurn &&
      !eatProbe?.passable &&
      (snap.rules.wajibTurun || snap.rules.noMiddlePick)
    ) {
      const err = primaryEatError(eatProbe?.errors);
      if (err) {
        gateErrorCode = String(err.code ?? "");
        gateError = humanizeGateError(gateErrorCode, err.msg ?? []);
      }
    }

    const coachBox = lmn(
      "div",
      {
        class: `coach-box ${gateError ? "is-err" : ""}`,
        "data-ref": "coachBox",
        ...(gateErrorCode ? { "data-err-code": gateErrorCode } : {}),
      },
      [
        gateError
          ? lmn("div", { class: "coach-err" }, [
              lmn("span", {}, gateError),
              snap.loadError
                ? lmn(
                    "button",
                    {
                      type: "button",
                      class: "coach-act-btn",
                      do: ({ on }) =>
                        on(
                          "click",
                          () =>
                            void send({
                              type: "set_overlays",
                              overlays: snap.activeOverlays.filter(
                                (/** @type {string} */ x) => x !== "bad-kind-override",
                              ),
                            }),
                        ),
                    },
                    "Fix Canon",
                  )
                : "",
            ])
          : hint
            ? lmn("div", { class: "coach-hint" }, [
                lmn("div", { class: "coach-hint-txt" }, [
                  lmn("span", { class: "hint-tag" }, ["HINT: ", ...renderCardText(hint.label)]),
                  lmn("span", { class: "hint-why" }, hint.reason),
                ]),
                lmn(
                  "button",
                  {
                    type: "button",
                    class: "coach-act-btn",
                    "data-ref": "applyHintBtn",
                    do: ({ on }) =>
                      on("click", () => {
                        if (hint.event === "draw_stock") {
                          void send({ type: "act", event: "draw_stock" });
                        } else if (hint.event === "eat_discard") {
                          void send({
                            type: "act",
                            event: "eat_discard",
                            pickDepth: hint.pickDepth,
                          });
                        } else {
                          void send({
                            type: "act",
                            event: hint.event,
                            cards: hint.cards,
                            targetMeldId: hint.targetMeldId,
                          });
                        }
                      }),
                  },
                  "Do",
                ),
              ])
            : lmn(
                "div",
                { class: "coach-idle" },
                snap.activeIsAi
                  ? `AI seat (${snap.seats.find((/** @type {any} */ x) => x.id === snap.activeSeatId)?.name ?? "AI"}) acting under scoped FoW...`
                  : snap.state === "ready"
                    ? "Classic Straight Rummy or Remi Indonesia · SHA-256 commit-reveal."
                    : snap.state === "settled"
                      ? "Round complete. Deal next round for a fresh 52-card shuffle."
                      : "Select cards in your hand to Meld, Lay Off, or Throw.",
              ),
      ],
    );

    // Action CTA Grid (strictly gated by OP_PROBE)
    /** @type {HTMLElement[]} */
    const ctaButtons = [];
    if (snap.state === "ready" || snap.state === "settled") {
      ctaButtons.push(
        lmn(
          "button",
          {
            type: "button",
            class: "cta-btn is-primary is-span-2",
            "data-action": "deal",
            disabled: Boolean(snap.loadError) || store.busy,
            do: ({ on }) => on("click", () => void send({ type: "deal" })),
          },
          [
            lmn(
              "span",
              {},
              snap.matchWinnerId
                ? "NEW MATCH"
                : snap.state === "settled"
                  ? "NEXT ROUND"
                  : "DEAL ROUND",
            ),
            lmn("kbd", {}, "Space"),
          ],
        ),
      );
    } else if (snap.state === "draw_phase") {
      ctaButtons.push(
        lmn(
          "button",
          {
            type: "button",
            class: "cta-btn is-primary",
            "data-action": "draw_stock",
            disabled: !isHumanTurn || !drawProbe?.passable,
            do: ({ on }) => on("click", () => void send({ type: "act", event: "draw_stock" })),
          },
          [lmn("span", {}, "DRAW"), lmn("kbd", {}, "D")],
        ),
        lmn(
          "button",
          {
            type: "button",
            class: "cta-btn is-accent",
            "data-action": "eat_discard",
            disabled: !isHumanTurn || !eatProbe?.passable,
            title: primaryEatError(eatProbe?.errors)?.msg?.[0] ?? "Eat or dig from Discard",
            do: ({ on }) =>
              on(
                "click",
                () =>
                  void send({
                    type: "act",
                    event: "eat_discard",
                    pickDepth: Math.max(1, Number(snap.selectedPickDepth ?? 1)),
                  }),
              ),
          },
          [
            lmn(
              "span",
              { class: "cta-card-lbl" },
              (() => {
                const d = Math.max(
                  1,
                  Math.min(Math.max(1, snap.discardCount), Number(snap.selectedPickDepth ?? 1)),
                );
                const target =
                  snap.discardPile?.[snap.discardPile.length - d] ?? snap.topDiscard ?? "";
                if (!target) return ["EAT"];
                return [d > 1 ? `DIG ${d} ` : "EAT ", renderCardBadge(target)];
              })(),
            ),
            lmn("kbd", {}, "E"),
          ],
        ),
      );
    } else {
      ctaButtons.push(
        lmn(
          "button",
          {
            type: "button",
            class: "cta-btn is-primary",
            "data-action": "meld",
            disabled: !isHumanTurn || !meldProbe?.passable,
            title: meldProbe?.errors?.[0]?.msg?.[0] ?? "Lay down selected Set or Run",
            do: ({ on }) => on("click", () => void send({ type: "act", event: "meld" })),
          },
          [lmn("span", {}, "MELD"), lmn("kbd", {}, "M")],
        ),
        lmn(
          "button",
          {
            type: "button",
            class: "cta-btn is-accent",
            "data-action": "layoff",
            disabled: !isHumanTurn || !layoffProbe?.passable,
            title: layoffProbe?.errors?.[0]?.msg?.[0] ?? "Lay off 1 card onto an open meld",
            do: ({ on }) => on("click", () => void send({ type: "act", event: "layoff" })),
          },
          [lmn("span", {}, "LAY OFF"), lmn("kbd", {}, "L")],
        ),
        lmn(
          "button",
          {
            type: "button",
            class: "cta-btn is-warn",
            "data-action": "discard",
            disabled: !isHumanTurn || !discardProbe?.passable,
            title: discardProbe?.errors?.[0]?.msg?.[0] ?? "Discard 1 selected card to end turn",
            do: ({ on }) => on("click", () => void send({ type: "act", event: "discard" })),
          },
          [lmn("span", {}, "THROW"), lmn("kbd", {}, "T")],
        ),
        lmn(
          "button",
          {
            type: "button",
            class: "cta-btn",
            "data-action": "clear_sel",
            disabled: !isHumanTurn || selCount === 0,
            do: ({ on }) =>
              on("click", () => void send({ type: "select", cards: [], targetMeldId: "" })),
          },
          [lmn("span", {}, "CLEAR"), lmn("kbd", {}, "Esc")],
        ),
      );
    }

    const proofCheck = snap.commitSha256 ? store.proofStatus[snap.commitSha256] : null;
    const proofLabel = !snap.commitSha256
      ? "READY"
      : snap.state === "settled"
        ? proofCheck?.verified
          ? `VERIFIED ${snap.commitSha256.slice(0, 6)}`
          : "VERIFYING..."
        : `SEALED ${snap.commitSha256.slice(0, 6)}`;

    railBody.replaceChildren(
      rulesCard,
      raceBlock,
      coachBox,
      lmn("div", { class: "cta-grid", "data-ref": "ctaGrid" }, ctaButtons),
    );
    autoBtn.className = `foot-btn ${store.autoPlay ? "is-on" : ""}`;
    autoBtnLbl.textContent = store.autoPlay ? "■ Stop" : "▶ Auto";
    autoSpeedBtn.className = `foot-btn foot-speed-btn ${store.autoSpeed === "fast" ? "is-on" : ""}`;
    autoSpeedBtn.textContent = store.autoSpeed === "fast" ? "Fast" : "1×";
    railFootProof.replaceChildren(
      lmn(
        "button",
        {
          type: "button",
          class: `proof-btn ${proofCheck?.verified ? "is-ok" : ""}`,
          "data-ref": "proofBtn",
          title: "Inspect SHA-256 Commit-Reveal & 3-Way FoW",
          do: ({ on }) =>
            on("click", () => {
              store.deckOpen = false;
              store.scenariosOpen = false;
              store.techSpecId = store.techSpecId === "feat:proof" ? null : "feat:proof";
              store.revision += 1;
            }),
        },
        proofLabel,
      ),
    );
  }

  function renderEngineWorkbench() {
    const snap = store.snapshot;
    if (!snap || store.uiMode !== "engine") return;

    engineMobTabs.replaceChildren(
      .../** @type {const} */ ([
        ["table", "Rules & Probe"],
        ["graph", "FSA Map"],
        ["inspector", "Wire / JSONL"],
      ]).map(([id, label]) =>
        lmn(
          "button",
          {
            type: "button",
            class: `seg-btn ${store.mobileEngineTab === id ? "is-active" : ""}`,
            do: ({ on }) =>
              on("click", () => {
                store.mobileEngineTab = id;
                store.revision += 1;
                if (id === "graph") requestAnimationFrame(() => graphVisRef?.fit?.());
              }),
          },
          label,
        ),
      ),
    );

    engineGrid.dataset.mobTab = store.mobileEngineTab;

    // Left pane: OP_PROBE Live Gate Matrix + OP_CHECK tag runner
    engLeft.replaceChildren(
      lmn("div", { class: "eng-pane-head" }, [
        lmn("strong", {}, `State: ${snap.state}`),
        lmn("span", { class: "rail-meta" }, `sha=${(snap.fingerprint || "err").slice(0, 8)}`),
      ]),
      lmn("div", { class: "eng-scroll" }, [
        lmn("div", { class: "sec-label" }, "LIVE OP_PROBE EDGES"),
        lmn(
          "div",
          { class: "probe-list" },
          (snap.probeEdges ?? []).map((/** @type {any} */ edge) =>
            lmn(
              "div",
              {
                class: `probe-row ${edge.passable ? "is-pass" : "is-block"}`,
                do: ({ on }) =>
                  on("click", () => {
                    store.techSpecId = `edge:${edge.id}`;
                    store.revision += 1;
                  }),
              },
              [
                lmn("div", { class: "probe-top" }, [
                  lmn("strong", {}, edge.on),
                  lmn("span", { class: "probe-badge" }, edge.passable ? "PASS" : "BLOCKED"),
                ]),
                lmn("div", { class: "probe-sub" }, `${edge.id} → ${edge.to}`),
                edge.errors?.length > 0
                  ? lmn(
                      "div",
                      { class: "probe-err" },
                      edge.errors
                        .map((/** @type {any} */ e) => `${e.code}: ${(e.msg ?? []).join(" ")}`)
                        .join(" · "),
                    )
                  : "",
              ],
            ),
          ),
        ),
        lmn("div", { class: "sec-label", style: "margin-top:12px" }, "OP_CHECK TAG FILTERS"),
        lmn("div", { class: "check-btn-row" }, [
          ...["draw", "meld", "discard", "all"].map((tag) =>
            lmn(
              "button",
              {
                type: "button",
                class: "tb-btn",
                do: ({ on }) =>
                  on(
                    "click",
                    () =>
                      void send({
                        type: "check_tags",
                        filters: tag === "all" ? [] : [`scope=${tag}`],
                      }),
                  ),
              },
              tag,
            ),
          ),
        ]),
        snap.lastCheck
          ? lmn("pre", { class: "check-out" }, JSON.stringify(snap.lastCheck.envelope, null, 2))
          : "",
      ]),
    );

    // Center pane: Interactive FSA Graph
    engGraphHead.replaceChildren(
      lmn("strong", {}, "Rummy FSA & Rule Topology"),
      lmn("div", { class: "graph-ctrls" }, [
        lmn("div", { class: "seg-group" }, [
          lmn(
            "button",
            {
              type: "button",
              class: `seg-btn ${store.graphLayer === "fsa" ? "is-active" : ""}`,
              do: ({ on }) =>
                on("click", () => {
                  store.graphLayer = "fsa";
                  persistNow();
                  store.revision += 1;
                }),
            },
            "FSA",
          ),
          lmn(
            "button",
            {
              type: "button",
              class: `seg-btn ${store.graphLayer === "all" ? "is-active" : ""}`,
              do: ({ on }) =>
                on("click", () => {
                  store.graphLayer = "all";
                  persistNow();
                  store.revision += 1;
                }),
            },
            "All",
          ),
        ]),
        lmn("div", { class: "seg-group" }, [
          lmn(
            "button",
            {
              type: "button",
              class: `seg-btn ${store.graphDir === "TB" ? "is-active" : ""}`,
              do: ({ on }) =>
                on("click", () => {
                  store.graphDir = "TB";
                  persistNow();
                  store.revision += 1;
                }),
            },
            "TB",
          ),
          lmn(
            "button",
            {
              type: "button",
              class: `seg-btn ${store.graphDir === "LR" ? "is-active" : ""}`,
              do: ({ on }) =>
                on("click", () => {
                  store.graphDir = "LR";
                  persistNow();
                  store.revision += 1;
                }),
            },
            "LR",
          ),
        ]),
        lmn(
          "button",
          {
            type: "button",
            class: "tb-btn",
            do: ({ on }) => on("click", () => graphVisRef?.fit?.()),
          },
          "Fit",
        ),
      ]),
    );

    const graphSig = `${snap.fingerprint}|${snap.state}|${store.graphLayer}|${store.graphDir}|${store.inspectedNodeKey ?? ""}|${JSON.stringify(
      (snap.probeEdges ?? []).map((/** @type {any} */ p) => `${p.id}:${p.passable}`),
    )}`;
    if (graphSig !== lastGraphSig) {
      lastGraphSig = graphSig;
      const meta = parseCanonMeta(snap.rawCanon || "");
      const layout = buildRummyLayout(
        meta,
        snap.state,
        snap.probeEdges ?? [],
        store.graphLayer,
        store.graphDir,
        store.inspectedNodeKey,
      );
      if (!graphVisRef) {
        graphVisRef = graph(layout, {
          direction: store.graphDir,
          ariaLabel: "Rummy FSA and Rule Topology",
          nodeTemplate: () => lmn("div", { "data-davis": "node" }),
          patchNode: patchGraphNode,
        });
        engGraphHost.replaceChildren(graphVisRef);
        requestAnimationFrame(() => graphVisRef?.fit?.());
      } else {
        graphVisRef.data = layout;
      }
    }

    // Right pane: Wire Trace / Active JSONL / History
    engRight.replaceChildren(
      lmn("div", { class: "eng-pane-head" }, [
        lmn("div", { class: "seg-group" }, [
          .../** @type {const} */ ([
            ["trace", `Trace (${store.traces.length})`],
            ["canon", `JSONL (${snap.canonLines?.length ?? 0})`],
            ["history", `History (${snap.history?.length ?? 0})`],
          ]).map(([id, label]) =>
            lmn(
              "button",
              {
                type: "button",
                class: `seg-btn ${store.inspectorTab === id ? "is-active" : ""}`,
                "data-insp-tab": id,
                do: ({ on }) =>
                  on("click", () => {
                    store.inspectorTab = id;
                    persistNow();
                    store.revision += 1;
                  }),
              },
              label,
            ),
          ),
        ]),
        store.inspectorTab === "trace"
          ? lmn(
              "button",
              {
                type: "button",
                class: "tb-btn",
                do: ({ on }) => on("click", () => void send({ type: "clear_traces" })),
              },
              "Clear",
            )
          : "",
      ]),
      lmn("div", { class: "eng-scroll" }, [
        store.inspectorTab === "trace"
          ? lmn(
              "div",
              { class: "trace-list" },
              [...store.traces].reverse().map((tr) =>
                lmn("details", { class: `trace-item ${tr.ok ? "is-ok" : "is-err"}` }, [
                  lmn("summary", { class: "trace-sum" }, [
                    lmn("span", { class: "tr-op" }, tr.opName),
                    lmn("span", { class: "tr-txt" }, tr.summary),
                    lmn("span", { class: "tr-ms" }, `${tr.durationMs}ms`),
                  ]),
                  lmn("div", { class: "trace-body" }, [
                    tr.resumes.length > 0
                      ? lmn(
                          "div",
                          { class: "tr-resumes" },
                          tr.resumes.map((/** @type {any} */ r) =>
                            lmn(
                              "div",
                              { class: `tr-hop ${r.ok ? "is-ok" : "is-err"}` },
                              `${r.op} (${r.durationMs}ms)`,
                            ),
                          ),
                        )
                      : "",
                    lmn(
                      "pre",
                      { class: "tr-json" },
                      highlightJson(JSON.stringify(tr.output, null, 2)),
                    ),
                  ]),
                ]),
              ),
            )
          : store.inspectorTab === "canon"
            ? lmn(
                "div",
                { class: "canon-lines" },
                (snap.canonLines ?? []).map((/** @type {any} */ ln) =>
                  lmn(
                    "div",
                    {
                      class: `canon-line ${ln.override ? "is-override" : ""} ${store.highlightLine === ln.composedLine ? "is-hi" : ""}`,
                      "data-line": String(ln.composedLine),
                    },
                    [
                      lmn("span", { class: "ln-coord" }, `${ln.file}:${ln.fileLine}`),
                      lmn("code", { class: "ln-code" }, highlightJson(ln.text)),
                    ],
                  ),
                ),
              )
            : lmn(
                "div",
                { class: "hist-list" },
                (snap.history ?? []).length === 0
                  ? [lmn("div", { class: "melds-empty" }, "No settled rounds yet.")]
                  : snap.history.map((/** @type {any} */ h) =>
                      lmn("div", { class: "hist-row" }, [
                        lmn("strong", {}, `R#${h.round}`),
                        lmn("span", { class: "hist-sum" }, h.summary),
                        lmn(
                          "span",
                          { class: `hist-delta ${h.youDelta >= 0 ? "is-pos" : "is-neg"}` },
                          `${h.youDelta >= 0 ? "+" : ""}${h.youDelta}`,
                        ),
                      ]),
                    ),
              ),
      ]),
    );
  }

  function renderPopovers() {
    const snap = store.snapshot;
    deckPopover.hidden = true;
    scenariosPopover.hidden = true;

    techPopover.hidden = !store.techSpecId || !snap;
    if (store.techSpecId && snap) {
      const recordMap = new Map(snap.recordEntries ?? []);
      const meta = parseCanonMeta(snap.rawCanon || "");
      const spec = resolveTechSpec(store.techSpecId, { recordMap, meta });
      techPopover.replaceChildren(
        lmn("div", { class: "pop-head" }, [
          lmn("strong", {}, spec.title),
          lmn(
            "button",
            {
              type: "button",
              class: "pop-close",
              "aria-label": "Close spec",
              do: ({ on }) => on("click", closePopovers),
            },
            "×",
          ),
        ]),
        lmn("p", { class: "tech-p" }, spec.does),
        lmn("div", { class: "tech-kv" }, [
          lmn("span", {}, "Wiring: "),
          lmn("code", {}, spec.wiring),
        ]),
        lmn("div", { class: "tech-kv" }, [
          lmn("span", {}, "Limits: "),
          lmn("span", {}, spec.limits),
        ]),
        spec.rules.length > 0
          ? lmn(
              "div",
              { class: "tech-links" },
              spec.rules.map((/** @type {any} */ r) =>
                lmn(
                  "button",
                  {
                    type: "button",
                    class: "link-btn",
                    do: ({ on }) =>
                      on("click", () => {
                        store.uiMode = "engine";
                        store.inspectorTab = "canon";
                        store.highlightLine = r.composedLine;
                        store.techSpecId = null;
                        store.revision += 1;
                      }),
                  },
                  `${r.id} (${r.coord}) ${r.overrideNote}`,
                ),
              ),
            )
          : "",
      );
    }
  }

  op.bind(() => {
    void store.revision;
    playStage.hidden = store.uiMode !== "play";
    engineStage.hidden = store.uiMode !== "engine";
    renderHeader();
    if (store.bootError) {
      centerCore.replaceChildren(lmn("div", { class: "boot-err" }, `Error: ${store.bootError}`));
      return;
    }
    if (!store.ready || !store.snapshot) return;
    renderFelt();
    renderControlRail();
    renderEngineWorkbench();
    renderPopovers();
  });

  // Boot Worker
  try {
    const initPayload = await rpc({
      type: "init",
      seatCount: persisted?.seatCount ?? 4,
      activeOverlays: persisted?.activeOverlays ?? [...REMI_INDONESIA_OVERLAYS],
      savedScores: persisted?.savedScores ?? {},
      roundCounter: persisted?.roundCounter ?? 0,
    });
    applyWorkerPayload(initPayload);
  } catch (err) {
    store.bootError = err instanceof Error ? err.message : String(err);
    store.revision += 1;
  }
}

void boot();
