// @ts-check
import { topology } from "lmnop/davis/da/topology";
import { graph } from "lmnop/davis/vis/graph";
import { lay } from "lmnop/layar";
import { lmn } from "lmnop/lmn";
import { op } from "lmnop/op";
import {
  composeCanonWithMap,
  createCrmHost,
  createExertClient,
  DEFAULT_FACTS,
  loadExertWasm,
  normalizeProbe,
  OVERLAY_CATALOG,
  parseCanonMeta,
  runAiSdrScenario,
} from "./engine.js";
import {
  BUSINESS_SCENARIOS,
  clearPersistedState,
  deriveCoachSummary,
  loadPersistedState,
  resolveTechSpec,
  savePersistedState,
} from "./guide.js";
import { highlightJson } from "./highlight.js";

function brandMark() {
  return lmn(
    "svg",
    { viewBox: "0 0 64 64", width: 20, height: 20, fill: "none", "aria-hidden": "true" },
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
 * @param {ReturnType<typeof normalizeProbe>} probeEdges
 * @param {"fsa" | "all"} layerMode
 * @param {"TB" | "LR"} direction
 * @param {string | null} inspectedKey
 */
function buildCrmLayout(meta, currentState, probeEdges, layerMode, direction, inspectedKey) {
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
    const width = Math.min(240, Math.max(122, Math.round(id.length * 8.2 + 44)));
    nodes.push({
      id: key,
      label: id,
      width,
      height: 44,
      class: ["crm-gnode", `kind-${kind}`, extraCls, inspectedKey === key ? "is-inspected" : ""]
        .filter(Boolean)
        .join(" "),
      attrs: { "data-kind": kind, "data-sub": sub, "data-node-id": id },
    });
    return key;
  };

  for (const [id, rec] of meta.states) {
    const disabled = rec.enabled === false;
    const cls = [
      id === currentState ? "is-current" : "",
      disabled ? "is-disabled" : "",
      id === "rollback_hold" ? "is-fault" : "",
    ]
      .filter(Boolean)
      .join(" ");
    const sub = disabled
      ? "frozen"
      : id === currentState
        ? "current"
        : id === "rollback_hold"
          ? "fault hold"
          : "state";
    addNode(id, "state", cls, sub);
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
    const edgeStatus = p
      ? p.passable
        ? p.waived.length > 0
          ? "is-waived"
          : "is-passable"
        : "is-blocked"
      : "";

    const prefix =
      edgeStatus === "is-blocked"
        ? "✕ "
        : edgeStatus === "is-waived"
          ? "⚠ "
          : edgeStatus === "is-passable"
            ? "✓ "
            : "";

    if (layerMode === "fsa") {
      edges.push({
        id: `${fromKey}|${eid}|${toKey}`,
        from: fromKey,
        to: toKey,
        label: `${prefix}${String(rec.on)}`,
        arrow: "forward",
        class: ["crm-gedge", edgeStatus].filter(Boolean).join(" "),
      });
      if (typeof rec.fault_to === "string" && rec.fault_to) {
        const faultKey = addNode(rec.fault_to, "state", "is-fault", "fault hold");
        edges.push({
          id: `${fromKey}|fault_${eid}|${faultKey}`,
          from: fromKey,
          to: faultKey,
          label: "⚡ fault_to",
          arrow: "forward",
          class: "crm-gedge is-fault",
        });
      }
      continue;
    }

    const eKey = addNode(eid, "edge", edgeStatus, String(rec.on));
    edges.push({
      id: `${fromKey}|from|${eKey}`,
      from: fromKey,
      to: eKey,
      label: String(rec.on),
      arrow: "forward",
      class: ["crm-gedge", edgeStatus].filter(Boolean).join(" "),
    });
    edges.push({
      id: `${eKey}|to|${toKey}`,
      from: eKey,
      to: toKey,
      label: "to",
      arrow: "forward",
      class: ["crm-gedge", edgeStatus].filter(Boolean).join(" "),
    });
    if (typeof rec.fault_to === "string" && rec.fault_to) {
      const faultKey = addNode(rec.fault_to, "state", "is-fault", "fault hold");
      edges.push({
        id: `${eKey}|fault|${faultKey}`,
        from: eKey,
        to: faultKey,
        label: "⚡ fault_to",
        arrow: "forward",
        class: "crm-gedge is-fault",
      });
    }
    if (Array.isArray(rec.gates)) {
      for (const gId of rec.gates) {
        const gRec = meta.gates.get(String(gId));
        const gDisabled = gRec?.enabled === false;
        const gWaived = gDisabled && gRec?.on_disabled === "pass";
        const gKey = addNode(
          String(gId),
          "gate",
          gWaived ? "is-waived" : gDisabled ? "is-disabled" : "",
          gWaived ? "waived" : "gate",
        );
        edges.push({
          id: `${eKey}|gate|${gKey}`,
          from: eKey,
          to: gKey,
          arrow: "forward",
          class: "crm-gedge is-gate",
        });
      }
    }
  }

  return topology(
    { nodes, edges },
    direction === "TB"
      ? { direction: "TB", nodeWidth: 164, nodeHeight: 44, rankGap: 72, nodeGap: 24 }
      : { direction: "LR", nodeWidth: 168, nodeHeight: 44, rankGap: 112, nodeGap: 28 },
  );
}

/** @param {HTMLElement} el @param {import("lmnop/davis/da/topology").PositionedNode} node */
function patchGraphNode(el, node) {
  el.className = node.class ?? "crm-gnode";
  el.dataset.nodeId = String(node.attrs?.["data-node-id"] ?? "");
  el.dataset.kind = String(node.attrs?.["data-kind"] ?? "state");
  el.title = "Click to inspect rule wiring & JSONL line";
  const sub = String(node.attrs?.["data-sub"] ?? node.attrs?.["data-kind"] ?? "");
  el.replaceChildren(
    lmn("span", { class: "crm-gnode-label" }, node.label ?? node.id),
    sub ? lmn("span", { class: "crm-gnode-sub" }, sub) : "",
  );
}

async function boot() {
  const root = document.getElementById("app");
  if (!root) return;

  const persisted = loadPersistedState();
  const initialTheme = persisted?.theme ?? "dark";
  document.documentElement.setAttribute("data-theme", initialTheme);

  const store = op.state({
    ready: false,
    bootError: "",
    theme: initialTheme,
    abi: 0,
    version: "",
    wasmBytes: 0,
    wasmSource: "",
    baselineSha: "",
    prevSha: persisted?.prevSha ?? "",
    fingerprint: "",
    loadError: /** @type {Record<string, any> | null} */ (null),
    currentState: persisted?.currentState ?? "draft",
    facts: persisted ? { ...persisted.facts } : { ...DEFAULT_FACTS },
    activeOverlays: persisted ? [...persisted.activeOverlays] : /** @type {string[]} */ ([]),
    rawCanon: "",
    canonLines: /** @type {ReturnType<typeof composeCanonWithMap>["lines"]} */ ([]),
    highlightedLine: 0,
    probeEdges: /** @type {ReturnType<typeof normalizeProbe>} */ ([]),
    lastStep: /** @type {Record<string, any> | null} */ (null),
    lastCheck: /** @type {Record<string, any> | null} */ (null),
    aiSteps:
      /** @type {Array<{ title: string, status: string, detail: string, envelope: unknown }>} */ ([]),
    ledger: persisted
      ? [...persisted.ledger]
      : /** @type {Array<{ id: string, op: string, summary: string, ok: boolean }>} */ ([]),
    traces: /** @type {Array<import("./engine.js").TraceEntry>} */ ([]),
    graphLayer: persisted?.graphLayer ?? /** @type {"fsa" | "all"} */ ("fsa"),
    graphDir: persisted?.graphDir ?? /** @type {"TB" | "LR"} */ ("TB"),
    inspectorTab: persisted?.inspectorTab ?? /** @type {"trace" | "canon" | "ledger"} */ ("trace"),
    coachOpen: persisted?.coachOpen ?? false,
    scenarioId: persisted?.scenarioId ?? "",
    techSpecId: /** @type {string | null} */ (null),
    techAnchor: /** @type {{ x: number, y: number } | null} */ (null),
    revision: 0,
  });

  /** @type {Map<string, string>} */
  const ruleFiles = new Map();
  /** @type {ReturnType<typeof composeCanonWithMap>["recordMap"]} */
  let recordMap = new Map();
  /** @type {ReturnType<typeof createExertClient> | null} */
  let client = null;
  let recordTraces = true;
  const host = createCrmHost();
  if (persisted && persisted.ledger.length > 0) host.ledger.push(...persisted.ledger);

  function persistNow() {
    savePersistedState({
      currentState: store.currentState,
      facts: store.facts,
      activeOverlays: store.activeOverlays,
      prevSha: store.prevSha,
      scenarioId: store.scenarioId,
      coachOpen: store.coachOpen,
      graphLayer: store.graphLayer,
      graphDir: store.graphDir,
      inspectorTab: store.inspectorTab,
      theme: store.theme,
      ledger: store.ledger,
    });
  }

  /** @param {string} specId @param {Element} anchorEl */
  function openTech(specId, anchorEl) {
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

  function closeTech() {
    if (!store.techSpecId) return;
    store.techSpecId = null;
    store.techAnchor = null;
    store.revision += 1;
  }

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
    store.inspectorTab = "canon";
    store.highlightedLine = composedLine;
    store.techSpecId = null;
    store.techAnchor = null;
    persistNow();
    store.revision += 1;
    requestAnimationFrame(() => {
      document
        .querySelector(`[data-canon-line='${composedLine}']`)
        ?.scrollIntoView({ block: "center", behavior: "smooth" });
    });
  }

  /** @param {string} stateName */
  function refreshProbe(stateName = store.currentState) {
    if (!client || store.loadError) {
      store.probeEdges = [];
      return;
    }
    const meta = parseCanonMeta(store.rawCanon);
    const probeEnv = client.probe(
      { state: stateName, event: null, facts: { ...store.facts } },
      host.handleOp,
    );
    store.probeEdges = normalizeProbe(probeEnv, meta.edges, stateName);
  }

  /** @param {{ trackShaChange?: boolean }} [opts] */
  function reloadCanon(opts = {}) {
    if (!client) return;
    const prevFp = store.fingerprint;
    /** @type {Array<{ file: string, content: string }>} */
    const sources = [{ file: "base.jsonl", content: ruleFiles.get("base.jsonl") ?? "" }];
    for (const id of store.activeOverlays) {
      const ov = OVERLAY_CATALOG.find((o) => o.id === id);
      if (ov) sources.push({ file: ov.file, content: ruleFiles.get(ov.file) ?? "" });
    }
    const composed = composeCanonWithMap(sources);
    store.rawCanon = composed.text;
    store.canonLines = composed.lines;
    recordMap = composed.recordMap;

    const loaded = client.load(composed.text);
    if (loaded?.errors) {
      store.loadError = loaded.errors[0] ?? { code: "E_LOAD", msg: ["Load failed"] };
      store.fingerprint = "";
      store.probeEdges = [];
      persistNow();
      store.revision += 1;
      return;
    }

    const validated = client.validate();
    if (validated?.errors) {
      store.loadError = validated.errors[0] ?? { code: "E_VALIDATE", msg: ["Validation failed"] };
      store.fingerprint = "";
      store.probeEdges = [];
      persistNow();
      store.revision += 1;
      return;
    }

    const nextFp = String(loaded?.data?.fingerprint ?? "");
    if (opts.trackShaChange && prevFp && prevFp !== nextFp) store.prevSha = prevFp;
    store.loadError = null;
    store.fingerprint = nextFp;
    refreshProbe(store.currentState);
    persistNow();
    store.revision += 1;
  }

  /** @param {string} eventName @param {boolean} dryRun */
  function executeEvent(eventName, dryRun) {
    if (!client || store.loadError) return;
    const res = client.step(
      { state: store.currentState, event: eventName, facts: { ...store.facts }, dry_run: dryRun },
      host.handleOp,
    );
    store.lastStep = res;
    store.ledger = [...host.ledger];
    if (!dryRun && res?.data?.to) store.currentState = String(res.data.to);
    refreshProbe(store.currentState);
    persistNow();
    store.revision += 1;
  }

  /** @param {string[]} filters */
  function runTagCheck(filters) {
    if (!client || store.loadError) return;
    const res = client.check({ targets: [], filters, facts: { ...store.facts } }, host.handleOp);
    store.lastCheck = { filters, envelope: res };
    store.revision += 1;
  }

  function runAiSdr() {
    if (!client || store.loadError) return;
    store.currentState = "draft";
    const outcome = runAiSdrScenario(client, host, store.facts);
    store.facts = { ...store.facts, ...outcome.facts };
    store.currentState = outcome.nextState;
    store.aiSteps = outcome.steps;
    store.ledger = [...host.ledger];
    refreshProbe(store.currentState);
    persistNow();
    store.revision += 1;
  }

  /** @param {string} scenarioId */
  function applyScenario(scenarioId) {
    const sc = BUSINESS_SCENARIOS.find((s) => s.id === scenarioId);
    if (!sc) return;
    store.scenarioId = sc.id;
    store.currentState = sc.state;
    store.facts = { ...sc.facts };
    store.activeOverlays = [...sc.overlays];
    store.lastStep = null;
    store.lastCheck = null;
    store.aiSteps = [];
    reloadCanon({ trackShaChange: true });
  }

  /** @param {string} action */
  function runCoachAction(action) {
    if (action === "remove_bad_kind") {
      store.activeOverlays = store.activeOverlays.filter((id) => id !== "bad-kind-override");
      reloadCanon({ trackShaChange: true });
    } else if (action === "recover_rollback") {
      store.facts = { ...store.facts, sim_outage: false, actor_role: "ae" };
      executeEvent("reopen", false);
    } else if (action === "fix_sign_dpa") {
      setFact("dpa_signed", true);
    } else if (action === "toggle_eu_gdpr") {
      toggleOverlay("eu-gdpr");
    } else if (action === "fix_discount_20") {
      setFact("discount_pct", 20);
    } else if (action === "toggle_exec_waiver") {
      toggleOverlay("exec-waiver");
    } else if (action === "toggle_quarter_freeze") {
      toggleOverlay("quarter-freeze");
    } else if (action === "run_submit_legal") {
      executeEvent("submit_legal", false);
    } else if (action === "fix_fast_track") {
      store.facts = { ...store.facts, actor_role: "ae", arr_usd: 48000, discount_pct: 15 };
      refreshProbe(store.currentState);
      persistNow();
      store.revision += 1;
    }
  }

  function resetAll() {
    clearPersistedState();
    client?.clear();
    store.currentState = "draft";
    store.facts = { ...DEFAULT_FACTS };
    store.activeOverlays = [];
    store.prevSha = "";
    store.scenarioId = "";
    store.lastStep = null;
    store.lastCheck = null;
    store.aiSteps = [];
    store.highlightedLine = 0;
    store.techSpecId = null;
    store.techAnchor = null;
    host.ledger.length = 0;
    store.ledger = [];
    store.traces = [];
    reloadCanon();
  }

  /**
   * @template {keyof typeof DEFAULT_FACTS} K
   * @param {K} key
   * @param {(typeof DEFAULT_FACTS)[K]} val
   */
  function setFact(key, val) {
    store.facts = { ...store.facts, [key]: val };
    refreshProbe(store.currentState);
    persistNow();
    store.revision += 1;
  }

  /** @param {string} overlayId */
  function toggleOverlay(overlayId) {
    const has = store.activeOverlays.includes(overlayId);
    store.activeOverlays = has
      ? store.activeOverlays.filter((id) => id !== overlayId)
      : [...store.activeOverlays, overlayId];
    if (overlayId === "eu-gdpr" && !has) store.facts = { ...store.facts, region: "EU" };
    reloadCanon({ trackShaChange: true });
  }

  /** @type {import("lmnop/layar").PaneMount} */
  const mountDealPane = (ctx) => {
    const stateBadge = lmn("span", { class: "state-pill", "data-ref": "currentState" }, "draft");
    const statusBox = lmn("div", { class: "banner-slot", "data-ref": "statusSlot" });
    const actionsBox = lmn("div", { class: "action-list", "data-ref": "actionList" });
    const checkBox = lmn("div", { class: "check-out", "data-ref": "checkOut" });
    const aiBox = lmn("div", { class: "ai-log", "data-ref": "aiLog" });
    const arrVal = lmn("span", { class: "mono-val" }, "$48,000");
    const discVal = lmn("span", { class: "mono-val" }, "15%");

    const roleSel = lmn(
      "select",
      {
        "data-ref": "factRole",
        do: ({ el, on }) => on("change", () => setFact("actor_role", el.value)),
      },
      [
        lmn("option", { value: "ae" }, "AE (Human)"),
        lmn("option", { value: "vp_sales" }, "VP Sales"),
        lmn("option", { value: "ai_sdr" }, "AI SDR"),
      ],
    );
    const creditSel = lmn(
      "select",
      {
        "data-ref": "factCredit",
        do: ({ el, on }) => on("change", () => setFact("credit_tier", el.value)),
      },
      [
        lmn("option", { value: "A" }, "Tier A"),
        lmn("option", { value: "B" }, "Tier B"),
        lmn("option", { value: "C" }, "Tier C (<= $25k)"),
      ],
    );
    const regionSel = lmn(
      "select",
      {
        "data-ref": "factRegion",
        do: ({ el, on }) => on("change", () => setFact("region", el.value)),
      },
      [lmn("option", { value: "US" }, "US"), lmn("option", { value: "EU" }, "EU")],
    );
    const arrInput = lmn("input", {
      type: "range",
      min: "10000",
      max: "120000",
      step: "2000",
      value: "48000",
      "data-ref": "factArr",
      do: ({ el, on }) => on("input", () => setFact("arr_usd", Number(el.value))),
    });
    const discInput = lmn("input", {
      type: "range",
      min: "0",
      max: "45",
      step: "1",
      value: "15",
      "data-ref": "factDiscount",
      do: ({ el, on }) => on("input", () => setFact("discount_pct", Number(el.value))),
    });
    const dpaInput = lmn("input", {
      type: "checkbox",
      "data-ref": "factDpa",
      do: ({ el, on }) => on("change", () => setFact("dpa_signed", el.checked)),
    });
    const secInput = lmn("input", {
      type: "checkbox",
      checked: true,
      "data-ref": "factSecurity",
      do: ({ el, on }) => on("change", () => setFact("security_ok", el.checked)),
    });
    const outageInput = lmn("input", {
      type: "checkbox",
      "data-ref": "factOutage",
      do: ({ el, on }) => on("change", () => setFact("sim_outage", el.checked)),
    });

    ctx.bind(() => {
      void store.revision;
      stateBadge.textContent = store.currentState;
      stateBadge.className = `state-pill is-${store.currentState === "rollback_hold" ? "fault" : store.currentState === "provisioned" ? "ok" : "active"}`;

      roleSel.value = String(store.facts.actor_role);
      creditSel.value = String(store.facts.credit_tier);
      regionSel.value = String(store.facts.region);
      arrInput.value = String(store.facts.arr_usd);
      discInput.value = String(store.facts.discount_pct);
      dpaInput.checked = Boolean(store.facts.dpa_signed);
      secInput.checked = Boolean(store.facts.security_ok);
      outageInput.checked = Boolean(store.facts.sim_outage);
      arrVal.textContent = `$${Number(store.facts.arr_usd).toLocaleString("en-US")}`;
      discVal.textContent = `${store.facts.discount_pct}%`;

      if (store.bootError) {
        statusBox.replaceChildren(lmn("div", { class: "banner is-err" }, store.bootError));
      } else if (store.loadError) {
        statusBox.replaceChildren(
          lmn("div", { class: "banner is-err", "data-ref": "loadErrorBanner" }, [
            lmn("strong", {}, `${store.loadError.code ?? "E_LOAD"}: `),
            String(store.loadError.msg?.[0] ?? "Invalid canon overlay"),
            store.loadError.hint
              ? lmn("div", { class: "banner-hint" }, `Hint: ${store.loadError.hint}`)
              : "",
          ]),
        );
      } else if (store.lastStep?.data?.faulted) {
        statusBox.replaceChildren(
          lmn("div", { class: "banner is-warn", "data-ref": "faultBanner" }, [
            lmn("strong", {}, `FAULTED -> ${store.lastStep.data.to}: `),
            String(store.lastStep.data.errors?.[0]?.msg?.[0] ?? "Phase-2 effect faulted"),
          ]),
        );
      } else if (store.lastStep?.data) {
        const d = store.lastStep.data;
        const waived =
          Array.isArray(d.waived) && d.waived.length > 0
            ? ` · waived=[${d.waived.join(", ")}]`
            : "";
        statusBox.replaceChildren(
          lmn("div", { class: "banner is-ok", "data-ref": "stepBanner" }, [
            lmn("strong", {}, d.dry_run ? "DRY-RUN PASS: " : "COMMITTED: "),
            `${d.from} --${d.on}--> ${d.to}${waived}`,
          ]),
        );
      } else if (store.lastStep?.errors) {
        const e = store.lastStep.errors[0];
        statusBox.replaceChildren(
          lmn("div", { class: "banner is-err" }, [
            lmn("strong", {}, `${e?.code ?? "E_BLOCKED"}: `),
            String(e?.msg?.[0] ?? "Blocked"),
          ]),
        );
      } else {
        statusBox.replaceChildren();
      }

      if (!store.ready) {
        actionsBox.replaceChildren(
          lmn("p", { class: "muted" }, "Instantiating pure exert.wasm..."),
        );
      } else if (store.loadError) {
        actionsBox.replaceChildren(
          lmn(
            "p",
            { class: "muted" },
            "Canon failed closed on OP_LOAD. Disable the invalid overlay to resume.",
          ),
        );
      } else if (store.probeEdges.length === 0) {
        actionsBox.replaceChildren(
          lmn("div", { class: "done-card" }, [
            lmn("strong", {}, `Terminal state '${store.currentState}' reached.`),
            lmn("p", { class: "muted" }, "Click Reset All or open Simulate for another scenario."),
          ]),
        );
      } else {
        actionsBox.replaceChildren(
          ...store.probeEdges.map((edge) => {
            const cls = edge.passable
              ? edge.waived.length > 0
                ? "is-waived"
                : "is-passable"
              : "is-blocked";
            return lmn("div", { class: `edge-card ${cls}`, "data-edge-event": edge.on }, [
              lmn("div", { class: "edge-head" }, [
                lmn("span", { class: "edge-title" }, `${edge.on} -> ${edge.to}`),
                lmn("div", { class: "btn-row" }, [
                  lmn(
                    "span",
                    { class: `chip ${cls}` },
                    edge.passable
                      ? edge.waived.length > 0
                        ? `waived (${edge.waived.length})`
                        : "passable"
                      : "blocked",
                  ),
                  helpBtn(`edge:${edge.id}`, `Inspect ${edge.on} rule & gates`),
                ]),
              ]),
              lmn("div", { class: "edge-desc" }, edge.desc),
              edge.waived.length > 0
                ? lmn("div", { class: "edge-waived" }, `Waived gates: ${edge.waived.join(", ")}`)
                : "",
              edge.errors.length > 0
                ? lmn(
                    "ul",
                    { class: "err-list" },
                    edge.errors.map((err) =>
                      lmn("li", {}, [
                        lmn("code", {}, String(err.code ?? "ERR")),
                        ` ${String(err.msg?.[0] ?? "")}`,
                        err.hint ? lmn("div", { class: "err-hint" }, String(err.hint)) : "",
                      ]),
                    ),
                  )
                : "",
              lmn("div", { class: "edge-btns" }, [
                lmn(
                  "button",
                  {
                    type: "button",
                    class: "btn btn-sm",
                    disabled: !edge.passable,
                    "data-dry-event": edge.on,
                    do: ({ on }) => on("click", () => executeEvent(edge.on, true)),
                  },
                  "Dry-Run",
                ),
                lmn(
                  "button",
                  {
                    type: "button",
                    class: "btn btn-sm btn-primary",
                    disabled: !edge.passable,
                    "data-exec-event": edge.on,
                    do: ({ on }) => on("click", () => executeEvent(edge.on, false)),
                  },
                  "Execute",
                ),
              ]),
            ]);
          }),
        );
      }

      if (store.lastCheck) {
        const env = store.lastCheck.envelope;
        const ok = Boolean(env?.data);
        const passed = Array.isArray(env?.data?.passed) ? env.data.passed : [];
        const waived = Array.isArray(env?.data?.waived) ? env.data.waived : [];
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
                `OP_CHECK (${store.lastCheck.filters.join(", ") || "all"}): ${ok ? "PASS" : "FAIL"}`,
              ),
              ok
                ? lmn(
                    "div",
                    { class: "mono-xs" },
                    `passed=[${passed.join(", ")}]${waived.length ? ` waived=[${waived.join(", ")}]` : ""}`,
                  )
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

      if (store.aiSteps.length > 0) {
        aiBox.replaceChildren(
          ...store.aiSteps.map((s) =>
            lmn("div", { class: `ai-step is-${s.status}` }, [
              lmn("div", { class: "ai-step-title" }, s.title),
              lmn("div", { class: "ai-step-detail" }, s.detail),
            ]),
          ),
        );
      } else {
        aiBox.replaceChildren(
          lmn(
            "p",
            { class: "muted" },
            "Click Run AI SDR Turn to watch an agent hit policy gates, read ExertError.hint, and escalate.",
          ),
        );
      }
    });

    return lmn("div", { class: "pane-body" }, [
      lmn("div", { class: "sec-head" }, [lmn("h2", {}, "Deal State"), stateBadge]),
      statusBox,
      lmn("div", { class: "card" }, [
        lmn("div", { class: "sec-head" }, [
          lmn("span", { class: "sec-label" }, "Deal Inputs (Facts)"),
          lmn("span", { class: "muted mono-xs" }, "click ? on any knob"),
        ]),
        lmn("div", { class: "field-grid" }, [
          lmn("label", { class: "field" }, [
            lmn("span", { class: "lbl-row" }, ["Persona", helpBtn("fact:actor_role")]),
            roleSel,
          ]),
          lmn("label", { class: "field" }, [
            lmn("span", { class: "lbl-row" }, ["Credit", helpBtn("fact:credit_tier")]),
            creditSel,
          ]),
          lmn("label", { class: "field" }, [
            lmn("span", { class: "lbl-row" }, ["Region", helpBtn("fact:region")]),
            regionSel,
          ]),
        ]),
        lmn("label", { class: "range-row" }, [
          lmn("div", { class: "range-head" }, [
            lmn("span", { class: "lbl-row" }, ["ARR (USD)", helpBtn("fact:arr_usd")]),
            arrVal,
          ]),
          arrInput,
        ]),
        lmn("label", { class: "range-row" }, [
          lmn("div", { class: "range-head" }, [
            lmn("span", { class: "lbl-row" }, ["Discount", helpBtn("fact:discount_pct")]),
            discVal,
          ]),
          discInput,
        ]),
        lmn("div", { class: "check-toggles" }, [
          lmn("label", { class: "chk" }, [
            dpaInput,
            lmn("span", {}, "DPA Signed"),
            helpBtn("fact:dpa_signed"),
          ]),
          lmn("label", { class: "chk" }, [
            secInput,
            lmn("span", {}, "Security OK"),
            helpBtn("fact:security_ok"),
          ]),
          lmn("label", { class: "chk is-warn" }, [
            outageInput,
            lmn("span", {}, "Simulate Outage"),
            helpBtn("fact:sim_outage"),
          ]),
        ]),
      ]),
      lmn("div", { class: "sec-head" }, [lmn("h2", {}, "Available Actions (OP_PROBE)")]),
      actionsBox,
      lmn("details", { class: "card-details", "data-ref": "aiDetails" }, [
        lmn("summary", { class: "card-summary" }, [
          lmn("span", { class: "lbl-row sec-label" }, [
            lmn("span", { class: "card-caret" }, "▸"),
            "AI SDR Guardrail",
            helpBtn("feat:ai_sdr"),
          ]),
          lmn(
            "button",
            {
              type: "button",
              class: "btn btn-sm btn-accent",
              "data-ref": "runAiSdrBtn",
              do: ({ el, on }) =>
                on("click", (ev) => {
                  ev.preventDefault();
                  ev.stopPropagation();
                  const det = el.closest("details");
                  if (det) det.open = true;
                  runAiSdr();
                }),
            },
            "Run AI SDR Turn",
          ),
        ]),
        lmn("div", { class: "card-details-body" }, [aiBox]),
      ]),
      lmn("details", { class: "card-details", "data-ref": "auditDetails" }, [
        lmn("summary", { class: "card-summary" }, [
          lmn("span", { class: "lbl-row sec-label" }, [
            lmn("span", { class: "card-caret" }, "▸"),
            "Standalone Audit (OP_CHECK)",
            helpBtn("feat:op_check"),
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
                "data-check-filter": "tier=compliance",
                do: ({ on }) => on("click", () => runTagCheck(["tier=compliance"])),
              },
              "tier=compliance",
            ),
            lmn(
              "button",
              {
                type: "button",
                class: "btn btn-sm",
                "data-check-filter": "tier=finance",
                do: ({ on }) => on("click", () => runTagCheck(["tier=finance"])),
              },
              "tier=finance",
            ),
            lmn(
              "button",
              {
                type: "button",
                class: "btn btn-sm",
                "data-check-filter": "all",
                do: ({ on }) => on("click", () => runTagCheck(["@kind=gate"])),
              },
              "@kind=gate",
            ),
          ]),
          checkBox,
        ]),
      ]),
    ]);
  };

  /** @type {import("lmnop/layar").PaneMount} */
  const mountGraphPane = (ctx) => {
    const hostEl = lmn("div", {
      class: "graph-host",
      "data-ref": "graphHost",
      do: ({ on }) =>
        on("click", (ev) => {
          const nodeEl = ev.target instanceof Element ? ev.target.closest(".crm-gnode") : null;
          if (nodeEl instanceof HTMLElement) {
            ev.stopPropagation();
            const nid = nodeEl.dataset.nodeId ?? "";
            const nkind = nodeEl.dataset.kind ?? "state";
            if (nid) openTech(`node:${nkind}:${nid}`, nodeEl);
          }
        }),
    });
    const summaryEl = lmn("span", { class: "muted mono-xs" }, "");
    /** @type {import("lmnop/davis/vis/graph").VisGraphElement | null} */
    let graphVis = null;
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
        title: "Toggle Top-to-Bottom vs Left-to-Right layout",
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
      { type: "button", class: "btn btn-sm", do: ({ on }) => on("click", () => graphVis?.fit()) },
      "Fit",
    );

    ctx.bind(() => {
      void store.revision;
      btnFsa.classList.toggle("is-active", store.graphLayer === "fsa");
      btnAll.classList.toggle("is-active", store.graphLayer === "all");
      btnDir.textContent = store.graphDir;
      if (!store.rawCanon) return;
      const meta = parseCanonMeta(store.rawCanon);
      const inspectedKey = store.techSpecId?.startsWith("node:") ? store.techSpecId.slice(5) : null;
      const layout = buildCrmLayout(
        meta,
        store.currentState,
        store.probeEdges,
        store.graphLayer,
        store.graphDir,
        inspectedKey,
      );
      summaryEl.textContent = `${layout.nodes.length} nodes · ${layout.edges.length} edges`;
      if (!graphVis) {
        graphVis = graph(layout, {
          direction: store.graphDir,
          ariaLabel: "Deal-Desk FSA and Gate Topology",
          nodeTemplate: () => lmn("div", { "data-davis": "node" }),
          patchNode: patchGraphNode,
          signal: ctx.signal,
        });
        hostEl.replaceChildren(graphVis);
      } else {
        graphVis.data = layout;
      }
      if (!fittedOnce) {
        fittedOnce = true;
        requestAnimationFrame(() => graphVis?.fit());
      }
    });

    return lmn("div", { class: "pane-fill" }, [
      lmn("div", { class: "pane-toolbar" }, [
        lmn("span", { class: "sec-label" }, "Workflow Map (click node to inspect)"),
        lmn("div", { class: "btn-row" }, [summaryEl, btnFsa, btnAll, btnDir, btnFit]),
      ]),
      hostEl,
      lmn("div", { class: "legend-bar" }, [
        lmn("span", { class: "leg is-current" }, "Current"),
        lmn("span", { class: "leg is-passable" }, "✓ Passable"),
        lmn("span", { class: "leg is-waived" }, "⚠ Waived"),
        lmn("span", { class: "leg is-blocked" }, "✕ Blocked (gate)"),
        lmn("span", { class: "leg is-fault" }, "⚡ fault_to (crash)"),
      ]),
    ]);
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
    const tabLedger = lmn(
      "button",
      {
        type: "button",
        class: "btn btn-sm",
        do: ({ on }) =>
          on("click", () => {
            store.inspectorTab = "ledger";
            persistNow();
          }),
      },
      "Effects Ledger",
    );

    ctx.bind(() => {
      void store.revision;
      tabTrace.classList.toggle("is-active", store.inspectorTab === "trace");
      tabCanon.classList.toggle("is-active", store.inspectorTab === "canon");
      tabLedger.classList.toggle("is-active", store.inspectorTab === "ledger");

      const shaChanged = Boolean(
        store.baselineSha && store.fingerprint && store.fingerprint !== store.baselineSha,
      );
      if (store.loadError) {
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
            `Canon SHA changed: ${store.baselineSha.slice(0, 8)} -> ${store.fingerprint.slice(0, 8)} (applies to ALL deals)`,
          ),
          helpBtn("feat:sha"),
        );
      } else {
        shaStrip.className = "sha-strip";
        shaStrip.replaceChildren(
          lmn(
            "span",
            {},
            `Canon SHA: ${store.fingerprint ? store.fingerprint.slice(0, 8) : "..."} (base.jsonl)`,
          ),
          helpBtn("feat:sha"),
        );
      }

      overlayGrid.replaceChildren(
        ...OVERLAY_CATALOG.map((ov) => {
          const active = store.activeOverlays.includes(ov.id);
          return lmn("div", { class: `ov-wrap is-${ov.kind} ${active ? "is-on" : ""}` }, [
            lmn(
              "button",
              {
                type: "button",
                class: `ov-chip is-${ov.kind} ${active ? "is-on" : ""}`,
                "data-overlay-id": ov.id,
                "aria-pressed": String(active),
                title: ov.summary,
                do: ({ on }) => on("click", () => toggleOverlay(ov.id)),
              },
              [
                lmn("span", { class: "ov-label" }, ov.label),
                lmn("span", { class: "ov-sub" }, ov.summary),
              ],
            ),
            helpBtn(`overlay:${ov.id}`, `Inspect ${ov.label} overlay`),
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
            store.canonLines.map((ln) => {
              const isHi = store.highlightedLine === ln.composedLine;
              const shortFile = ln.file.replace(/\.jsonl$/, "");
              return lmn(
                "div",
                {
                  class: `canon-line ${isHi ? "is-highlight" : ""} ${ln.override ? "is-override" : ""}`,
                  "data-canon-line": String(ln.composedLine),
                },
                [
                  lmn("span", { class: "canon-gutter" }, `${shortFile}:${ln.fileLine}`),
                  lmn("code", { class: "canon-code" }, highlightJson(ln.text)),
                ],
              );
            }),
          ),
        );
      } else {
        tabContent.replaceChildren(
          store.ledger.length === 0
            ? lmn("p", { class: "muted" }, "No Phase-2 effects executed yet.")
            : lmn(
                "ul",
                { class: "ledger-list" },
                [...store.ledger]
                  .reverse()
                  .map((item) =>
                    lmn("li", { class: item.ok ? "is-ok" : "is-err" }, [
                      lmn("code", {}, item.id),
                      ` (${item.op}): ${item.summary}`,
                    ]),
                  ),
              ),
        );
      }
    });

    return lmn("div", { class: "pane-fill" }, [
      lmn("div", { class: "overlay-section" }, [
        lmn("div", { class: "sec-label" }, "Policy Rules (Overlays via OP_LOAD)"),
        overlayGrid,
        shaStrip,
      ]),
      lmn("div", { class: "pane-toolbar" }, [
        lmn("div", { class: "btn-row" }, [tabTrace, tabCanon, tabLedger]),
        lmn(
          "button",
          {
            type: "button",
            class: "btn btn-sm",
            do: ({ on }) =>
              on("click", () => {
                store.traces = [];
                store.revision += 1;
              }),
          },
          "Clear",
        ),
      ]),
      tabContent,
    ]);
  };

  const techPopover = lmn("aside", {
    class: "tech-popover",
    "data-ref": "techPopover",
    hidden: true,
    do: ({ on }) => on("click", (ev) => ev.stopPropagation()),
  });
  const coachCard = lmn("aside", { class: "coach-card", "data-ref": "coachCard", hidden: true });

  const metaBadge = lmn(
    "span",
    { class: "top-meta", "data-ref": "wasmMeta" },
    "loading exert.wasm...",
  );
  const simulateBtn = lmn(
    "button",
    {
      type: "button",
      class: "btn btn-sm btn-accent",
      "data-ref": "coachToggleBtn",
      do: ({ on }) =>
        on("click", () => {
          store.coachOpen = !store.coachOpen;
          persistNow();
          store.revision += 1;
        }),
    },
    "Simulate",
  );
  const themeBtn = lmn(
    "button",
    {
      type: "button",
      class: "btn btn-sm",
      do: ({ on }) =>
        on("click", () => {
          store.theme = store.theme === "dark" ? "light" : "dark";
          document.documentElement.setAttribute("data-theme", store.theme);
          persistNow();
        }),
    },
    "Theme",
  );
  const resetBtn = lmn(
    "button",
    {
      type: "button",
      class: "btn btn-sm",
      "data-ref": "resetBtn",
      do: ({ on }) => on("click", resetAll),
    },
    "Reset All",
  );

  op.bind(() => {
    void store.revision;
    if (store.bootError) metaBadge.textContent = "WASM boot failed";
    else if (!store.ready) metaBadge.textContent = "loading exert.wasm...";
    else {
      const kb = (store.wasmBytes / 1024).toFixed(1);
      const fp = store.fingerprint ? `sha=${store.fingerprint.slice(0, 8)}` : "load error";
      metaBadge.textContent = `exert v${store.version} · ABI v${store.abi} · ${kb} KiB · ${fp}`;
    }
    simulateBtn.classList.toggle("is-active", store.coachOpen);

    if (store.techSpecId && store.techAnchor) {
      const meta = parseCanonMeta(store.rawCanon);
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
              "aria-label": "Close technical inspector",
              do: ({ on }) => on("click", closeTech),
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

    if (store.coachOpen) {
      const coach = deriveCoachSummary({
        currentState: store.currentState,
        facts: store.facts,
        activeOverlays: store.activeOverlays,
        fingerprint: store.fingerprint,
        baselineSha: store.baselineSha,
        prevSha: store.prevSha,
        loadError: store.loadError,
        probeEdges: store.probeEdges,
      });
      coachCard.hidden = false;
      coachCard.replaceChildren(
        lmn("div", { class: "pop-head" }, [
          lmn("strong", {}, "CRM Business Coach"),
          lmn(
            "button",
            {
              type: "button",
              class: "pop-close",
              "aria-label": "Close business coach",
              do: ({ on }) =>
                on("click", () => {
                  store.coachOpen = false;
                  persistNow();
                  store.revision += 1;
                }),
            },
            "×",
          ),
        ]),
        lmn(
          "div",
          { class: "coach-scenarios" },
          BUSINESS_SCENARIOS.map((sc) =>
            lmn(
              "button",
              {
                type: "button",
                class: `btn btn-sm ${store.scenarioId === sc.id ? "is-active" : ""}`,
                "data-scenario-id": sc.id,
                title: sc.summary,
                do: ({ on }) => on("click", () => applyScenario(sc.id)),
              },
              sc.title,
            ),
          ),
        ),
        lmn("div", { class: `coach-status is-${coach.tone}`, "data-ref": "coachStatus" }, [
          lmn("div", { class: "coach-headline" }, coach.headline),
          lmn("div", { class: "coach-body" }, coach.body),
          lmn("div", { class: "coach-fork" }, [
            lmn("div", {}, coach.forkDeal),
            lmn("div", {}, coach.forkRule),
          ]),
          coach.quickActions.length > 0
            ? lmn(
                "div",
                { class: "btn-row coach-acts" },
                coach.quickActions.map((qa) =>
                  lmn(
                    "button",
                    {
                      type: "button",
                      class: `btn btn-sm ${qa.kind === "deal" ? "btn-primary" : "btn-accent"}`,
                      do: ({ on }) => on("click", () => runCoachAction(qa.action)),
                    },
                    qa.label,
                  ),
                ),
              )
            : "",
        ]),
        coach.shaChanged
          ? lmn("div", { class: "coach-sha", "data-ref": "coachShaBox" }, [
              lmn("strong", {}, "Canon SHA changed: "),
              lmn(
                "code",
                {},
                `${store.baselineSha.slice(0, 8)} -> ${store.fingerprint.slice(0, 8)}`,
              ),
              lmn(
                "div",
                { class: "muted" },
                "Rule overlays change the compiled canon SHA and apply to ALL deals, not just this quote.",
              ),
            ])
          : "",
      );
    } else {
      coachCard.hidden = true;
    }
  });

  document.addEventListener("click", () => closeTech());
  document.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape") closeTech();
  });

  const stage = lay(
    {
      views: {
        desk: {
          deal: { size: "360px", min: 280 },
          graph: { split: "right", of: "deal", ratio: 0.5, min: 320 },
          inspector: { split: "right", of: "graph", ratio: 0.64, min: 300 },
        },
      },
      panes: {
        deal: { mount: mountDealPane },
        graph: { mount: mountGraphPane },
        inspector: { mount: mountInspectorPane },
      },
    },
    {},
    { view: "desk", fit: "contain" },
  );

  root.replaceChildren(
    lmn("header", { class: "topbar" }, [
      lmn("div", { class: "brand" }, [
        brandMark(),
        lmn("strong", {}, "exert"),
        lmn("span", { class: "brand-sub" }, "CRM Deal-Desk"),
      ]),
      lmn("div", { class: "top-right" }, [metaBadge, simulateBtn, themeBtn, resetBtn]),
    ]),
    lmn("main", { class: "stage-wrap" }, [stage]),
    techPopover,
    coachCard,
  );

  try {
    const fileList = ["base.jsonl", ...OVERLAY_CATALOG.map((o) => o.file)];
    const [wasm, fetchedRules] = await Promise.all([
      loadExertWasm(
        document.getElementById("app")?.dataset.wasmUrl?.trim()
          ? [document.getElementById("app")?.dataset.wasmUrl?.trim() ?? "../../exert.wasm"]
          : ["../../exert.wasm", "../exert.wasm", "./exert.wasm"],
      ),
      Promise.all(
        fileList.map(async (name) => {
          const res = await fetch(`./rules/${name}`);
          if (!res.ok) throw new Error(`Failed to fetch ./rules/${name} (HTTP ${res.status})`);
          return /** @type {const} */ ([name, await res.text()]);
        }),
      ),
    ]);
    for (const [name, text] of fetchedRules) ruleFiles.set(name, text);

    client = createExertClient(wasm.instance, (entry) => {
      if (!recordTraces) return;
      store.traces = [...store.traces.slice(-79), entry];
    });
    const abiRes = client.abiVersion();
    store.abi = Number(abiRes?.data?.abi ?? 0);
    store.version = String(abiRes?.data?.version ?? "");
    store.wasmBytes = wasm.byteLength;
    store.wasmSource = wasm.sourceLabel;

    recordTraces = false;
    const baseProbe = client.load(
      composeCanonWithMap([{ file: "base.jsonl", content: ruleFiles.get("base.jsonl") ?? "" }])
        .text,
    );
    store.baselineSha = String(baseProbe?.data?.fingerprint ?? "");
    recordTraces = true;

    store.ready = true;
    reloadCanon();
  } catch (err) {
    store.bootError = err instanceof Error ? err.message : String(err);
    store.revision += 1;
  }
}

boot();
