// @ts-check
import { topology } from "lmnop/davis/da/topology";
import { graph } from "lmnop/davis/vis/graph";
import { lay } from "lmnop/layar";
import { lmn } from "lmnop/lmn";
import { op } from "lmnop/op";
import {
  applyDeckAttrs,
  clearDeckPrefs,
  createVersoFace,
  loadDeckPrefs,
  renderCardText,
  renderStaticMiniCard,
  saveDeckPrefs,
  syncCardRow,
} from "../../kit/cards.js";
import { brandMark, renderHeaderMenuBody } from "../../kit/chrome.js";
import { highlightJson } from "../../kit/highlight.js";
import {
  CHIP_VALUES_CENTS,
  formatCents,
  OVERLAY_CATALOG,
  parseCanonMeta,
  pickBasicStrategy,
  scoreHand,
  verifyHandProof,
} from "./engine.js";
import {
  CASINO_SCENARIOS,
  clearPersistedState,
  loadPersistedState,
  resolveTechSpec,
  savePersistedState,
} from "./guide.js";
import { computePublicOdds, computeStrategyHint } from "./odds.js";

/** @param {string} outcome */
function outcomeClass(outcome) {
  if (outcome === "win" || outcome === "blackjack") return "is-win";
  if (outcome === "push") return "is-push";
  if (outcome === "surrender") return "is-warn";
  return "is-lose";
}

/** @param {string} outcome */
function outcomeLabel(outcome) {
  if (outcome === "blackjack") return "BLACKJACK 3:2";
  if (outcome === "dealer_bj") return "DEALER BJ";
  if (outcome === "surrender") return "FOLD";
  return outcome.toUpperCase();
}

const PLAY_ACTION_META =
  /** @type {Record<string, { label: string, key: string, full: string }>} */ ({
    deal: { label: "DEAL", key: "Space", full: "Deal Hand" },
    new_hand: { label: "NEW", key: "Space", full: "New Hand" },
    hit: { label: "HIT", key: "H", full: "Hit (Draw 1 Card)" },
    stand: { label: "STAY", key: "S", full: "Stay (End Turn)" },
    double: { label: "2X", key: "D", full: "Double Down (2X Wager + 1 Card)" },
    split: { label: "SPLIT", key: "P", full: "Split Equal Pair" },
    surrender: { label: "FOLD", key: "F", full: "Fold (Late Surrender · 50% Refund)" },
    buy_insurance: { label: "INSURE", key: "Y", full: "Buy Insurance (2:1)" },
    decline_insurance: { label: "PASS", key: "N", full: "Decline Insurance" },
  });

/** Crisp inline SVG action icon. @param {string} eventName @param {number} [px] */
function actionIcon(eventName, px = 15) {
  const props = {
    viewBox: "0 0 20 20",
    width: px,
    height: px,
    fill: "none",
    stroke: "currentColor",
    "stroke-width": 2,
    "stroke-linecap": "round",
    "stroke-linejoin": "round",
    "aria-hidden": "true",
  };
  switch (eventName) {
    case "hit":
      return lmn("svg", props, [lmn("path", { d: "M10 4v12M4 10h12" })]);
    case "stand":
      return lmn("svg", props, [lmn("path", { d: "M4 10h12M6 6h8M6 14h8" })]);
    case "double":
      return lmn("svg", props, [lmn("path", { d: "M5 13l5-5 5 5M5 8l5-5 5 5" })]);
    case "split":
      return lmn("svg", props, [
        lmn("path", { d: "M10 17v-5M10 12L5 5M10 12l5-7M5 9V5h4M15 9V5h-4" }),
      ]);
    case "surrender":
      return lmn("svg", props, [lmn("path", { d: "M5 17V3h10l-2.5 4L15 11H5" })]);
    case "buy_insurance":
      return lmn("svg", props, [
        lmn("path", { d: "M10 3l6 2.5V10c0 3.6-2.5 6.4-6 7.5-3.5-1.1-6-3.9-6-7.5V5.5L10 3z" }),
      ]);
    case "decline_insurance":
      return lmn("svg", props, [lmn("path", { d: "M4 10h12M11 5l5 5-5 5" })]);
    case "win":
      return lmn("svg", props, [lmn("path", { d: "M4 10.5l4 4 8-8.5" })]);
    case "lose":
      return lmn("svg", props, [lmn("path", { d: "M5 5l10 10M15 5L5 15" })]);
    case "idle":
      return lmn("svg", props, [
        lmn("circle", { cx: 10, cy: 10, r: 6.5 }),
        lmn("path", { d: "M10 6.5V10l2.5 1.5" }),
      ]);
    default:
      return lmn("svg", props, [
        lmn("polygon", { points: "6,4 16,10 6,16", fill: "currentColor", stroke: "none" }),
      ]);
  }
}

/**
 * Semantic bottom-bar status indicator:
 * - "urgent": pulsing beacon dot (Your Turn / Insurance decision)
 * - "active": rotating spinner (AI Thinking / Dealer Drawing)
 * - "hit"|"stand"|"double"|"split"|"surrender"|"win"|"lose"|"idle": matching crisp SVG icon
 * @param {string} kind
 */
function renderStatusIndicator(kind) {
  if (kind === "urgent") {
    return lmn("span", { class: "st-beacon", "aria-hidden": "true" });
  }
  if (kind === "active") {
    return lmn("span", { class: "st-spin", "aria-hidden": "true" });
  }
  return lmn("span", { class: `st-ico is-${kind}`, "aria-hidden": "true" }, [actionIcon(kind, 12)]);
}

/** @param {string} lastAction */
function inferActionKind(lastAction) {
  const low = lastAction.toLowerCase();
  if (low.includes("bust")) return "lose";
  if (low.startsWith("hit")) return "hit";
  if (low.startsWith("stand")) return "stand";
  if (low.startsWith("double")) return "double";
  if (low.startsWith("split")) return "split";
  if (low.startsWith("fold")) return "surrender";
  if (low.includes("natural") || low.includes("win")) return "win";
  if (low.includes("insured")) return "buy_insurance";
  return "idle";
}

/**
 * @param {ReturnType<typeof parseCanonMeta>} meta
 * @param {string} currentState
 * @param {Array<{ id: string, on: string, passable: boolean, waived: string[] }>} probeEdges
 * @param {"fsa" | "all"} layerMode
 * @param {"TB" | "LR"} direction
 * @param {string | null} inspectedKey
 */
function buildBjLayout(meta, currentState, probeEdges, layerMode, direction, inspectedKey) {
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
      class: ["bj-gnode", `kind-${kind}`, extraCls, inspectedKey === key ? "is-inspected" : ""]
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
        class: ["bj-gedge", edgeStatus].filter(Boolean).join(" "),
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
      class: ["bj-gedge", edgeStatus].filter(Boolean).join(" "),
    });
    edges.push({
      id: `${eKey}|to|${toKey}`,
      from: eKey,
      to: toKey,
      label: "to",
      arrow: "forward",
      class: ["bj-gedge", edgeStatus].filter(Boolean).join(" "),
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
          class: "bj-gedge is-gate",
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
  el.className = node.class ?? "bj-gnode";
  el.dataset.nodeId = String(node.attrs?.["data-node-id"] ?? "");
  el.dataset.kind = String(node.attrs?.["data-kind"] ?? "state");
  el.title = "Click to inspect rule wiring & JSONL line";
  const sub = String(node.attrs?.["data-sub"] ?? node.attrs?.["data-kind"] ?? "");
  el.replaceChildren(
    lmn("span", { class: "bj-gnode-label" }, node.label ?? node.id),
    sub ? lmn("span", { class: "bj-gnode-sub" }, sub) : "",
  );
}

async function boot() {
  const root = document.getElementById("app");
  if (!root) return;

  const persisted = loadPersistedState();
  const deckPrefs = loadDeckPrefs("bj_deck_prefs_v1");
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
  const mobileMq = window.matchMedia("(max-width: 960px)");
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
    menuOpen: false,
    rulesOpen: false,
    scenariosOpen: false,
    uiMode: persisted?.uiMode ?? /** @type {"play" | "engine"} */ ("play"),
    mobileEngineTab: /** @type {"deal" | "graph" | "inspector"} */ ("deal"),
    showHints: persisted?.showHints ?? true,
    autoPlaying: false,
    autoSpeed: /** @type {"1x" | "fast"} */ ("1x"),
    abi: 0,
    version: "",
    wasmBytes: 0,
    snapshot: /** @type {any} */ (null),
    traces: /** @type {import("./engine.js").TraceEntry[]} */ ([]),
    proofStatus: /** @type {{ verified: boolean, recomputed: string, commit: string } | null} */ (
      null
    ),
    graphLayer: persisted?.graphLayer ?? /** @type {"fsa" | "all"} */ ("fsa"),
    graphDir: persisted?.graphDir ?? /** @type {"TB" | "LR"} */ ("TB"),
    inspectorTab: persisted?.inspectorTab ?? /** @type {"trace" | "canon" | "history"} */ ("trace"),
    scenarioId: persisted?.scenarioId ?? "",
    highlightedLine: 0,
    techSpecId: /** @type {string | null} */ (null),
    techAnchor: /** @type {{ x: number, y: number } | null} */ (null),
    revision: 0,
  });

  const pacing = () =>
    store.autoPlaying && store.autoSpeed === "fast"
      ? { staggerMs: 22, dealPauseMs: 110, turnMs: 110, dealerMs: 120, settlePauseMs: 240 }
      : reducedMotionMq.matches
        ? { staggerMs: 45, dealPauseMs: 360, turnMs: 420, dealerMs: 460, settlePauseMs: 1100 }
        : { staggerMs: 95, dealPauseMs: 440, turnMs: 520, dealerMs: 560, settlePauseMs: 1400 };

  /** @type {Map<string, any>} */
  let recordMap = new Map();
  /** @type {import("lmnop/davis/vis/graph").VisGraphElement | null} */
  let graphVisRef = null;
  /** @type {ReturnType<typeof setTimeout> | null} */
  let stepTimer = null;
  let lastAnimatedHand = 0;

  /** @type {Map<"deal" | "graph" | "inspector", { el: HTMLElement, host: HTMLElement | null }>} */
  const paneSlots = new Map();

  /**
   * Persistent Seat Pod DOM Cache -> keeps pods mounted in place across turns so cards NEVER flash or replay!
   * @type {Map<string, {
   *   pod: HTMLElement,
   *   nameEl: HTMLElement,
   *   roleEl: HTMLElement,
   *   ratioEl: HTMLElement,
   *   bankEl: HTMLElement,
   *   handsWrap: HTMLElement,
   *   handSlots: Array<{ wrap: HTMLElement, cardRow: HTMLElement, meta: HTMLElement }>,
   *   chipsRow: HTMLElement,
   *   footStatus: HTMLElement,
   *   footNet: HTMLElement,
   * }>}
   */
  const seatPodCache = new Map();
  let mountedSeatSignature = "";

  /** @param {string} seatId */
  function getOrCreateSeatPod(seatId) {
    let cached = seatPodCache.get(seatId);
    if (cached) return cached;

    const isHumanPod = seatId === "you";
    const nameEl = lmn("strong", {}, "");
    const roleEl = lmn("span", { class: "role-tag is-ai", hidden: true }, "");
    const ratioEl = lmn(
      "span",
      {
        class: "ratio-pill",
        ...(isHumanPod ? { "data-ref": "sessionRatio" } : {}),
        hidden: !isHumanPod,
        title: "Your session Win · Push · Loss record (win rate excludes pushes)",
      },
      "",
    );
    const bankEl = lmn(
      "span",
      {
        class: "mono-xs seat-bank",
        "data-seat-bank": seatId,
        ...(isHumanPod ? { "data-ref": "playBankroll" } : {}),
      },
      "",
    );
    const handsWrap = lmn("div", { class: "seat-hands" });
    const chipsRow = lmn("div", { class: "pod-chips-row", hidden: !isHumanPod });
    const footStatus = lmn("span", { class: "seat-status" });
    const footNet = lmn("span", { class: "seat-net-slot" });

    const pod = lmn("div", { class: "seat-pod", "data-seat-id": seatId }, [
      lmn("div", { class: "seat-head" }, [
        lmn("div", { class: "seat-id" }, [nameEl, roleEl, ratioEl]),
        bankEl,
      ]),
      handsWrap,
      chipsRow,
      lmn("div", { class: "seat-foot" }, [footStatus, footNet]),
    ]);

    /** @type {Array<{ wrap: HTMLElement, cardRow: HTMLElement, meta: HTMLElement }>} */
    const handSlots = [0, 1].map(() => {
      const cardRow = lmn("div", { class: "play-card-row" });
      const meta = lmn("div", { class: "seat-meta" });
      const wrap = lmn("div", { class: "seat-hand" }, [cardRow, meta]);
      return { wrap, cardRow, meta };
    });

    cached = {
      pod,
      nameEl,
      roleEl,
      ratioEl,
      bankEl,
      handsWrap,
      handSlots,
      chipsRow,
      footStatus,
      footNet,
    };
    seatPodCache.set(seatId, cached);
    return cached;
  }

  let reqSeq = 0;
  /** @type {Map<number, { resolve: (v: any) => void, reject: (e: Error) => void }>} */
  const pendingRpc = new Map();
  const worker = new Worker(new URL("./dealer.worker.js", import.meta.url), { type: "module" });

  worker.onmessage = (ev) => {
    const msg = ev.data ?? {};
    const entry = pendingRpc.get(Number(msg.reqId));
    if (!entry) return;
    pendingRpc.delete(Number(msg.reqId));
    if (msg.ok) entry.resolve(msg.payload);
    else entry.reject(new Error(String(msg.payload ?? "Worker error")));
  };
  worker.onerror = (ev) => {
    store.bootError = ev.message || "Dealer worker crashed";
    store.autoPlaying = false;
    store.revision += 1;
  };

  /** @param {Record<string, unknown>} msg */
  function rpc(msg) {
    return new Promise((resolve, reject) => {
      reqSeq += 1;
      pendingRpc.set(reqSeq, { resolve, reject });
      worker.postMessage({ ...msg, reqId: reqSeq });
    });
  }

  function clearStepTimer() {
    if (stepTimer !== null) {
      clearTimeout(stepTimer);
      stepTimer = null;
    }
  }

  function stopAutoPlay() {
    if (!store.autoPlaying) return;
    store.autoPlaying = false;
    clearStepTimer();
    store.revision += 1;
  }

  function scheduleNextBeat() {
    clearStepTimer();
    const snap = store.snapshot;
    if (!snap || snap.loadError) {
      if (store.autoPlaying) stopAutoPlay();
      return;
    }

    const p = pacing();
    const justDealt = snap.handCounter > lastAnimatedHand && snap.dealerCards.length > 0;
    const extraDealWait = justDealt ? (snap.seats.length + 1) * 2 * p.staggerMs + p.dealPauseMs : 0;
    if (justDealt) lastAnimatedHand = snap.handCounter;

    if (snap.state === "dealer_turn") {
      stepTimer = setTimeout(
        () => {
          stepTimer = null;
          void dispatch({ type: "step_dealer" });
        },
        Math.max(p.dealerMs, extraDealWait),
      );
      return;
    }

    if (snap.activeIsAi) {
      stepTimer = setTimeout(
        () => {
          stepTimer = null;
          void dispatch({ type: "step_ai" });
        },
        Math.max(p.turnMs, extraDealWait),
      );
      return;
    }

    if (!store.autoPlaying) return;

    if (snap.state === "betting") {
      if (snap.bankrollCents < snap.betCents) {
        stopAutoPlay();
        return;
      }
      stepTimer = setTimeout(() => {
        stepTimer = null;
        void dispatch({ type: "deal" });
      }, p.turnMs);
    } else if (snap.state === "settled") {
      if (snap.bankrollCents < snap.betCents) {
        stopAutoPlay();
        return;
      }
      stepTimer = setTimeout(() => {
        stepTimer = null;
        void dispatch({ type: "deal" });
      }, p.settlePauseMs);
    } else if (snap.state === "insurance_offer" || snap.state === "player_turn") {
      const move = pickBasicStrategy(snap, "basic");
      if (!move) {
        stopAutoPlay();
        return;
      }
      stepTimer = setTimeout(
        () => {
          stepTimer = null;
          void dispatch({ type: "act", event: move });
        },
        Math.max(p.turnMs, extraDealWait),
      );
    }
  }

  function persistNow() {
    const snap = store.snapshot;
    savePersistedState({
      bankrollCents: snap ? snap.bankrollCents : persisted?.bankrollCents,
      betCents: snap ? snap.betCents : persisted?.betCents,
      activeOverlays: snap ? snap.activeOverlays : (persisted?.activeOverlays ?? []),
      tableMode: snap ? snap.tableMode : (persisted?.tableMode ?? "three"),
      stats: snap ? snap.stats : persisted?.stats,
      showHints: store.showHints,
      uiMode: store.uiMode,
      theme: store.theme === "light" ? "light" : "dark",
      cardSize: store.cardSize,
      cardVerso: store.cardVerso,
      graphLayer: store.graphLayer,
      graphDir: store.graphDir,
      inspectorTab: store.inspectorTab,
      coachOpen: false,
      scenarioId: store.scenarioId,
    });
    saveDeckPrefs("bj_deck_prefs_v1", {
      themeMode: store.theme,
      cardStock: store.cardStock,
      cardFace: store.cardFace,
      deckColors: store.deckColors,
    });
  }

  /** @param {{ meta: any, snapshot: any, traces: any[] }} res */
  async function applyWorkerState(res) {
    if (res.meta) {
      store.abi = res.meta.abi;
      store.version = res.meta.version;
      store.wasmBytes = res.meta.wasmBytes;
    }
    store.snapshot = res.snapshot;
    store.traces = res.traces ?? [];
    recordMap = new Map(res.snapshot?.recordEntries ?? []);

    const snap = res.snapshot;
    if (snap?.proof && snap.commitSha256) {
      /** @type {string[]} */
      const observed = [
        ...snap.dealerCards.filter((/** @type {string} */ c) => c !== "??"),
        ...snap.playerHands.flatMap((/** @type {{ cards: string[] }} */ h) => h.cards),
      ];
      const check = await verifyHandProof(snap.proof, snap.commitSha256, observed);
      store.proofStatus = {
        verified: check.verified,
        recomputed: check.recomputed,
        commit: snap.commitSha256,
      };
    } else {
      store.proofStatus = null;
    }

    persistNow();
    store.revision += 1;
    scheduleNextBeat();
  }

  /** @param {Record<string, unknown>} msg */
  async function dispatch(msg) {
    if (store.busy) return;
    clearStepTimer();
    store.busy = true;
    try {
      const res = await rpc(msg);
      await applyWorkerState(res);
    } catch (err) {
      store.bootError = err instanceof Error ? err.message : String(err);
      store.autoPlaying = false;
      store.revision += 1;
    } finally {
      store.busy = false;
    }
  }

  function toggleAutoPlay() {
    if (store.autoPlaying) {
      stopAutoPlay();
      return;
    }
    const snap = store.snapshot;
    if (!snap || snap.loadError) return;
    store.autoPlaying = true;
    store.revision += 1;
    if (snap.state === "betting" || snap.state === "settled") {
      if (snap.bankrollCents >= snap.betCents) void dispatch({ type: "deal" });
      else stopAutoPlay();
    } else {
      scheduleNextBeat();
    }
  }

  /** @param {"play" | "engine"} mode */
  function setUiMode(mode) {
    store.uiMode = mode;
    persistNow();
    store.revision += 1;
    if (mode === "engine") requestAnimationFrame(() => graphVisRef?.fit());
  }

  /** @param {string} specId @param {Element} anchorEl */
  function openTech(specId, anchorEl) {
    store.menuOpen = false;
    store.rulesOpen = false;
    store.scenariosOpen = false;
    if (store.techSpecId === specId) {
      store.techSpecId = null;
      store.techAnchor = null;
      store.revision += 1;
      return;
    }
    const r = anchorEl.getBoundingClientRect();
    const x = Math.max(10, Math.min(window.innerWidth - 340, r.left));
    const y = r.bottom + 232 < window.innerHeight ? r.bottom + 6 : Math.max(48, r.top - 226);
    store.techSpecId = specId;
    store.techAnchor = { x, y };
    store.revision += 1;
  }

  function closePopovers() {
    let changed = false;
    if (store.techSpecId) {
      store.techSpecId = null;
      store.techAnchor = null;
      changed = true;
    }
    if (store.menuOpen) {
      store.menuOpen = false;
      store.rulesOpen = false;
      store.scenariosOpen = false;
      changed = true;
    }
    if (changed) store.revision += 1;
  }

  colorSchemeMq.addEventListener("change", () => {
    if (store.theme === "system") {
      applyDeckAttrs({
        themeMode: store.theme,
        cardStock: store.cardStock,
        cardFace: store.cardFace,
        cardVerso: store.cardVerso,
        deckColors: store.deckColors,
      });
    }
  });

  /** @param {string} specId @param {string} [title] */
  function helpBtn(specId, title = "Inspect rule wiring & JSONL line") {
    return lmn(
      "button",
      {
        type: "button",
        class: "help-dot",
        "data-tech-id": specId,
        "aria-label": title,
        title,
        do: ({ el, on }) =>
          on("click", (ev) => {
            ev.stopPropagation();
            openTech(specId, el);
          }),
      },
      "?",
    );
  }

  /** @param {number} composedLine */
  function jumpToCanonLine(composedLine) {
    store.uiMode = "engine";
    store.mobileEngineTab = "inspector";
    store.inspectorTab = "canon";
    store.highlightedLine = composedLine;
    store.techSpecId = null;
    store.techAnchor = null;
    persistNow();
    store.revision += 1;
    requestAnimationFrame(() => {
      graphVisRef?.fit();
      document
        .querySelector(`[data-canon-line='${composedLine}']`)
        ?.scrollIntoView({ block: "center", behavior: "smooth" });
    });
  }

  const ACTION_LABEL = /** @type {Record<string, string>} */ ({
    deal: "Deal Hand",
    hit: "Hit",
    stand: "Stand",
    double: "Double",
    split: "Split",
    surrender: "Surrender",
    buy_insurance: "Insurance",
    decline_insurance: "No Insurance",
    new_hand: "New Hand",
  });

  // =========================================================================
  // VIEW A: 4-Edge Symmetric Compass Felt (Boxed Dealer + 3 Seats + Fixed Shoe)
  // =========================================================================
  const shoeCountEl = lmn("span", { class: "shoe-count", "data-ref": "shoeCount" }, "52");
  const playShoeEl = lmn(
    "div",
    {
      class: "felt-shoe",
      "data-ref": "feltShoe",
      title: "Committed 52-card SHA-256 shoe inside dealer.worker.js",
    },
    [
      lmn("div", { class: "shoe-stack", "data-ref": "shoeStack" }, [
        createVersoFace(),
        shoeCountEl,
      ]),
      lmn("span", { class: "shoe-lbl" }, "SHOE"),
    ],
  );

  // Boxed Dealer Pod (uniform frosted chrome & dimensions matching player pods)
  const playDealerCardsEl = lmn("div", { class: "play-card-row" });
  const playDealerMetaEl = lmn("div", { class: "seat-meta" });
  const playDealerStatusEl = lmn("span", { class: "seat-status" });
  const playDealerRuleEl = lmn("span", { class: "mono-xs muted" }, "S17");
  const playDealerPod = lmn(
    "div",
    { class: "seat-pod is-dealer", "data-ref": "playDealer", "data-seat-id": "dealer" },
    [
      lmn("div", { class: "seat-head" }, [
        lmn("div", { class: "seat-id" }, [
          lmn("strong", {}, "Dealer"),
          lmn("span", { class: "role-tag is-house" }, "HOUSE"),
        ]),
        helpBtn("feat:fow", "Inspect Worker-isolated hole card & deck commitment"),
      ]),
      lmn("div", { class: "seat-hands" }, [
        lmn("div", { class: "seat-hand" }, [playDealerCardsEl, playDealerMetaEl]),
      ]),
      lmn("div", { class: "seat-foot" }, [playDealerStatusEl, playDealerRuleEl]),
    ],
  );

  const playFeltRulesBtn = lmn(
    "button",
    {
      type: "button",
      class: "felt-rules-pill",
      "data-ref": "feltRulesBtn",
      title: "Click to customize House Rules overlays",
      do: ({ on }) =>
        on("click", (ev) => {
          ev.stopPropagation();
          store.techSpecId = null;
          store.menuOpen = true;
          store.rulesOpen = true;
          store.scenariosOpen = false;
          store.revision += 1;
        }),
    },
    "S17 · 3:2 · Double Any 2 · Insurance 2:1 · Late Surrender",
  );
  const playBanner = lmn("div", { class: "play-banner", "data-ref": "playBanner" });
  const playSeatsRow = lmn("div", { class: "play-seats", "data-ref": "playSeats" });

  const playOddsHintBar = lmn("div", { class: "odds-hint-bar", "data-ref": "oddsHintBar" });
  const playDockCenter = lmn("div", { class: "dock-center", "data-ref": "playActions" });
  const playDockRight = lmn("div", { class: "dock-right" });

  const playFelt = lmn(
    "div",
    { class: "casino-felt std52-felt is-three", "data-ref": "casinoFelt" },
    [
      lmn("div", { class: "felt-north" }, [playDealerPod, playShoeEl]),
      lmn("div", { class: "felt-center" }, [playFeltRulesBtn, playBanner]),
      playSeatsRow,
    ],
  );
  const playDock = lmn("aside", { class: "play-dock", "data-ref": "playDock" }, [
    playOddsHintBar,
    playDockCenter,
    playDockRight,
  ]);

  const playStage = lmn(
    "section",
    { class: "play-stage std52-stage", "data-ref": "playStage", "data-card-size": initialSize },
    [playFelt, playDock],
  );

  // =========================================================================
  // VIEW B: 3-Pane Engine Workbench (Responsive Tab Host on <= 960px)
  // =========================================================================
  /** @type {import("lmnop/layar").PaneMount} */
  const mountTablePane = (ctx) => {
    const stateBadge = lmn("span", { class: "state-pill", "data-ref": "currentState" }, "betting");
    const statusBox = lmn("div", { class: "banner-slot", "data-ref": "statusSlot" });
    const bankrollEl = lmn("strong", { class: "mono-val", "data-ref": "bankrollVal" }, "$1,000.00");
    const wagerEl = lmn("strong", { class: "mono-val", "data-ref": "wagerVal" }, "$25.00");
    const chipBar = lmn("div", { class: "chip-row" });
    const dealerZone = lmn("div", { class: "hand-zone", "data-ref": "dealerZone" });
    const playerZone = lmn("div", { class: "player-hands", "data-ref": "playerZone" });
    const actionZone = lmn("div", { class: "action-grid", "data-ref": "actionZone" });
    const proofBox = lmn("div", { class: "proof-card", "data-ref": "proofBox" });
    const checkBox = lmn("div", { class: "check-out", "data-ref": "checkOut" });

    ctx.bind(() => {
      void store.revision;
      const snap = store.snapshot;
      if (!snap) return;

      stateBadge.textContent = snap.state;
      stateBadge.className = `state-pill is-${snap.state === "settled" ? "ok" : snap.loadError ? "fault" : "active"}`;
      bankrollEl.textContent = formatCents(snap.bankrollCents);
      wagerEl.textContent = formatCents(snap.betCents);

      if (store.bootError) {
        statusBox.replaceChildren(lmn("div", { class: "banner is-err" }, store.bootError));
      } else if (snap.loadError) {
        statusBox.replaceChildren(
          lmn("div", { class: "banner is-err", "data-ref": "loadErrorBanner" }, [
            lmn("strong", {}, `${snap.loadError.code ?? "E_LOAD"}: `),
            String(snap.loadError.msg?.[0] ?? "Invalid overlay"),
          ]),
        );
      } else if (snap.banner) {
        statusBox.replaceChildren(
          lmn("div", { class: "banner is-info", "data-ref": "tableBanner" }, snap.banner),
        );
      } else {
        statusBox.replaceChildren();
      }

      const canEditBet = snap.state === "betting" || snap.state === "settled";
      chipBar.replaceChildren(
        ...CHIP_VALUES_CENTS.map((val) =>
          lmn(
            "button",
            {
              type: "button",
              class: `btn btn-sm ${snap.betCents === val ? "is-active" : ""}`,
              disabled: !canEditBet,
              "data-chip-cents": String(val),
              do: ({ on }) => on("click", () => dispatch({ type: "set_bet", betCents: val })),
            },
            `$${val / 100}`,
          ),
        ),
        snap.bankrollCents < 1000
          ? lmn(
              "button",
              {
                type: "button",
                class: "btn btn-sm btn-primary",
                do: ({ on }) => on("click", () => dispatch({ type: "rebuy" })),
              },
              "Rebuy $1k",
            )
          : "",
      );

      const dLabel =
        snap.dealerCards.length === 0
          ? "Dealer"
          : snap.dealerRevealed
            ? `Dealer · ${snap.dealerSoft ? "Soft " : ""}${snap.dealerTotal}`
            : `Dealer · Up ${snap.dealerTotal} + Hole Sealed`;
      dealerZone.replaceChildren(
        lmn("div", { class: "hand-head" }, [
          lmn("span", { class: "sec-label" }, dLabel),
          helpBtn("feat:fow", "Inspect Web Worker Fog of War"),
        ]),
        lmn(
          "div",
          { class: "card-row" },
          snap.dealerCards.length > 0
            ? snap.dealerCards.map((/** @type {string} */ c) => renderStaticMiniCard(c))
            : [lmn("span", { class: "muted mono-xs" }, "Awaiting Deal")],
        ),
      );

      playerZone.replaceChildren(
        ...(snap.playerHands.length > 0
          ? snap.playerHands.map((/** @type {any} */ h, /** @type {number} */ idx) => {
              const sc = scoreHand(h.cards);
              const isActive = snap.state === "player_turn" && idx === snap.activeHandIdx;
              const tag = h.outcome
                ? outcomeLabel(h.outcome)
                : isActive
                  ? h.owner === "ai"
                    ? "AI TURN"
                    : "YOUR TURN"
                  : h.stood
                    ? "STOOD"
                    : "QUEUED";
              return lmn("div", { class: `hand-zone ${isActive ? "is-active-hand" : ""}` }, [
                lmn("div", { class: "hand-head" }, [
                  lmn(
                    "span",
                    { class: "sec-label" },
                    `${h.seatName} · ${sc.soft ? "Soft " : ""}${sc.total} (${formatCents(h.wagerCents)})`,
                  ),
                  lmn(
                    "span",
                    {
                      class: `chip is-${h.outcome === "win" || h.outcome === "blackjack" ? "passable" : h.outcome === "bust" || h.outcome === "lose" || h.outcome === "dealer_bj" ? "blocked" : "active"}`,
                    },
                    tag,
                  ),
                ]),
                lmn(
                  "div",
                  { class: "card-row" },
                  h.cards.map((/** @type {string} */ c) => renderStaticMiniCard(c)),
                ),
              ]);
            })
          : [
              lmn("div", { class: "hand-zone" }, [
                lmn("div", { class: "hand-head" }, [lmn("span", { class: "sec-label" }, "Seats")]),
                lmn("div", { class: "card-row" }, [
                  lmn("span", { class: "muted mono-xs" }, "Click Deal Hand to start"),
                ]),
              ]),
            ]),
      );

      if (snap.loadError) {
        actionZone.replaceChildren(
          lmn("p", { class: "muted" }, "Table locked fail-closed on OP_LOAD."),
        );
      } else if (snap.activeIsAi) {
        const activeSeat = snap.playerHands[snap.activeHandIdx]?.seatName ?? "AI";
        actionZone.replaceChildren(
          lmn("p", { class: "muted mono-xs" }, `${activeSeat} is deciding via OP_PROBE...`),
        );
      } else if (snap.state === "dealer_turn") {
        actionZone.replaceChildren(
          lmn("p", { class: "muted mono-xs" }, "Dealer drawing 1-by-1 via dealer_step..."),
        );
      } else {
        actionZone.replaceChildren(
          ...snap.probeEdges.map((/** @type {any} */ edge) => {
            const err = edge.errors[0];
            return lmn(
              "div",
              { class: `act-item ${edge.passable ? "is-passable" : "is-blocked"}` },
              [
                lmn(
                  "button",
                  {
                    type: "button",
                    class: `btn act-btn ${edge.passable ? "btn-primary" : ""}`,
                    disabled: !edge.passable,
                    "data-action-event": edge.on,
                    title: err ? `${err.code}: ${err.msg?.[0] ?? ""}` : edge.desc,
                    do: ({ on }) =>
                      on("click", () => {
                        stopAutoPlay();
                        void dispatch(
                          edge.on === "deal" ? { type: "deal" } : { type: "act", event: edge.on },
                        );
                      }),
                  },
                  ACTION_LABEL[edge.on] ?? edge.on,
                ),
                helpBtn(`edge:${edge.id}`, `Inspect ${edge.on} rule & gates`),
                !edge.passable && err
                  ? lmn("div", { class: "act-err" }, `${err.code}: ${err.msg?.[0] ?? ""}`)
                  : "",
              ],
            );
          }),
        );
      }

      if (store.proofStatus) {
        proofBox.className = `proof-card ${store.proofStatus.verified ? "is-ok" : "is-err"}`;
        proofBox.replaceChildren(
          lmn("div", { class: "sec-head" }, [
            lmn("span", { class: "lbl-row sec-label" }, [
              "Provably Fair Proof",
              helpBtn("feat:proof"),
            ]),
            lmn(
              "span",
              {
                class: `chip ${store.proofStatus.verified ? "is-passable" : "is-blocked"}`,
                "data-ref": "proofBadge",
              },
              store.proofStatus.verified ? "SHA-256 VERIFIED ✓" : "MISMATCH ✕",
            ),
          ]),
          lmn(
            "div",
            { class: "mono-xs proof-hash" },
            `commit: ${store.proofStatus.commit.slice(0, 24)}...`,
          ),
          lmn(
            "div",
            { class: "mono-xs proof-hash" },
            `verify: ${store.proofStatus.recomputed.slice(0, 24)}...`,
          ),
          lmn(
            "div",
            { class: "mono-xs muted" },
            `seed=${snap.proof.seed.slice(0, 16)} · dealt=${snap.proof.cardsDealt} cards`,
          ),
        );
      } else if (snap.commitSha256) {
        proofBox.className = "proof-card is-sealed";
        proofBox.replaceChildren(
          lmn("div", { class: "sec-head" }, [
            lmn("span", { class: "lbl-row sec-label" }, [
              "Deck Commitment (Sealed)",
              helpBtn("feat:proof"),
            ]),
            lmn("span", { class: "chip is-active", "data-ref": "proofBadge" }, "COMMITTED"),
          ]),
          lmn(
            "div",
            { class: "mono-xs proof-hash" },
            `sha256: ${snap.commitSha256.slice(0, 32)}...`,
          ),
        );
      } else {
        proofBox.className = "proof-card";
        proofBox.replaceChildren(
          lmn("div", { class: "sec-head" }, [
            lmn("span", { class: "lbl-row sec-label" }, [
              "Provably Fair SHA-256",
              helpBtn("feat:proof"),
            ]),
            lmn("span", { class: "muted mono-xs" }, "per hand"),
          ]),
          lmn(
            "div",
            { class: "muted mono-xs" },
            "Deal a hand to commit SHA-256(seed:deck) before cards appear.",
          ),
        );
      }

      if (snap.lastCheck) {
        const env = snap.lastCheck.envelope;
        const ok = Boolean(env?.data);
        const passed = Array.isArray(env?.data?.passed) ? env.data.passed : [];
        /** @type {Array<Record<string, any>>} */
        const errs = Array.isArray(env?.errors) ? env.errors : [];
        checkBox.replaceChildren(
          lmn(
            "div",
            { class: `check-card ${ok ? "is-ok" : "is-err"}`, "data-ref": "checkResult" },
            [
              lmn(
                "div",
                { class: "check-head" },
                `OP_CHECK (${snap.lastCheck.filters.join(", ")}): ${ok ? "PASS" : "FAIL"}`,
              ),
              ok
                ? lmn("div", { class: "mono-xs" }, `passed=[${passed.join(", ")}]`)
                : lmn(
                    "div",
                    { class: "mono-xs" },
                    errs.map((e) => `${e.code}: ${e.msg?.[0] ?? ""}`).join(" | "),
                  ),
            ],
          ),
        );
      } else {
        checkBox.replaceChildren();
      }
    });

    const el = lmn("div", { class: "pane-body" }, [
      lmn("div", { class: "sec-head" }, [lmn("h2", {}, "Table Inspector"), stateBadge]),
      statusBox,
      lmn("div", { class: "card" }, [
        lmn("div", { class: "bank-row" }, [
          lmn("div", {}, [lmn("div", { class: "sec-label" }, "Your Bankroll"), bankrollEl]),
          lmn("div", {}, [
            lmn("div", { class: "lbl-row sec-label" }, ["Wager", helpBtn("feat:wager")]),
            wagerEl,
          ]),
        ]),
        chipBar,
      ]),
      lmn("div", { class: "felt-table" }, [dealerZone, playerZone]),
      lmn("div", { class: "sec-head" }, [
        lmn("h2", {}, "Actions (OP_PROBE)"),
        lmn("div", { class: "btn-row" }, [
          helpBtn("feat:bot", "Inspect AI tablemates & Auto-Play"),
          lmn(
            "button",
            {
              type: "button",
              class: "btn btn-sm btn-accent",
              "data-ref": "botHandBtn",
              do: ({ on }) =>
                on("click", () => {
                  stopAutoPlay();
                  void dispatch({ type: "play_bot" });
                }),
            },
            "Fast Bot Hand",
          ),
        ]),
      ]),
      actionZone,
      proofBox,
      lmn("details", { class: "card-details" }, [
        lmn("summary", { class: "card-summary" }, [
          lmn("span", { class: "lbl-row sec-label" }, [
            lmn("span", { class: "card-caret" }, "▸"),
            "Standalone Audit (OP_CHECK)",
          ]),
          lmn("span", { class: "muted mono-xs" }, "tags"),
        ]),
        lmn("div", { class: "card-details-body" }, [
          lmn("div", { class: "btn-row" }, [
            lmn(
              "button",
              {
                type: "button",
                class: "btn btn-sm",
                do: ({ on }) =>
                  on("click", () => dispatch({ type: "check_tags", filters: ["scope=wager"] })),
              },
              "scope=wager",
            ),
            lmn(
              "button",
              {
                type: "button",
                class: "btn btn-sm",
                do: ({ on }) =>
                  on("click", () => dispatch({ type: "check_tags", filters: ["scope=player"] })),
              },
              "scope=player",
            ),
            lmn(
              "button",
              {
                type: "button",
                class: "btn btn-sm",
                do: ({ on }) =>
                  on("click", () => dispatch({ type: "check_tags", filters: ["@kind=gate"] })),
              },
              "@kind=gate",
            ),
          ]),
          checkBox,
        ]),
      ]),
    ]);
    paneSlots.set("deal", { el, host: null });
    return el;
  };

  /** @type {import("lmnop/layar").PaneMount} */
  const mountGraphPane = (ctx) => {
    const hostEl = lmn("div", {
      class: "graph-host",
      "data-ref": "graphHost",
      do: ({ on }) =>
        on("click", (ev) => {
          const nodeEl = ev.target instanceof Element ? ev.target.closest(".bj-gnode") : null;
          if (nodeEl instanceof HTMLElement) {
            ev.stopPropagation();
            const nid = nodeEl.dataset.nodeId ?? "";
            const nkind = nodeEl.dataset.kind ?? "state";
            if (nid) openTech(`node:${nkind}:${nid}`, nodeEl);
          }
        }),
    });
    const summaryEl = lmn("span", { class: "muted mono-xs" }, "");
    let fittedOnce = false;

    const btnFsa = lmn(
      "button",
      {
        type: "button",
        class: "btn btn-sm",
        do: ({ on }) =>
          on("click", () => {
            store.graphLayer = "fsa";
            fittedOnce = false;
            persistNow();
            store.revision += 1;
          }),
      },
      "FSA",
    );
    const btnAll = lmn(
      "button",
      {
        type: "button",
        class: "btn btn-sm",
        do: ({ on }) =>
          on("click", () => {
            store.graphLayer = "all";
            fittedOnce = false;
            persistNow();
            store.revision += 1;
          }),
      },
      "FSA + Gates",
    );
    const btnDir = lmn(
      "button",
      {
        type: "button",
        class: "btn btn-sm",
        "data-ref": "graphDirBtn",
        do: ({ on }) =>
          on("click", () => {
            store.graphDir = store.graphDir === "TB" ? "LR" : "TB";
            fittedOnce = false;
            persistNow();
            store.revision += 1;
          }),
      },
      "TB",
    );
    const btnFit = lmn(
      "button",
      {
        type: "button",
        class: "btn btn-sm",
        do: ({ on }) => on("click", () => graphVisRef?.fit()),
      },
      "Fit",
    );

    ctx.bind(() => {
      void store.revision;
      btnFsa.classList.toggle("is-active", store.graphLayer === "fsa");
      btnAll.classList.toggle("is-active", store.graphLayer === "all");
      btnDir.textContent = store.graphDir;
      const snap = store.snapshot;
      if (!snap?.rawCanon) return;
      const meta = parseCanonMeta(snap.rawCanon);
      const inspectedKey = store.techSpecId?.startsWith("node:") ? store.techSpecId.slice(5) : null;
      const layout = buildBjLayout(
        meta,
        snap.state,
        snap.probeEdges,
        store.graphLayer,
        store.graphDir,
        inspectedKey,
      );
      summaryEl.textContent = `${layout.nodes.length} nodes · ${layout.edges.length} edges`;
      if (!graphVisRef) {
        graphVisRef = graph(layout, {
          direction: store.graphDir,
          ariaLabel: "Blackjack FSA and Table Rule Topology",
          nodeTemplate: () => lmn("div", { "data-davis": "node" }),
          patchNode: patchGraphNode,
          signal: ctx.signal,
        });
        hostEl.replaceChildren(graphVisRef);
      } else {
        graphVisRef.data = layout;
      }
      if (!fittedOnce && store.uiMode === "engine") {
        fittedOnce = true;
        requestAnimationFrame(() => graphVisRef?.fit());
      }
    });

    const el = lmn("div", { class: "pane-fill" }, [
      lmn("div", { class: "pane-toolbar" }, [
        lmn("span", { class: "sec-label" }, "Blackjack FSA (click node to inspect)"),
        lmn("div", { class: "btn-row" }, [summaryEl, btnFsa, btnAll, btnDir, btnFit]),
      ]),
      hostEl,
      lmn("div", { class: "legend-bar" }, [
        lmn("span", { class: "leg is-current" }, "Current"),
        lmn("span", { class: "leg is-passable" }, "✓ Passable"),
        lmn("span", { class: "leg is-blocked" }, "✕ Blocked (gate)"),
      ]),
    ]);
    paneSlots.set("graph", { el, host: null });
    return el;
  };

  /** @type {import("lmnop/layar").PaneMount} */
  const mountInspectorPane = (ctx) => {
    const overlayGrid = lmn("div", { class: "overlay-grid", "data-ref": "overlayGrid" });
    const shaStrip = lmn("div", { class: "sha-strip", "data-ref": "shaStrip" });
    const tabContent = lmn("div", { class: "inspector-scroll", "data-ref": "inspectorScroll" });

    const tabTrace = lmn(
      "button",
      {
        type: "button",
        class: "btn btn-sm",
        do: ({ on }) =>
          on("click", () => {
            store.inspectorTab = "trace";
            persistNow();
          }),
      },
      "Wire Trace",
    );
    const tabCanon = lmn(
      "button",
      {
        type: "button",
        class: "btn btn-sm",
        do: ({ on }) =>
          on("click", () => {
            store.inspectorTab = "canon";
            persistNow();
          }),
      },
      "Active JSONL",
    );
    const tabHist = lmn(
      "button",
      {
        type: "button",
        class: "btn btn-sm",
        do: ({ on }) =>
          on("click", () => {
            store.inspectorTab = "history";
            persistNow();
          }),
      },
      "Hand History",
    );

    ctx.bind(() => {
      void store.revision;
      const snap = store.snapshot;
      tabTrace.classList.toggle("is-active", store.inspectorTab === "trace");
      tabCanon.classList.toggle("is-active", store.inspectorTab === "canon");
      tabHist.classList.toggle("is-active", store.inspectorTab === "history");
      if (!snap) return;

      const shaChanged = Boolean(
        snap.baselineSha && snap.fingerprint && snap.fingerprint !== snap.baselineSha,
      );
      if (snap.loadError) {
        shaStrip.className = "sha-strip is-err";
        shaStrip.replaceChildren(
          lmn("span", {}, "Canon SHA: invalid (OP_LOAD rejected)"),
          helpBtn("feat:sha"),
        );
      } else if (shaChanged) {
        shaStrip.className = "sha-strip is-changed";
        shaStrip.replaceChildren(
          lmn(
            "span",
            {},
            `House SHA changed: ${snap.baselineSha.slice(0, 8)} -> ${snap.fingerprint.slice(0, 8)}`,
          ),
          helpBtn("feat:sha"),
        );
      } else {
        shaStrip.className = "sha-strip";
        shaStrip.replaceChildren(
          lmn(
            "span",
            {},
            `House SHA: ${snap.fingerprint ? snap.fingerprint.slice(0, 8) : "..."} (Vegas S17)`,
          ),
          helpBtn("feat:sha"),
        );
      }

      overlayGrid.replaceChildren(
        ...OVERLAY_CATALOG.map((ov) => {
          const active = snap.activeOverlays.includes(ov.id);
          return lmn("div", { class: `ov-wrap is-${ov.kind} ${active ? "is-on" : ""}` }, [
            lmn(
              "button",
              {
                type: "button",
                class: `ov-chip is-${ov.kind} ${active ? "is-on" : ""}`,
                "data-overlay-id": ov.id,
                "aria-pressed": String(active),
                title: ov.summary,
                do: ({ on }) =>
                  on("click", () => {
                    stopAutoPlay();
                    void dispatch({ type: "toggle_overlay", overlayId: ov.id });
                  }),
              },
              [
                lmn("span", { class: "ov-label" }, ov.label),
                lmn("span", { class: "ov-sub" }, ov.summary),
              ],
            ),
            helpBtn(`overlay:${ov.id}`, `Inspect ${ov.label}`),
          ]);
        }),
      );

      if (store.inspectorTab === "trace") {
        const latest = [...store.traces].reverse().slice(0, 30);
        tabContent.replaceChildren(
          ...latest.map((t) =>
            lmn(
              "details",
              { class: `trace-row ${t.ok ? "is-ok" : "is-err"}`, "data-trace-op": t.opName },
              [
                lmn("summary", {}, [
                  lmn("span", { class: "trace-seq" }, `#${t.seq}`),
                  lmn("span", { class: "trace-op" }, t.opName),
                  lmn("span", { class: "trace-sum" }, t.summary),
                  t.resumes.length > 0
                    ? lmn("span", { class: "trace-hops" }, `${t.resumes.length} ops`)
                    : "",
                  lmn("span", { class: "trace-ms" }, `${t.durationMs}ms`),
                ]),
                t.resumes.length > 0
                  ? lmn(
                      "div",
                      { class: "trace-hops-list" },
                      t.resumes.map((h) =>
                        lmn(
                          "span",
                          { class: `hop-pill ${h.ok ? "is-ok" : "is-err"}` },
                          `${h.id} (${h.op})`,
                        ),
                      ),
                    )
                  : "",
                lmn(
                  "pre",
                  { class: "trace-json" },
                  highlightJson(
                    JSON.stringify({ in: t.input, resumes: t.resumes, out: t.output }, null, 2),
                  ),
                ),
              ],
            ),
          ),
        );
      } else if (store.inspectorTab === "canon") {
        tabContent.replaceChildren(
          lmn(
            "div",
            { class: "canon-lines", "data-ref": "canonLines" },
            snap.canonLines.map((/** @type {any} */ ln) => {
              const isHi = store.highlightedLine === ln.composedLine;
              const shortFile = String(ln.file).replace(/\.jsonl$/, "");
              return lmn(
                "div",
                {
                  class: `canon-line ${isHi ? "is-highlight" : ""} ${ln.override ? "is-override" : ""}`,
                  "data-canon-line": String(ln.composedLine),
                },
                [
                  lmn("span", { class: "canon-gutter" }, `${shortFile}:${ln.fileLine}`),
                  lmn("code", { class: "canon-code" }, highlightJson(String(ln.text))),
                ],
              );
            }),
          ),
        );
      } else {
        tabContent.replaceChildren(
          snap.history.length === 0
            ? lmn("p", { class: "muted" }, "No settled hands yet.")
            : lmn(
                "ul",
                { class: "ledger-list" },
                snap.history.map((/** @type {any} */ item) =>
                  lmn("li", { class: item.netCents >= 0 ? "is-ok" : "is-err" }, [
                    lmn("code", {}, `#${item.hand}`),
                    ` ${item.summary} (${item.netCents > 0 ? "+" : ""}${formatCents(item.netCents)}) · sha=${item.sha} · commit=${item.commit}`,
                  ]),
                ),
              ),
        );
      }
    });

    const el = lmn("div", { class: "pane-fill" }, [
      lmn("div", { class: "overlay-section" }, [
        lmn("div", { class: "sec-label" }, "House Rules (Overlays via OP_LOAD)"),
        overlayGrid,
        shaStrip,
      ]),
      lmn("div", { class: "pane-toolbar" }, [
        lmn("div", { class: "btn-row" }, [tabTrace, tabCanon, tabHist]),
        lmn(
          "button",
          {
            type: "button",
            class: "btn btn-sm",
            do: ({ on }) => on("click", () => dispatch({ type: "clear_traces" })),
          },
          "Clear",
        ),
      ]),
      tabContent,
    ]);
    paneSlots.set("inspector", { el, host: null });
    return el;
  };

  const mobTabDeal = lmn(
    "button",
    {
      type: "button",
      class: "mob-tab-btn",
      "data-mob-tab": "deal",
      do: ({ on }) =>
        on("click", () => {
          store.mobileEngineTab = "deal";
          store.revision += 1;
        }),
    },
    "Table",
  );
  const mobTabGraph = lmn(
    "button",
    {
      type: "button",
      class: "mob-tab-btn",
      "data-mob-tab": "graph",
      do: ({ on }) =>
        on("click", () => {
          store.mobileEngineTab = "graph";
          store.revision += 1;
          requestAnimationFrame(() => graphVisRef?.fit());
        }),
    },
    "FSA Map",
  );
  const mobTabInsp = lmn(
    "button",
    {
      type: "button",
      class: "mob-tab-btn",
      "data-mob-tab": "inspector",
      do: ({ on }) =>
        on("click", () => {
          store.mobileEngineTab = "inspector";
          store.revision += 1;
        }),
    },
    "Inspector",
  );

  const engineLayar = lay(
    {
      views: {
        table: {
          deal: { size: "370px", min: 290 },
          graph: { split: "right", of: "deal", ratio: 0.5, min: 300 },
          inspector: { split: "right", of: "graph", ratio: 0.62, min: 300 },
        },
      },
      panes: {
        deal: { mount: mountTablePane },
        graph: { mount: mountGraphPane },
        inspector: { mount: mountInspectorPane },
      },
    },
    {},
    { view: "table", fit: "contain" },
  );

  const engineLayarWrap = lmn("div", { class: "engine-layar-wrap" }, [engineLayar]);
  const mobEngineHost = lmn("div", {
    class: "mob-engine-host",
    "data-ref": "mobEngineHost",
    hidden: true,
  });
  const engineStage = lmn(
    "div",
    { class: "engine-stage", "data-ref": "engineStage", "data-mob-pane": "deal", hidden: true },
    [
      lmn("nav", { class: "mob-engine-tabs", "aria-label": "Engine Panes" }, [
        mobTabDeal,
        mobTabGraph,
        mobTabInsp,
      ]),
      engineLayarWrap,
      mobEngineHost,
    ],
  );

  function syncEngineResponsiveHost() {
    for (const slot of paneSlots.values()) {
      if (!slot.host && slot.el.parentElement && slot.el.parentElement !== mobEngineHost) {
        slot.host = slot.el.parentElement;
      }
    }
    if (mobileMq.matches) {
      engineLayarWrap.hidden = true;
      mobEngineHost.hidden = false;
      const activeSlot = paneSlots.get(store.mobileEngineTab);
      if (activeSlot && activeSlot.el.parentElement !== mobEngineHost) {
        mobEngineHost.replaceChildren(activeSlot.el);
      }
    } else {
      mobEngineHost.hidden = true;
      engineLayarWrap.hidden = false;
      for (const slot of paneSlots.values()) {
        if (slot.host && slot.el.parentElement !== slot.host) {
          slot.host.appendChild(slot.el);
        }
      }
    }
  }
  mobileMq.addEventListener("change", () => {
    store.revision += 1;
  });

  // =========================================================================
  // Topbar, Deck Customizer Popover, Tech Popover & Scenarios Card
  // =========================================================================
  const techPopover = lmn("aside", {
    class: "tech-popover",
    "data-ref": "techPopover",
    hidden: true,
    do: ({ on }) => on("click", (ev) => ev.stopPropagation()),
  });
  const headerMenuPop = lmn("div", {
    class: "header-menu-pop",
    "data-ref": "headerMenu",
    hidden: true,
    do: ({ on }) => on("click", (ev) => ev.stopPropagation()),
  });

  const modePlayBtn = lmn(
    "button",
    {
      type: "button",
      class: "seg-btn",
      "data-ref": "modePlayBtn",
      do: ({ on }) => on("click", () => setUiMode("play")),
    },
    "Play",
  );
  const modeEngineBtn = lmn(
    "button",
    {
      type: "button",
      class: "seg-btn",
      "data-ref": "modeEngineBtn",
      do: ({ on }) => on("click", () => setUiMode("engine")),
    },
    "Engine",
  );

  const seatsThreeBtn = lmn(
    "button",
    {
      type: "button",
      class: "seg-btn",
      "data-ref": "seatsThreeBtn",
      do: ({ on }) =>
        on("click", () => {
          stopAutoPlay();
          void dispatch({ type: "set_table_mode", tableMode: "three" });
        }),
    },
    "3-Seat",
  );
  const seatsSoloBtn = lmn(
    "button",
    {
      type: "button",
      class: "seg-btn",
      "data-ref": "seatsSoloBtn",
      do: ({ on }) =>
        on("click", () => {
          stopAutoPlay();
          void dispatch({ type: "set_table_mode", tableMode: "solo" });
        }),
    },
    "Solo",
  );

  const menuToggleBtn = lmn(
    "button",
    {
      type: "button",
      class: "menu-toggle-btn",
      "data-ref": "menuBtn",
      "aria-label": "Menu",
      "aria-expanded": "false",
      title: "Menu (Hints, Theme, Deck, Scenarios, Reset)",
      do: ({ on }) =>
        on("click", (ev) => {
          ev.stopPropagation();
          store.techSpecId = null;
          store.menuOpen = !store.menuOpen;
          if (!store.menuOpen) {
            store.rulesOpen = false;
            store.scenariosOpen = false;
          }
          store.revision += 1;
        }),
    },
    [
      lmn("span", { class: "menu-ico", "aria-hidden": "true" }, "☰"),
      lmn("span", { class: "menu-lbl" }, "Menu"),
    ],
  );

  op.bind(() => {
    void store.revision;
    const snap = store.snapshot;

    const isPlay = store.uiMode === "play";
    playStage.hidden = !isPlay;
    playStage.dataset.cardSize = store.cardSize;
    engineStage.hidden = isPlay;
    engineStage.dataset.mobPane = store.mobileEngineTab;
    syncEngineResponsiveHost();

    modePlayBtn.classList.toggle("is-active", isPlay);
    modeEngineBtn.classList.toggle("is-active", !isPlay);
    seatsThreeBtn.classList.toggle("is-active", (snap?.tableMode ?? "three") === "three");
    seatsSoloBtn.classList.toggle("is-active", snap?.tableMode === "solo");
    mobTabDeal.classList.toggle("is-active", store.mobileEngineTab === "deal");
    mobTabGraph.classList.toggle("is-active", store.mobileEngineTab === "graph");
    mobTabInsp.classList.toggle("is-active", store.mobileEngineTab === "inspector");

    let metaText = "booting dealer.worker.js...";
    if (store.bootError) metaText = "Worker boot failed";
    else if (store.ready && snap) {
      const kb = (store.wasmBytes / 1024).toFixed(1);
      const fp = snap.fingerprint ? `sha=${snap.fingerprint.slice(0, 8)}` : "load error";
      metaText = `exert v${store.version} · ABI v${store.abi} · ${kb} KiB · ${fp}`;
    }

    const activeOv = snap?.activeOverlays ?? [];
    const rulesSummary = snap?.loadError
      ? "E_OVERLAY_KIND"
      : activeOv.length === 0
        ? "Vegas S17"
        : `+${activeOv.length} rule${activeOv.length > 1 ? "s" : ""}`;

    const syncDeck = () =>
      applyDeckAttrs({
        themeMode: store.theme,
        cardStock: store.cardStock,
        cardFace: store.cardFace,
        cardVerso: store.cardVerso,
        deckColors: store.deckColors,
      });

    menuToggleBtn.classList.toggle("is-on", store.menuOpen);
    menuToggleBtn.setAttribute("aria-expanded", store.menuOpen ? "true" : "false");
    headerMenuPop.hidden = !store.menuOpen;
    headerMenuPop.replaceChildren(
      ...renderHeaderMenuBody({
        seats: {
          label: "Seats",
          options: [
            {
              label: "3-Seat",
              active: (snap?.tableMode ?? "three") === "three",
              dataAttr: ["data-menu-seats", "three"],
              onClick: () => {
                stopAutoPlay();
                store.menuOpen = false;
                void dispatch({ type: "set_table_mode", tableMode: "three" });
              },
            },
            {
              label: "Solo",
              active: snap?.tableMode === "solo",
              dataAttr: ["data-menu-seats", "solo"],
              onClick: () => {
                stopAutoPlay();
                store.menuOpen = false;
                void dispatch({ type: "set_table_mode", tableMode: "solo" });
              },
            },
          ],
        },
        showHints: store.showHints,
        onToggleHints: () => {
          store.showHints = !store.showHints;
          persistNow();
          store.revision += 1;
        },
        theme: store.theme,
        onTheme: (tm) => {
          store.theme = tm;
          syncDeck();
          persistNow();
          store.revision += 1;
        },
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
          syncDeck();
          persistNow();
          store.revision += 1;
        },
        onStock: (st) => {
          store.cardStock = st;
          syncDeck();
          persistNow();
          store.revision += 1;
        },
        onFace: (fc) => {
          store.cardFace = fc;
          syncDeck();
          persistNow();
          store.revision += 1;
        },
        onColors: (cm) => {
          store.deckColors = cm;
          syncDeck();
          persistNow();
          store.revision += 1;
        },
        rules: {
          open: store.rulesOpen,
          summary: rulesSummary,
          hasError: Boolean(snap?.loadError),
          onToggle: () => {
            store.rulesOpen = !store.rulesOpen;
            store.revision += 1;
          },
          content: [
            lmn("div", { class: "menu-rules-row" }, [
              lmn("span", { class: "deck-ctrl-lbl" }, "Preset"),
              lmn(
                "button",
                {
                  type: "button",
                  class: `menu-rule-chip ${activeOv.length === 0 ? "is-on" : ""}`,
                  "data-play-preset": "vegas-s17",
                  do: ({ on }) =>
                    on("click", () => {
                      stopAutoPlay();
                      for (const id of [...activeOv]) {
                        void dispatch({ type: "toggle_overlay", overlayId: id });
                      }
                    }),
                },
                "Vegas Strip S17",
              ),
            ]),
            lmn(
              "div",
              { class: "menu-rules-chips" },
              OVERLAY_CATALOG.map((ov) => {
                const active = activeOv.includes(ov.id);
                return lmn(
                  "button",
                  {
                    type: "button",
                    class: `menu-rule-chip is-${ov.kind} ${active ? "is-on" : ""}`,
                    "data-play-overlay": ov.id,
                    "aria-pressed": String(active),
                    title: ov.summary,
                    do: ({ on }) =>
                      on("click", () => {
                        stopAutoPlay();
                        void dispatch({ type: "toggle_overlay", overlayId: ov.id });
                      }),
                  },
                  active ? `✓ ${ov.short}` : `+ ${ov.short}`,
                );
              }),
            ),
          ],
        },
        scenariosOpen: store.scenariosOpen,
        onToggleScenarios: () => {
          store.scenariosOpen = !store.scenariosOpen;
          store.revision += 1;
        },
        scenarios: CASINO_SCENARIOS.map((sc) => ({
          id: sc.id,
          title: sc.title,
          summary: sc.summary,
          active: store.scenarioId === sc.id,
          dataAttr: ["data-scenario-id", sc.id],
          onClick: () => {
            stopAutoPlay();
            store.scenarioId = sc.id;
            store.menuOpen = false;
            store.scenariosOpen = false;
            void dispatch({
              type: "scenario",
              tableMode: sc.tableMode,
              overlays: sc.overlays,
              betCents: sc.betCents,
              seed: sc.seed,
              fixedTop: sc.fixedTop,
            });
          },
        })),
        onReset: () => {
          stopAutoPlay();
          clearPersistedState();
          clearDeckPrefs("bj_deck_prefs_v1");
          seatPodCache.clear();
          mountedSeatSignature = "";
          playSeatsRow.replaceChildren();
          lastAnimatedHand = 0;
          store.scenarioId = "";
          store.highlightedLine = 0;
          store.techSpecId = null;
          store.menuOpen = false;
          store.scenariosOpen = false;
          void dispatch({ type: "reset_all" });
        },
        metaRef: "wasmMeta",
        metaText,
        metaTitle: "Open Engine view to inspect compiled House Canon SHA",
        onMetaClick: () => {
          store.menuOpen = false;
          store.scenariosOpen = false;
          setUiMode("engine");
        },
      }),
    );

    if (snap) {
      const p = pacing();
      const stride = snap.seats.length + 1;
      const reduced = reducedMotionMq.matches;
      const remaining = Math.max(
        0,
        52 - (snap.dealerCards.length > 0 ? Number(snap.cardsDealt ?? 0) : 0),
      );
      shoeCountEl.textContent = String(remaining);
      playFelt.className = `casino-felt std52-felt is-${snap.tableMode}`;

      const hasH17 = snap.activeOverlays.includes("downtown-h17");
      const hasReno = snap.activeOverlays.includes("reno-double");
      const hasEuro = snap.activeOverlays.includes("euro-no-hole");
      const hasNoSur = snap.activeOverlays.includes("no-surrender");

      const odds =
        !snap.activeIsAi && snap.state === "player_turn" ? computePublicOdds(snap) : null;
      const hint = store.showHints ? computeStrategyHint(snap, odds) : null;

      // North Edge: Boxed Dealer Pod (updated in-place -> zero flash!)
      const dealerDrawing = snap.state === "dealer_turn";
      playDealerPod.classList.toggle("is-turn", dealerDrawing);
      syncCardRow(playDealerCardsEl, snap.dealerCards, {
        size: "lg",
        handCounter: snap.handCounter,
        baseStaggerIdx: snap.seats.length,
        staggerStepMs: p.staggerMs,
        stride,
        shoeEl: playShoeEl,
        reducedMotion: reduced,
      });

      const dScoreBadge =
        snap.dealerCards.length === 0
          ? lmn("span", { class: "score-badge is-muted" }, "Ready")
          : snap.dealerRevealed
            ? lmn(
                "span",
                { class: "score-badge" },
                `${snap.dealerSoft ? "Soft " : ""}${snap.dealerTotal}`,
              )
            : lmn("span", { class: "score-badge" }, `Up ${snap.dealerTotal}`);
      const dOutcomePill =
        snap.dealerCards.length > 0 && snap.dealerRevealed && snap.dealerTotal > 21
          ? lmn("span", { class: "outcome-pill is-lose" }, "BUST")
          : "";
      playDealerMetaEl.replaceChildren(dScoreBadge, dOutcomePill);

      let dStatusKind = "idle";
      let dStatusText = "Awaiting deal";
      if (dealerDrawing) {
        dStatusKind = "active";
        dStatusText = "Drawing...";
      } else if (snap.dealerCards.length > 0 && !snap.dealerRevealed) {
        dStatusKind = "idle";
        dStatusText = "1 down";
      } else if (snap.state === "settled" && snap.dealerCards.length > 0) {
        dStatusKind = snap.dealerTotal > 21 ? "lose" : "stand";
        dStatusText =
          snap.dealerTotal > 21 ? `Bust (${snap.dealerTotal})` : `Stood ${snap.dealerTotal}`;
      }
      playDealerStatusEl.replaceChildren(
        renderStatusIndicator(dStatusKind),
        lmn("span", { class: "muted mono-xs seat-act-txt" }, dStatusText),
      );
      playDealerRuleEl.textContent = hasH17 ? "H17" : "S17";

      const shaChanged = Boolean(
        snap.baselineSha && snap.fingerprint && snap.fingerprint !== snap.baselineSha,
      );
      playFeltRulesBtn.className = `felt-rules-pill ${snap.loadError ? "is-err" : shaChanged ? "is-changed" : ""}`;
      playFeltRulesBtn.textContent = snap.loadError
        ? "E_OVERLAY_KIND · Fix House Rules"
        : [
            hasH17 ? "H17" : "S17",
            "BJ 3:2",
            hasReno ? "Reno 9–11" : "Double Any 2",
            hasEuro ? "Euro ENHC" : "Insure 2:1",
            hasNoSur ? "No Surrender" : "Late Surrender",
          ].join(" · ");

      if (snap.loadError) {
        playBanner.className = "play-banner is-err";
        playBanner.replaceChildren(
          `${snap.loadError.code ?? "E_LOAD"}: ${snap.loadError.msg?.[0] ?? "Invalid overlay"} — disable Bad Kind Clash.`,
        );
      } else {
        playBanner.className = `play-banner is-${snap.state === "settled" ? "ok" : "info"}`;
        playBanner.replaceChildren(
          ...renderCardText(snap.banner || "Select chips in your pod and press Deal."),
        );
      }

      // Mount seat pods ONCE per seat list (never destroy & recreate mid-hand -> 0 card flash!)
      const nextSig = snap.seats.map((/** @type {any} */ s) => s.id).join(",");
      if (nextSig !== mountedSeatSignature) {
        mountedSeatSignature = nextSig;
        playSeatsRow.replaceChildren(
          ...snap.seats.map((/** @type {any} */ s) => getOrCreateSeatPod(s.id).pod),
        );
      }

      // Update each persistent seat pod in place
      for (let seatIdx = 0; seatIdx < snap.seats.length; seatIdx += 1) {
        const seat = snap.seats[seatIdx];
        const ui = getOrCreateSeatPod(seat.id);
        const seatHands = snap.playerHands
          .map((/** @type {any} */ h, /** @type {number} */ idx) => ({ h, idx }))
          .filter((/** @type {any} */ x) => x.h.seatId === seat.id);
        const isYou = seat.owner === "human";
        const isUrgentTurn =
          (snap.state === "player_turn" && snap.activeSeatId === seat.id && isYou) ||
          (snap.state === "insurance_offer" && isYou);
        const isAiThinking =
          snap.state === "player_turn" && snap.activeSeatId === seat.id && !isYou;
        const isTurn = isUrgentTurn || isAiThinking;

        ui.pod.className = `seat-pod ${isYou ? "is-you" : "is-ai"} ${isTurn ? "is-turn" : ""}`;
        const st = snap.stats ?? { wins: 0, pushes: 0, losses: 0 };
        const decided = st.wins + st.losses;
        const winPct = decided > 0 ? Math.round((st.wins / decided) * 100) : 0;
        const ratioText =
          st.wins + st.pushes + st.losses > 0
            ? `${st.wins}W·${st.pushes}P·${st.losses}L (${winPct}%)`
            : "0W·0P·0L";
        const canEditBet = snap.state === "betting" || snap.state === "settled";

        ui.nameEl.textContent = seat.name;
        if (isYou) {
          ui.roleEl.hidden = true;
          ui.ratioEl.hidden = false;
          ui.ratioEl.textContent = ratioText;
          ui.bankEl.textContent = formatCents(snap.bankrollCents);
          ui.chipsRow.hidden = false;
          ui.chipsRow.replaceChildren(
            ...CHIP_VALUES_CENTS.map((val, chipIdx) =>
              lmn(
                "button",
                {
                  type: "button",
                  class: `casino-chip c-${val / 100} ${snap.betCents === val ? "is-selected" : ""}`,
                  disabled: !canEditBet,
                  "data-play-chip": String(val),
                  title: `Set wager $${val / 100} [${chipIdx + 1}]`,
                  do: ({ on }) => on("click", () => dispatch({ type: "set_bet", betCents: val })),
                },
                `$${val / 100}`,
              ),
            ),
            snap.bankrollCents < 1000
              ? lmn(
                  "button",
                  {
                    type: "button",
                    class: "rebuy-pill-btn",
                    do: ({ on }) => on("click", () => dispatch({ type: "rebuy" })),
                  },
                  "Rebuy $1k",
                )
              : "",
          );
        } else {
          ui.roleEl.hidden = false;
          ui.roleEl.textContent = seat.aiStyle === "bold" ? "BOLD" : "BASIC";
          ui.ratioEl.hidden = true;
          ui.bankEl.textContent = formatCents(seat.bankrollCents);
          ui.chipsRow.hidden = true;
        }

        const isSplit = seatHands.length > 1;
        ui.handsWrap.className = `seat-hands ${isSplit ? "is-split" : ""}`;
        const activeCount = Math.max(1, Math.min(2, seatHands.length));

        for (let subIdx = 0; subIdx < 2; subIdx += 1) {
          const slot = ui.handSlots[subIdx];
          if (subIdx >= activeCount) {
            if (slot.wrap.parentElement === ui.handsWrap) slot.wrap.remove();
            continue;
          }
          if (slot.wrap.parentElement !== ui.handsWrap) ui.handsWrap.appendChild(slot.wrap);

          if (seatHands.length > 0) {
            const { h, idx } = seatHands[subIdx];
            const sc = scoreHand(h.cards);
            // Only highlight inner sub-hand when split into 2 hands (eliminates double border!)
            const subActive = isSplit && snap.state === "player_turn" && idx === snap.activeHandIdx;
            slot.wrap.className = `seat-hand ${subActive ? "is-active-sub" : ""}`;
            syncCardRow(slot.cardRow, h.cards, {
              size: isSplit ? "sm" : "lg",
              handCounter: snap.handCounter,
              baseStaggerIdx: seatIdx,
              staggerStepMs: p.staggerMs,
              stride,
              shoeEl: playShoeEl,
              reducedMotion: reduced,
            });
            slot.meta.replaceChildren(
              lmn("span", { class: "score-badge" }, `${sc.soft ? "Soft " : ""}${sc.total}`),
              lmn("span", { class: "bet-badge" }, formatCents(h.wagerCents)),
              h.outcome
                ? lmn(
                    "span",
                    { class: `outcome-pill ${outcomeClass(h.outcome)}` },
                    outcomeLabel(h.outcome),
                  )
                : "",
            );
          } else {
            slot.wrap.className = "seat-hand";
            syncCardRow(slot.cardRow, [], {
              size: "lg",
              handCounter: 0,
              baseStaggerIdx: seatIdx,
              staggerStepMs: 0,
              stride,
              shoeEl: playShoeEl,
              reducedMotion: reduced,
            });
            slot.meta.replaceChildren(
              isYou
                ? ""
                : lmn("span", { class: "bet-badge" }, `Bet ${formatCents(seat.defaultBetCents)}`),
            );
          }
        }

        // Semantic bottom status bar icon + text
        let stKind = "idle";
        let stText = "";
        if (seatHands.length === 0) {
          stKind = "idle";
          stText = isYou ? "Ready to deal" : "Seated";
        } else if (isUrgentTurn) {
          stKind = "urgent";
          stText = snap.state === "insurance_offer" ? "Insurance?" : "Your turn";
        } else if (isAiThinking) {
          stKind = "active";
          stText = "Thinking...";
        } else if (seat.lastAction) {
          stKind = inferActionKind(seat.lastAction);
          stText = seat.lastAction;
        } else {
          stKind = "idle";
          stText = "Waiting";
        }
        ui.footStatus.replaceChildren(
          renderStatusIndicator(stKind),
          lmn(
            "span",
            { class: `mono-xs seat-act-txt ${stKind === "urgent" ? "is-urgent-txt" : "muted"}` },
            renderCardText(stText),
          ),
        );

        const net = seat.roundPayoutCents - seat.roundStakedCents;
        if (snap.state === "settled" && seat.roundStakedCents > 0) {
          ui.footNet.replaceChildren(
            lmn(
              "span",
              { class: `net-pill ${net > 0 ? "is-win" : net < 0 ? "is-lose" : "is-push"}` },
              `${net > 0 ? "+" : ""}${formatCents(net)}`,
            ),
          );
        } else {
          ui.footNet.replaceChildren();
        }
      }

      // Compact 1-Line Coach & Live Public Odds Strip
      if (!store.showHints) {
        playOddsHintBar.hidden = true;
      } else {
        playOddsHintBar.hidden = false;
        if (odds || hint) {
          playOddsHintBar.className = "odds-hint-bar is-active";
          playOddsHintBar.replaceChildren(
            hint
              ? lmn("div", { class: "hint-pill", "data-ref": "hintPill" }, [
                  lmn("span", { class: "hint-tag" }, `HINT: ${hint.label.toUpperCase()}`),
                  lmn("span", { class: "hint-reason" }, hint.reason),
                ])
              : "",
            odds
              ? lmn("div", { class: "odds-panel", "data-ref": "oddsPanel" }, [
                  lmn("span", { class: "o-win" }, `Win ${odds.standWinPct}%`),
                  lmn("span", { class: "o-push" }, `Push ${odds.standPushPct}%`),
                  lmn("span", { class: "o-lose" }, `Lose ${odds.standLosePct}%`),
                  lmn("span", { class: "o-bust" }, `Bust ${odds.hitBustPct}%`),
                ])
              : "",
          );
        } else {
          playOddsHintBar.className = "odds-hint-bar is-standby";
          const standbyMsg = snap.loadError
            ? "Disable Bad Kind Clash in House Rules to resume."
            : snap.state === "dealer_turn"
              ? "Dealer revealing & drawing..."
              : snap.activeIsAi
                ? `${snap.playerHands[snap.activeHandIdx]?.seatName ?? "AI"} playing turn...`
                : snap.state === "settled"
                  ? "Round settled · Adjust chips in your pod or press Space for next hand."
                  : "Adjust chips in your pod and deal · Live odds activate on your turn.";
          playOddsHintBar.replaceChildren(lmn("span", { class: "muted mono-xs" }, standbyMsg));
        }
      }

      // Slim Bottom Dock: Centered Pill OP_PROBE Actions (raw E_* hidden in Play view; tooltip shows details)
      if (snap.loadError) {
        playDockCenter.replaceChildren(
          lmn("span", { class: "muted mono-xs" }, "Table locked (E_OVERLAY_KIND)"),
        );
      } else if (snap.state === "dealer_turn") {
        playDockCenter.replaceChildren(
          lmn("span", { class: "ai-thinking-pill" }, "Dealer drawing..."),
        );
      } else if (snap.activeIsAi) {
        const who = snap.playerHands[snap.activeHandIdx]?.seatName ?? "AI";
        playDockCenter.replaceChildren(
          lmn("span", { class: "ai-thinking-pill" }, `${who} playing...`),
        );
      } else {
        playDockCenter.replaceChildren(
          ...snap.probeEdges.map((/** @type {any} */ edge) => {
            const err = edge.errors[0];
            const meta = PLAY_ACTION_META[edge.on] ?? {
              label: String(edge.on).slice(0, 5).toUpperCase(),
              key: "",
              full: ACTION_LABEL[edge.on] ?? String(edge.on),
            };
            const isPrimary =
              edge.on === "deal" ||
              edge.on === "new_hand" ||
              edge.on === "hit" ||
              edge.on === "stand";
            const isHinted = Boolean(hint && hint.event === edge.on && edge.passable);
            return lmn(
              "button",
              {
                type: "button",
                class: `play-act-btn ${isPrimary ? "is-main" : ""} ${edge.passable ? "is-ok" : "is-blocked"} ${isHinted ? "is-hinted" : ""}`,
                disabled: !edge.passable,
                "data-play-action": edge.on,
                "aria-label": meta.full,
                title: err
                  ? `${meta.full} — ${err.code}: ${err.msg?.[0] ?? ""}`
                  : `${meta.full}${meta.key ? ` [${meta.key}]` : ""} — ${edge.desc}`,
                do: ({ on }) =>
                  on("click", () => {
                    stopAutoPlay();
                    void dispatch(
                      edge.on === "deal" ? { type: "deal" } : { type: "act", event: edge.on },
                    );
                  }),
              },
              [
                lmn("span", { class: "act-main" }, [
                  lmn("span", { class: "act-ico" }, [actionIcon(edge.on)]),
                  lmn("span", { class: "act-lbl" }, meta.label),
                  meta.key ? lmn("kbd", { class: "act-kbd" }, meta.key) : "",
                ]),
              ],
            );
          }),
        );
      }

      // Bottom Dock Footer: Uniform Auto-Play, Speed & SHA-256 Proof (matches Rummy 1:1)
      const proofPill = lmn(
        "button",
        {
          type: "button",
          class: `proof-btn ${
            store.proofStatus
              ? store.proofStatus.verified
                ? "is-ok"
                : "is-err"
              : snap.commitSha256
                ? "is-sealed"
                : ""
          }`,
          "data-ref": "playProofBadge",
          title: store.proofStatus
            ? "Click to inspect Wire Trace & seed proof in Engine view"
            : snap.commitSha256
              ? `Pre-deal deck commitment: ${snap.commitSha256}`
              : "Per-hand SHA-256 commit-reveal ready",
          do: ({ on }) => on("click", () => setUiMode("engine")),
        },
        store.proofStatus
          ? store.proofStatus.verified
            ? "SHA-256 VERIFIED ✓"
            : "PROOF MISMATCH ✕"
          : snap.commitSha256
            ? `SEALED ${snap.commitSha256.slice(0, 6)}`
            : "READY",
      );

      playDockRight.replaceChildren(
        lmn("div", { class: "dock-foot-left" }, [
          lmn(
            "button",
            {
              type: "button",
              class: `foot-btn ${store.autoPlaying ? "is-on" : ""}`,
              "data-ref": "playBotBtn",
              "data-autoplay": String(store.autoPlaying),
              title: "Toggle Basic-Strategy Auto-Play [A]",
              disabled: Boolean(snap.loadError),
              do: ({ on }) => on("click", toggleAutoPlay),
            },
            [
              lmn("span", {}, store.autoPlaying ? "■ Stop" : "▶ Auto"),
              lmn("kbd", { class: "kbd-hint" }, "A"),
            ],
          ),
          lmn(
            "button",
            {
              type: "button",
              class: `foot-btn foot-speed-btn ${store.autoSpeed === "fast" ? "is-on" : ""}`,
              "data-ref": "autoSpeedBtn",
              title: "Toggle Auto-Play speed (1× watchable vs Fast)",
              do: ({ on }) =>
                on("click", () => {
                  store.autoSpeed = store.autoSpeed === "1x" ? "fast" : "1x";
                  store.revision += 1;
                }),
            },
            store.autoSpeed === "fast" ? "Fast" : "1×",
          ),
        ]),
        proofPill,
      );
    }

    if (store.techSpecId && store.techAnchor && snap) {
      const meta = parseCanonMeta(snap.rawCanon);
      const spec = resolveTechSpec(store.techSpecId, { recordMap, meta });
      techPopover.hidden = false;
      techPopover.style.left = `${store.techAnchor.x}px`;
      techPopover.style.top = `${store.techAnchor.y}px`;
      techPopover.replaceChildren(
        lmn("div", { class: "pop-head" }, [
          lmn("strong", {}, spec.title),
          lmn(
            "button",
            {
              type: "button",
              class: "pop-close",
              "aria-label": "Close inspector",
              do: ({ on }) => on("click", closePopovers),
            },
            "×",
          ),
        ]),
        lmn("dl", { class: "pop-grid" }, [
          lmn("dt", {}, "Does"),
          lmn("dd", {}, spec.does),
          lmn("dt", {}, "Exert"),
          lmn("dd", { class: "mono-xs" }, spec.wiring),
          lmn("dt", {}, "Rule"),
          lmn(
            "dd",
            { class: "pop-rules" },
            spec.rules.length > 0
              ? spec.rules.map((r) =>
                  lmn("div", { class: "rule-link-row" }, [
                    lmn("code", {}, `${r.id} (${r.coord})`),
                    r.overrideNote ? lmn("span", { class: "muted" }, ` ${r.overrideNote}`) : "",
                    lmn(
                      "button",
                      {
                        type: "button",
                        class: "link-btn",
                        "data-ref": "techJumpBtn",
                        do: ({ on }) => on("click", () => jumpToCanonLine(r.composedLine)),
                      },
                      "View line",
                    ),
                  ]),
                )
              : [lmn("span", { class: "muted" }, "base.jsonl")],
          ),
          lmn("dt", {}, "Bounds"),
          lmn("dd", {}, [
            lmn("div", { class: "bound-lim" }, `Limits: ${spec.limits}`),
            lmn("div", { class: "bound-ok" }, `Allows: ${spec.allows}`),
          ]),
        ]),
      );
    } else {
      techPopover.hidden = true;
    }
  });

  document.addEventListener("click", () => closePopovers());
  document.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape") {
      closePopovers();
      return;
    }
    if (ev.ctrlKey || ev.metaKey || ev.altKey || ev.repeat) return;
    if (store.uiMode !== "play" || store.busy || store.techSpecId || store.menuOpen) return;
    const tgt = ev.target instanceof HTMLElement ? ev.target : null;
    if (tgt && (tgt.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(tgt.tagName))) return;

    const snap = store.snapshot;
    if (!snap || snap.loadError) return;
    const key = ev.key.toLowerCase();

    if (key === "a") {
      ev.preventDefault();
      toggleAutoPlay();
      return;
    }

    if (key >= "1" && key <= "4") {
      if (snap.state === "betting" || snap.state === "settled") {
        const chipVal = CHIP_VALUES_CENTS[Number(key) - 1];
        if (chipVal) {
          ev.preventDefault();
          void dispatch({ type: "set_bet", betCents: chipVal });
        }
      }
      return;
    }

    if (snap.activeIsAi || snap.state === "dealer_turn") return;

    /** @type {string | null} */
    let targetEvent = null;
    if (key === " " || key === "enter") {
      if (tgt?.closest("button, a, summary")) return;
      if (snap.state === "betting") targetEvent = "deal";
      else if (snap.state === "settled") targetEvent = "new_hand";
    } else if (key === "h") targetEvent = "hit";
    else if (key === "s") targetEvent = "stand";
    else if (key === "d") targetEvent = "double";
    else if (key === "p") targetEvent = "split";
    else if (key === "f") targetEvent = "surrender";
    else if (key === "y") targetEvent = "buy_insurance";
    else if (key === "n") targetEvent = "decline_insurance";

    if (!targetEvent) return;
    const passableEdge = snap.probeEdges.find(
      (/** @type {any} */ e) => e.on === targetEvent && e.passable,
    );
    if (!passableEdge) return;
    ev.preventDefault();
    stopAutoPlay();
    void dispatch(targetEvent === "deal" ? { type: "deal" } : { type: "act", event: targetEvent });
  });

  root.replaceChildren(
    lmn("header", { class: "topbar" }, [
      lmn("div", { class: "tb-left" }, [
        lmn("div", { class: "brand" }, [
          brandMark(),
          lmn("strong", {}, "exert"),
          lmn("span", { class: "brand-sub" }, "Blackjack"),
        ]),
        lmn("div", { class: "seg-group", role: "group", "aria-label": "View Mode" }, [
          modePlayBtn,
          modeEngineBtn,
        ]),
        lmn(
          "div",
          {
            class: "seg-group tb-seats-desktop",
            role: "group",
            "aria-label": "Table Seats",
          },
          [seatsThreeBtn, seatsSoloBtn],
        ),
      ]),
      lmn("div", { class: "top-right" }, [menuToggleBtn, headerMenuPop]),
    ]),
    lmn("main", { class: "stage-wrap" }, [playStage, engineStage]),
    techPopover,
  );

  await dispatch({
    type: "init",
    bankrollCents: persisted?.bankrollCents,
    betCents: persisted?.betCents,
    activeOverlays: persisted?.activeOverlays ?? [],
    tableMode: persisted?.tableMode ?? "three",
    stats: persisted?.stats,
  });
  store.ready = true;
  store.revision += 1;
}

boot();
