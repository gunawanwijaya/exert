// @ts-check
import { ring } from "lmnop/davis/da/ring";
import { area } from "lmnop/davis/vis/area";
import { inspect as inspectGov } from "lmnop/davis/vis/gov";
import { graph } from "lmnop/davis/vis/graph";
import { line } from "lmnop/davis/vis/line";
import { lmn } from "lmnop/lmn";
import { op } from "lmnop/op";
import { buildGraphLayout, indexCanonGraph } from "../graph.js";
import {
  computeLineDiff,
  diffInlineSpan,
  formatLineNo,
  highlightCanonBuffer,
  highlightJson,
  validateCanonLines,
} from "../highlight.js";
import { icon } from "../icons.js";
import { mountExplorerPane } from "./explorer.js";

const WORKBENCH_TABS = [
  { id: "editor", label: "Editor", ic: "code" },
  { id: "graph", label: "Graph", ic: "graph" },
  { id: "fsa", label: "FSA", ic: "state" },
  { id: "sim", label: "MCP", ic: "terminal" },
  { id: "files", label: "Files", ic: "folder" },
  { id: "otel", label: "OTel", ic: "pulse" },
];

// Persistent OTel time-series rings survive tab switches cleanly
const otelLatRing = ring(128, ["t", "ms"], { timeUnit: "ms" });
const otelRateRing = ring(128, ["t", "lo", "hi"], { timeUnit: "ms" });
let otelLastSeq = 0;
let otelLastTs = 0;

/**
 * Format epoch milliseconds as compact HH:MM:SS for Grafana-style time-series axes.
 * @param {number} ms
 */
function formatClockX(ms) {
  if (!Number.isFinite(ms)) return "—";
  const d = new Date(ms);
  const pad = (/** @type {number} */ n) => String(n).padStart(2, "0");
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

/**
 * Build the shared workbench tab bar header for every top-right Layar pane.
 * @param {import("lmnop/layar").PaneContext<any, any>} ctx
 */
function makeTabBar(ctx) {
  /** @type {Map<string, HTMLElement>} */
  const tabBtns = new Map();
  const tabBar = lmn(
    "div",
    { class: "tabs" },
    WORKBENCH_TABS.map((t) => {
      const btn = lmn(
        "button",
        {
          type: "button",
          class: "tab",
          "data-tab": t.id,
          "data-ref": `tab${t.id[0].toUpperCase()}${t.id.slice(1)}`,
          do: ({ on }) => {
            on("click", () => {
              ctx.scope.setActiveTab?.(t.id);
            });
          },
        },
        [lmn("span", { class: "icon-slot" }, [icon(t.ic)]), t.label],
      );
      tabBtns.set(t.id, btn);
      return btn;
    }),
  );

  ctx.bind(() => {
    const active = String(ctx.scope.activeTab ?? "editor");
    for (const [id, btn] of tabBtns) {
      btn.classList.toggle("active", id === active);
    }
  });

  return lmn("div", { class: "pane-head unified-head" }, [tabBar]);
}

/**
 * Render inline-highlighted diff rows between saved and draft canon.
 * @param {HTMLElement} host
 * @param {string} saved
 * @param {string} draft
 */
function renderDiffView(host, saved, draft) {
  const diff = computeLineDiff(saved, draft);
  /** @type {Node[]} */
  const rows = [];
  for (const lineItem of diff.lines) {
    if (lineItem.kind === "mod" && lineItem.oldText !== undefined) {
      const span = diffInlineSpan(lineItem.oldText, lineItem.text);
      rows.push(
        lmn("div", { class: "diff-line diff-del" }, [
          lmn("span", null, `:${lineItem.lineNo}`),
          lmn("span", null, "-"),
          lmn("span", null, [
            span.prefix,
            lmn("span", { class: "diff-del-hl" }, span.delMid),
            span.suffix,
          ]),
        ]),
      );
      rows.push(
        lmn("div", { class: "diff-line diff-add" }, [
          lmn("span", null, `:${lineItem.lineNo}`),
          lmn("span", null, "+"),
          lmn("span", null, [
            span.prefix,
            lmn("span", { class: "diff-add-hl" }, span.addMid),
            span.suffix,
          ]),
        ]),
      );
    } else {
      const cls =
        lineItem.kind === "add" ? "diff-add" : lineItem.kind === "del" ? "diff-del" : "diff-ctx";
      const prefix = lineItem.kind === "add" ? "+" : lineItem.kind === "del" ? "-" : " ";
      rows.push(
        lmn("div", { class: `diff-line ${cls}` }, [
          lmn("span", null, `:${lineItem.lineNo}`),
          lmn("span", null, prefix),
          lmn("span", null, lineItem.text),
        ]),
      );
    }
  }
  host.replaceChildren(...rows);
}

/**
 * Convert scope.activeTags record into Map<string, Set<string>>.
 * @param {Record<string, string[]>} rawTags
 */
function toActiveTagMap(rawTags) {
  /** @type {Map<string, Set<string>>} */
  const map = new Map();
  for (const [k, vs] of Object.entries(rawTags ?? {})) {
    if (Array.isArray(vs) && vs.length > 0) {
      map.set(k, new Set(vs));
    }
  }
  return map;
}

/**
 * Top-right pane for Editor view: Tab bar + JSONL syntax editor / diff viewer.
 * @param {import("lmnop/layar").PaneContext<any, any>} ctx
 */
export function mountEditorCodePane(ctx) {
  const gutterEl = lmn("div", {
    class: "editor-gutter",
    "aria-hidden": "true",
    "data-ref": "editorGutter",
  });
  const highlightEl = lmn("pre", {
    class: "code-layer json-view",
    "aria-hidden": "true",
    "data-ref": "editorHighlight",
  });
  const codeInput = /** @type {HTMLTextAreaElement} */ (
    lmn("textarea", {
      class: "code-input",
      spellcheck: "false",
      "aria-label": "Canon JSONL Editor",
      name: "canon_editor",
      "data-ref": "editor",
      do: ({ el, on }) => {
        const ta = /** @type {HTMLTextAreaElement} */ (el);
        on("input", () => {
          ctx.scope.content = ta.value;
        });
        on("scroll", () => {
          highlightEl.scrollTop = ta.scrollTop;
          highlightEl.scrollLeft = ta.scrollLeft;
          gutterEl.scrollTop = ta.scrollTop;
        });
        on("click", () => {
          const before = ta.value.slice(0, ta.selectionStart ?? 0);
          ctx.scope.selectedLine = before.split("\n").length - 1;
        });
        on("keyup", () => {
          const before = ta.value.slice(0, ta.selectionStart ?? 0);
          ctx.scope.selectedLine = before.split("\n").length - 1;
        });
      },
    })
  );
  const editorShell = lmn("div", { class: "editor-shell", "data-ref": "editorShell" }, [
    gutterEl,
    lmn("div", { class: "code-stack" }, [highlightEl, codeInput]),
  ]);
  const diffHost = lmn("div", { class: "diff-view", "data-ref": "diffHost", hidden: true });

  const syncGutterHeights = () => {
    const wrapped = Boolean(ctx.scope.wrapLines);
    const codeLines = highlightEl.children;
    const gutterRows = gutterEl.children;
    const count = Math.min(codeLines.length, gutterRows.length);
    for (let i = 0; i < count; i++) {
      const gRow = /** @type {HTMLElement} */ (gutterRows[i]);
      if (!wrapped) {
        if (gRow.style.height) gRow.style.height = "";
      } else {
        const h = /** @type {HTMLElement} */ (codeLines[i]).offsetHeight;
        const nextH = h > 0 ? `${h}px` : "";
        if (gRow.style.height !== nextH) gRow.style.height = nextH;
      }
    }
    highlightEl.scrollTop = codeInput.scrollTop;
    highlightEl.scrollLeft = codeInput.scrollLeft;
    gutterEl.scrollTop = codeInput.scrollTop;
  };

  if (typeof ResizeObserver !== "undefined") {
    const ro = new ResizeObserver(() => {
      syncGutterHeights();
    });
    ro.observe(highlightEl);
    ctx.signal.addEventListener("abort", () => ro.disconnect());
  }

  /** @type {string | null} */
  let lastHighlightRaw = null;
  /** @type {string | null} */
  let lastGutterSig = null;
  let lastWrap = false;

  ctx.bind(() => {
    const raw = String(ctx.scope.content ?? "");
    const saved = String(ctx.scope.savedContent ?? "");
    const selectedLine = Number(ctx.scope.selectedLine ?? 0);
    const wrapLines = Boolean(ctx.scope.wrapLines);
    const showDiff = Boolean(ctx.scope.showDiff);

    if (codeInput.value !== raw) codeInput.value = raw;
    editorShell.classList.toggle("is-wrap", wrapLines);

    const diff = computeLineDiff(saved, raw);
    const hasDiff = diff.added + diff.removed + diff.modified > 0;
    editorShell.hidden = showDiff && hasDiff;
    diffHost.hidden = !(showDiff && hasDiff);
    if (showDiff && hasDiff) {
      renderDiffView(diffHost, saved, raw);
    }

    const lines = raw.split("\n");
    if (raw !== lastHighlightRaw) {
      lastHighlightRaw = raw;
      highlightEl.replaceChildren(highlightCanonBuffer(raw, selectedLine));
    } else {
      const codeLines = highlightEl.children;
      for (let i = 0; i < codeLines.length; i++) {
        codeLines[i].classList.toggle("active-line", i === selectedLine);
      }
    }

    const gutterSig = `${lines.length}|${[...diff.editedIndices].sort((a, b) => a - b).join(",")}`;
    if (gutterSig !== lastGutterSig) {
      lastGutterSig = gutterSig;
      const rows = lines.map((_, idx) => {
        const mark = diff.editedIndices.has(idx)
          ? lmn("span", { class: "gutter-mark" }, [icon("diamond")])
          : lmn("span", { class: "gutter-mark" });
        return lmn("div", { class: idx === selectedLine ? "gutter-row active" : "gutter-row" }, [
          mark,
          String(idx + 1),
        ]);
      });
      gutterEl.replaceChildren(...rows);
      requestAnimationFrame(syncGutterHeights);
    } else {
      const rows = gutterEl.children;
      for (let i = 0; i < rows.length; i++) {
        rows[i].classList.toggle("active", i === selectedLine);
      }
      if (wrapLines !== lastWrap) {
        requestAnimationFrame(syncGutterHeights);
      }
    }
    lastWrap = wrapLines;
  });

  return lmn("div", { class: "pane-fill", "data-ref": "panelEditor" }, [
    makeTabBar(ctx),
    editorShell,
    diffHost,
  ]);
}

/**
 * Bottom-right pane for Editor view: Wrap/Diagnostics/Diff/Revert bar + formatted row preview.
 * @param {import("lmnop/layar").PaneContext<any, any>} ctx
 */
export function mountEditorPreviewPane(ctx) {
  const diagSummary = lmn("span", { "data-ref": "diagSummary" }, "Schema valid");
  const selectedLineLabel = lmn("span", { class: "fp", "data-ref": "selectedLineLabel" }, ":1");
  const wrapBtn = lmn(
    "button",
    {
      type: "button",
      class: "toggle-pill",
      "aria-pressed": "false",
      "data-ref": "wrapBtn",
      do: ({ on }) => {
        on("click", () => {
          ctx.scope.wrapLines = !ctx.scope.wrapLines;
        });
      },
    },
    [lmn("span", { class: "icon-slot" }, [icon("wrap")]), "Wrap"],
  );
  const diffToggleBtn = lmn(
    "button",
    {
      type: "button",
      class: "toggle-pill",
      "aria-pressed": "false",
      "data-ref": "diffToggleBtn",
      hidden: true,
      do: ({ on }) => {
        on("click", () => {
          ctx.scope.showDiff = !ctx.scope.showDiff;
        });
      },
    },
    [lmn("span", { class: "icon-slot" }, [icon("diff")]), "Diff"],
  );
  const revertBtn = lmn(
    "button",
    {
      type: "button",
      class: "mini",
      "data-ref": "revertBtn",
      hidden: true,
      do: ({ on }) => {
        on("click", () => {
          ctx.scope.content = ctx.scope.savedContent;
          ctx.scope.showDiff = false;
        });
      },
    },
    "Revert All",
  );
  const rowPreview = lmn("pre", { class: "out json-view pane-scroll", "data-ref": "rowPreview" });

  ctx.bind(() => {
    const raw = String(ctx.scope.content ?? "");
    const saved = String(ctx.scope.savedContent ?? "");
    const selectedLine = Number(ctx.scope.selectedLine ?? 0);
    const wrapLines = Boolean(ctx.scope.wrapLines);
    const showDiff = Boolean(ctx.scope.showDiff);

    wrapBtn.setAttribute("aria-pressed", String(wrapLines));
    wrapBtn.classList.toggle("active", wrapLines);

    const diff = computeLineDiff(saved, raw);
    const hasDiff = diff.added + diff.removed + diff.modified > 0;
    diffToggleBtn.hidden = !hasDiff;
    revertBtn.hidden = !hasDiff;
    diffToggleBtn.setAttribute("aria-pressed", String(showDiff && hasDiff));
    diffToggleBtn.classList.toggle("active", showDiff && hasDiff);

    const lines = raw.split("\n");
    const diags = validateCanonLines(raw);
    diagSummary.textContent = diags.length === 0 ? "Schema valid" : `${diags.length} diagnostic(s)`;
    diagSummary.className = diags.length === 0 ? "status-ok" : "status-err";

    selectedLineLabel.textContent = formatLineNo(selectedLine + 1, lines.length);
    const lineText = lines[selectedLine] ?? "";
    try {
      const pretty = JSON.stringify(JSON.parse(lineText), null, 2);
      rowPreview.replaceChildren(highlightJson(pretty));
    } catch {
      rowPreview.textContent = lineText || "// empty line";
    }
  });

  return lmn("div", { class: "pane-fill" }, [
    lmn("div", { class: "sub-head is-pane-top" }, [
      lmn("div", { class: "head-left" }, [wrapBtn, diagSummary]),
      lmn("div", { class: "head-right" }, [diffToggleBtn, revertBtn, selectedLineLabel]),
    ]),
    rowPreview,
  ]);
}

/**
 * Right pane for Graph view: Tab bar + layer filters + native lmnop/davis/vis/graph.
 * @param {import("lmnop/layar").PaneContext<any, any>} ctx
 */
export function mountGraphPane(ctx) {
  const graphSummary = lmn("span", { class: "fp", "data-ref": "graphSummary" }, "0 nodes");
  const graphInspect = lmn(
    "span",
    { class: "fp", "data-ref": "graphInspect" },
    "Click a node to inspect · click (n)/(m) ports to collapse or expand branches",
  );
  /** @param {"in" | "out"} dir @param {string} key */
  const togglePort = (dir, key) => {
    const field = dir === "in" ? "collapsedIn" : "collapsedOut";
    const next = new Set(ctx.scope[field] ?? []);
    if (next.has(key)) next.delete(key);
    else next.add(key);
    ctx.scope[field] = next;
  };
  const graphHost = lmn("div", {
    class: "graph-canvas-host",
    "data-ref": "graphHost",
    do: ({ on }) => {
      on("click", (ev) => {
        const target = /** @type {HTMLElement | null} */ (ev.target);
        const portBtn = target?.closest?.("[data-port-dir]");
        if (portBtn) {
          ev.stopPropagation();
          const dir = portBtn.getAttribute("data-port-dir") === "in" ? "in" : "out";
          const key = portBtn.getAttribute("data-port-key") ?? "";
          if (key) togglePort(dir, key);
          return;
        }
        const nodeEl = target?.closest?.("[data-key]");
        if (!nodeEl) return;
        const key = nodeEl.getAttribute("data-key") ?? "";
        const lineIdx = Number(nodeEl.getAttribute("data-line") ?? -1);
        const tags = nodeEl.getAttribute("data-tags") ?? "";
        const st = nodeEl.getAttribute("data-status") ?? "";
        ctx.scope.selectedNodeKey = key;
        if (lineIdx >= 0) ctx.scope.selectedLine = lineIdx;
        graphInspect.textContent = [key, tags ? `[${tags}]` : "", st ? `status:${st}` : ""]
          .filter(Boolean)
          .join(" · ");
      });
    },
  });

  /** @type {ReturnType<typeof graph> | null} */
  let graphVis = null;
  let fittedOnce = false;
  ctx.signal.addEventListener("abort", () => {
    graphVis?.dispose();
    graphVis = null;
  });

  /** @type {Map<string, HTMLElement>} */
  const layerBtns = new Map();
  const fullGraphBtn = lmn(
    "button",
    {
      type: "button",
      class: "toggle-pill",
      "aria-pressed": "false",
      "data-ref": "graphFullBtn",
      title: "Show all redundant transitive edge -> gate arrows",
      do: ({ on }) => {
        on("click", () => {
          ctx.scope.showFullGraph = !ctx.scope.showFullGraph;
        });
      },
    },
    "Full",
  );
  const orphansBtn = lmn(
    "button",
    {
      type: "button",
      class: "toggle-pill",
      "aria-pressed": "false",
      "data-ref": "graphOrphansBtn",
      title: "Show unreferenced facts/orphans",
      do: ({ on }) => {
        on("click", () => {
          ctx.scope.showGraphOrphans = !ctx.scope.showGraphOrphans;
        });
      },
    },
    "Orphans",
  );
  const expandAllBtn = lmn(
    "button",
    {
      type: "button",
      class: "mini",
      "data-ref": "graphExpandAllBtn",
      hidden: true,
      do: ({ on }) => {
        on("click", () => {
          ctx.scope.collapsedIn = new Set();
          ctx.scope.collapsedOut = new Set();
        });
      },
    },
    "Expand All",
  );
  const graphFilterBar = lmn("div", { class: "head-left", "data-ref": "graphFilterBar" }, [
    ...["all", "fsa", "dag", "rbac"].map((layer) => {
      const btn = lmn(
        "button",
        {
          type: "button",
          class: "toggle-pill",
          "data-layer": layer,
          "aria-pressed": String(layer === "all"),
          do: ({ on }) => {
            on("click", () => {
              ctx.scope.graphLayer = layer;
            });
          },
        },
        layer.toUpperCase(),
      );
      layerBtns.set(layer, btn);
      return btn;
    }),
    orphansBtn,
    fullGraphBtn,
    expandAllBtn,
  ]);
  const graphCheckBtn = lmn(
    "button",
    {
      type: "button",
      class: "primary mini",
      "data-ref": "graphCheckBtn",
      do: ({ on }) => {
        on("click", () => {
          ctx.scope.triggerCheck?.();
        });
      },
    },
    [lmn("span", { class: "icon-slot" }, [icon("play")]), "Run Check"],
  );
  const graphFitBtn = lmn(
    "button",
    {
      type: "button",
      class: "mini",
      "data-ref": "graphFitBtn",
      do: ({ on }) => {
        on("click", () => {
          graphVis?.fit();
        });
      },
    },
    "Fit",
  );

  /**
   * Patch a graph pill node with (n) left input port, kind icon + label, and (m) right output port.
   * @param {Element} el
   * @param {import("lmnop/davis/da/topology").PositionedNode} node
   */
  const patchGraphNode = (el, node) => {
    const attrs = node.attrs ?? {};
    const kind = String(attrs["data-kind"] ?? "unknown");
    const key = String(attrs["data-key"] ?? node.id);
    const inCount = Number(attrs["data-in"] ?? 0);
    const outCount = Number(attrs["data-out"] ?? 0);
    const inCol = String(attrs["data-in-collapsed"] ?? "0") === "1";
    const outCol = String(attrs["data-out-collapsed"] ?? "0") === "1";
    const st = String(attrs["data-status"] ?? "");
    const enabled = String(attrs["data-enabled"] ?? "1") === "1";
    const labelText = String(node.label ?? node.id);
    const sig = `${kind}|${labelText}|${inCount}|${outCount}|${inCol}|${outCol}|${st}|${enabled}`;
    if (el.getAttribute("data-render-sig") === sig) return;
    el.setAttribute("data-render-sig", sig);

    /** @type {Node[]} */
    const kids = [];
    if (inCount > 0) {
      kids.push(
        lmn(
          "button",
          {
            type: "button",
            class: `gnode-port is-in${inCol ? " is-collapsed" : ""}`,
            "data-port-dir": "in",
            "data-port-key": key,
            title: inCol ? `Expand ${inCount} upstream` : `Collapse ${inCount} upstream`,
          },
          inCol ? `+${inCount}` : String(inCount),
        ),
      );
    }

    /** @type {Node[]} */
    const mainKids = [
      lmn("span", { class: "gnode-icon icon-slot" }, [icon(kind)]),
      lmn("span", { class: "gnode-label" }, labelText),
    ];
    if (st === "pass") {
      mainKids.push(lmn("span", { class: "gnode-badge is-pass", title: "passed" }, "✓"));
    } else if (st === "fail") {
      mainKids.push(lmn("span", { class: "gnode-badge is-fail", title: "failed" }, "!"));
    } else if (st === "waived") {
      mainKids.push(lmn("span", { class: "gnode-badge is-waived", title: "waived" }, "◆"));
    } else if (!enabled) {
      mainKids.push(lmn("span", { class: "gnode-badge is-off", title: "disabled" }, "⊘"));
    }
    kids.push(lmn("span", { class: "gnode-main" }, mainKids));

    if (outCount > 0) {
      kids.push(
        lmn(
          "button",
          {
            type: "button",
            class: `gnode-port is-out${outCol ? " is-collapsed" : ""}`,
            "data-port-dir": "out",
            "data-port-key": key,
            title: outCol ? `Expand ${outCount} downstream` : `Collapse ${outCount} downstream`,
          },
          outCol ? `+${outCount}` : String(outCount),
        ),
      );
    }
    el.replaceChildren(...kids);
  };

  ctx.bind(() => {
    const raw = String(ctx.scope.content ?? "");
    const graphLayer = /** @type {"all" | "fsa" | "dag" | "rbac"} */ (
      ctx.scope.graphLayer ?? "all"
    );
    const showOrphans = Boolean(ctx.scope.showGraphOrphans);
    const showFull = Boolean(ctx.scope.showFullGraph);
    const collapsedIn = /** @type {Set<string>} */ (ctx.scope.collapsedIn ?? new Set());
    const collapsedOut = /** @type {Set<string>} */ (ctx.scope.collapsedOut ?? new Set());
    const selectedNodeKey = /** @type {string | null} */ (ctx.scope.selectedNodeKey ?? null);
    const activeTagMap = toActiveTagMap(ctx.scope.activeTags ?? {});
    const gateStatus = /** @type {Map<string, "pass" | "fail" | "waived">} */ (
      ctx.scope.gateStatus ?? new Map()
    );

    for (const [id, btn] of layerBtns) {
      btn.classList.toggle("active", id === graphLayer);
      btn.setAttribute("aria-pressed", String(id === graphLayer));
    }
    orphansBtn.classList.toggle("active", showOrphans);
    orphansBtn.setAttribute("aria-pressed", String(showOrphans));
    fullGraphBtn.classList.toggle("active", showFull);
    fullGraphBtn.setAttribute("aria-pressed", String(showFull));
    expandAllBtn.hidden = collapsedIn.size === 0 && collapsedOut.size === 0;

    const index = indexCanonGraph(raw);
    const built = buildGraphLayout(index, {
      layer: graphLayer,
      activeTags: activeTagMap,
      gateStatus,
      selectedKey: selectedNodeKey,
      includeOrphans: showOrphans,
      transitiveReduce: !showFull,
      collapsedIn,
      collapsedOut,
    });
    graphSummary.textContent =
      activeTagMap.size > 0
        ? `${built.matchedNodes} / ${built.visibleNodes} spotlighted`
        : `${built.visibleNodes} / ${built.totalNodes} nodes`;
    if (!graphVis) {
      graphVis = graph(built.layout, {
        direction: "LR",
        ariaLabel: "Exert Canon DAG & FSA Graph",
        nodeTemplate: () => lmn("div", { "data-davis": "node" }),
        patchNode: patchGraphNode,
        signal: ctx.signal,
      });
      if (!fittedOnce) {
        fittedOnce = true;
        graphHost.classList.add("is-fitting");
        graphHost.replaceChildren(graphVis);
        requestAnimationFrame(() => {
          graphVis?.fit();
          requestAnimationFrame(() => {
            graphHost.classList.remove("is-fitting");
          });
        });
      } else {
        graphHost.replaceChildren(graphVis);
      }
    } else {
      graphVis.data = built.layout;
    }
  });

  return lmn("div", { class: "pane-fill", "data-ref": "panelGraph" }, [
    makeTabBar(ctx),
    lmn("div", { class: "sub-head" }, [
      graphFilterBar,
      lmn("div", { class: "head-right" }, [graphSummary, graphCheckBtn, graphFitBtn]),
    ]),
    graphHost,
    lmn("div", { class: "sub-head" }, [graphInspect]),
  ]);
}

/**
 * Right pane for FSA view: Tab bar + quick edge chips + Probe/Step form + JSON output.
 * @param {import("lmnop/layar").PaneContext<any, any>} ctx
 */
export function mountFsaPane(ctx) {
  const client = /** @type {ReturnType<import("../client.js").createClient>} */ (ctx.scope.client);
  const fsaChips = lmn("div", { class: "fsa-chips", "data-ref": "fsaChips" });
  const fsaState = /** @type {HTMLInputElement} */ (
    lmn("input", {
      type: "text",
      placeholder: "state (e.g. dev)",
      "aria-label": "FSA state",
      required: true,
      name: "fsa_state",
      "data-ref": "fsaState",
      value: String(ctx.scope.fsaState ?? ""),
      do: ({ el, on }) => {
        on("input", () => {
          ctx.scope.fsaState = /** @type {HTMLInputElement} */ (el).value;
        });
      },
    })
  );
  const fsaEvent = /** @type {HTMLInputElement} */ (
    lmn("input", {
      type: "text",
      placeholder: "event (optional for probe)",
      "aria-label": "FSA event",
      name: "fsa_event",
      "data-ref": "fsaEvent",
      value: String(ctx.scope.fsaEvent ?? ""),
      do: ({ el, on }) => {
        on("input", () => {
          ctx.scope.fsaEvent = /** @type {HTMLInputElement} */ (el).value;
        });
      },
    })
  );
  const fsaFacts = /** @type {HTMLInputElement} */ (
    lmn("input", {
      type: "text",
      value: String(ctx.scope.fsaFacts ?? "{}"),
      "aria-label": "FSA facts JSON",
      name: "fsa_facts",
      "data-ref": "fsaFacts",
      do: ({ el, on }) => {
        on("input", () => {
          ctx.scope.fsaFacts = /** @type {HTMLInputElement} */ (el).value;
        });
      },
    })
  );
  const dryRunBtn = lmn(
    "button",
    {
      type: "button",
      class: `toggle-pill${ctx.scope.fsaDryRun ? " active" : ""}`,
      "aria-pressed": String(Boolean(ctx.scope.fsaDryRun)),
      "data-ref": "dryRun",
      do: ({ el, on }) => {
        on("click", () => {
          const next = el.getAttribute("aria-pressed") !== "true";
          ctx.scope.fsaDryRun = next;
          el.setAttribute("aria-pressed", String(next));
          el.classList.toggle("active", next);
        });
      },
    },
    "dry-run",
  );
  const fsaOut = lmn("pre", { class: "out json-view fsa-out", "data-ref": "fsaOut" });

  /** @param {"probe" | "step"} mode */
  const runFsa = async (mode) => {
    const state = fsaState.value.trim();
    const event = fsaEvent.value.trim();
    if (!state) return;
    /** @type {Record<string, unknown>} */
    let facts = {};
    try {
      const parsed = JSON.parse(fsaFacts.value.trim() || "{}");
      if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
        throw new Error("facts must be a JSON object");
      }
      facts = parsed;
    } catch (err) {
      const msg = JSON.stringify({ errors: [{ code: "E_BAD_JSON", msg: [String(err)] }] }, null, 2);
      ctx.scope.fsaOutText = msg;
      return;
    }
    ctx.scope.fsaOutText = "// running…";
    await op({ key: "fsa-run", signal: ctx.signal }, async (o) => {
      try {
        const res =
          mode === "probe"
            ? await client.runProbe({ state, event: event || undefined, facts }, o.signal)
            : await client.runStep(
                { state, event, facts, dry_run: dryRunBtn.getAttribute("aria-pressed") === "true" },
                o.signal,
              );
        ctx.scope.fsaOutText = JSON.stringify(res, null, 2);
        ctx.scope.refreshOtel?.();
      } catch (err) {
        if (err instanceof Error && err.name === "AbortError") return;
        ctx.scope.fsaOutText = JSON.stringify(
          { errors: [{ code: "E_HTTP", msg: [String(err)] }] },
          null,
          2,
        );
      }
    });
  };

  const fsaForm = lmn(
    "form",
    {
      class: "fsa-bar",
      "data-ref": "fsaForm",
      do: ({ on }) => {
        on("submit", (ev) => {
          ev.preventDefault();
          void runFsa("probe");
        });
      },
    },
    [
      fsaState,
      fsaEvent,
      fsaFacts,
      dryRunBtn,
      lmn("button", { type: "submit", "data-ref": "probeBtn" }, "Probe"),
      lmn(
        "button",
        {
          type: "button",
          class: "primary",
          "data-ref": "stepBtn",
          do: ({ on }) => {
            on("click", () => {
              void runFsa("step");
            });
          },
        },
        "Step",
      ),
    ],
  );

  ctx.bind(() => {
    const raw = String(ctx.scope.content ?? "");
    const lines = raw.split("\n");
    /** @type {Node[]} */
    const chips = [];
    for (const ln of lines) {
      const trimmed = ln.trim();
      if (!trimmed) continue;
      try {
        const rec = JSON.parse(trimmed);
        if (rec.kind === "edge" && rec.enabled !== false && rec.from && rec.on) {
          chips.push(
            lmn(
              "button",
              {
                type: "button",
                class: "toggle-pill fsa-chip",
                do: ({ on }) => {
                  on("click", () => {
                    fsaState.value = String(rec.from);
                    fsaEvent.value = String(rec.on);
                    ctx.scope.fsaState = fsaState.value;
                    ctx.scope.fsaEvent = fsaEvent.value;
                  });
                },
              },
              `${rec.from} · ${rec.on}`,
            ),
          );
        }
      } catch {
        // ignore invalid lines
      }
    }
    fsaChips.replaceChildren(...chips);

    const outText = String(ctx.scope.fsaOutText ?? "");
    if (outText.startsWith("{") || outText.startsWith("[")) {
      fsaOut.replaceChildren(highlightJson(outText));
    } else {
      fsaOut.textContent = outText;
    }
  });

  return lmn("div", { class: "pane-fill", "data-ref": "panelFsa" }, [
    makeTabBar(ctx),
    fsaChips,
    fsaForm,
    fsaOut,
  ]);
}

/**
 * Top-right pane for MCP view: Tab bar + tool selector + JSON arguments editor.
 * @param {import("lmnop/layar").PaneContext<any, any>} ctx
 */
export function mountMcpArgsPane(ctx) {
  const client = /** @type {ReturnType<import("../client.js").createClient>} */ (ctx.scope.client);
  const simLatency = lmn("span", { class: "fp", "data-ref": "simLatency" }, "");
  const simBadge = lmn("span", { class: "badge", "data-ref": "simBadge" }, "ready");
  const simToolPills = lmn("div", { class: "tool-pills", "data-ref": "simToolPills" });
  const simToolDesc = lmn(
    "p",
    { class: "tool-desc muted", "data-ref": "simToolDesc" },
    "Select an MCP tool pill above to inspect and invoke.",
  );
  const simArgDiag = lmn("span", { class: "fp", "data-ref": "simArgDiag" }, "valid JSON");
  const simArgHighlight = lmn("pre", {
    class: "code-layer json-view",
    "aria-hidden": "true",
    "data-ref": "simArgHighlight",
  });
  const initArgs = String(ctx.scope.mcpArgs ?? "{}");
  /** @param {string} val */
  const syncArgView = (val) => {
    simArgHighlight.replaceChildren(highlightJson(val));
    try {
      JSON.parse(val || "{}");
      simArgDiag.textContent = "valid JSON";
      simArgDiag.className = "fp status-ok";
    } catch (err) {
      simArgDiag.textContent = err instanceof Error ? err.message : "invalid JSON";
      simArgDiag.className = "fp status-err";
    }
  };
  const simArgInput = /** @type {HTMLTextAreaElement} */ (
    lmn("textarea", {
      class: "code-input",
      spellcheck: "false",
      "aria-label": "MCP tool arguments JSON",
      name: "mcp_args",
      "data-ref": "simArgInput",
      value: initArgs,
      do: ({ el, on }) => {
        const ta = /** @type {HTMLTextAreaElement} */ (el);
        on("input", () => {
          ctx.scope.mcpArgs = ta.value;
          syncArgView(ta.value);
        });
      },
    })
  );
  syncArgView(initArgs);

  const simRunBtn = lmn(
    "button",
    {
      type: "button",
      class: "primary mini mono-btn",
      "data-ref": "simRunBtn",
      do: ({ on }) => {
        on("click", async () => {
          const toolName = String(ctx.scope.mcpTool ?? "exert_check");
          ctx.scope.mcpLastTool = toolName;
          /** @type {Record<string, unknown>} */
          let argsObj = {};
          try {
            argsObj = JSON.parse(simArgInput.value || "{}");
          } catch (err) {
            ctx.scope.mcpLatency = "";
            ctx.scope.mcpStatus = "error";
            ctx.scope.mcpRawText = JSON.stringify({ error: String(err) }, null, 2);
            return;
          }
          ctx.scope.mcpLatency = "…";
          ctx.scope.mcpStatus = "running";
          const t0 = performance.now();
          await op({ key: "mcp-call", signal: ctx.signal }, async (o) => {
            try {
              const resp = await client.mcpRpc(
                "tools/call",
                { name: toolName, arguments: argsObj },
                o.signal,
              );
              ctx.scope.mcpLatency = `${(performance.now() - t0).toFixed(1)} ms`;
              const isErr = Boolean(resp?.result?.isError || resp?.error);
              ctx.scope.mcpStatus = isErr ? "error" : "ok";
              let decoded = resp?.result?.structuredContent;
              if (decoded === undefined) {
                const firstText = resp?.result?.content?.[0]?.text;
                if (typeof firstText === "string") {
                  try {
                    decoded = JSON.parse(firstText);
                  } catch {
                    decoded = firstText;
                  }
                } else {
                  decoded = resp?.result ?? resp;
                }
              }
              ctx.scope.mcpStructuredText = JSON.stringify(decoded, null, 2);
              ctx.scope.mcpRawText = JSON.stringify(resp, null, 2);
              ctx.scope.refreshOtel?.();
            } catch (err) {
              if (err instanceof Error && err.name === "AbortError") return;
              ctx.scope.mcpLatency = `${(performance.now() - t0).toFixed(1)} ms`;
              ctx.scope.mcpStatus = "error";
              ctx.scope.mcpRawText = JSON.stringify({ error: String(err) }, null, 2);
            }
          });
        });
      },
    },
    [lmn("span", { class: "icon-slot" }, [icon("play")]), "Run"],
  );

  /** @param {Array<{ name: string, description?: string }>} tools */
  const renderToolPills = (tools) => {
    const selected = String(ctx.scope.mcpTool ?? "exert_check");
    const pills = tools.map((t) =>
      lmn(
        "button",
        {
          type: "button",
          class: `toggle-pill tool-pill${t.name === selected ? " active" : ""}`,
          "aria-pressed": String(t.name === selected),
          do: ({ on }) => {
            on("click", () => {
              ctx.scope.mcpTool = String(t.name);
            });
          },
        },
        String(t.name),
      ),
    );
    simToolPills.replaceChildren(...pills);
    const activeTool = tools.find((t) => t.name === selected) ?? tools[0];
    if (activeTool) {
      if (ctx.scope.mcpTool !== activeTool.name) ctx.scope.mcpTool = String(activeTool.name);
      simToolDesc.textContent = String(activeTool.description ?? "");
    }
  };

  if (!Array.isArray(ctx.scope.mcpTools)) {
    void (async () => {
      try {
        const res = await client.mcpRpc("tools/list", {}, ctx.signal);
        const tools = Array.isArray(res?.result?.tools) ? res.result.tools : [];
        ctx.scope.mcpTools = tools;
      } catch {
        // leave empty on failure
      }
    })();
  }

  ctx.bind(() => {
    const tools = /** @type {Array<{ name: string, description?: string }> | null} */ (
      ctx.scope.mcpTools ?? null
    );
    if (Array.isArray(tools) && tools.length > 0) {
      renderToolPills(tools);
    }
    const curArgs = String(ctx.scope.mcpArgs ?? "{}");
    if (simArgInput.value !== curArgs) {
      simArgInput.value = curArgs;
      syncArgView(curArgs);
    }
    const lastTool = String(ctx.scope.mcpLastTool ?? "");
    const lat = String(ctx.scope.mcpLatency ?? "");
    simLatency.textContent = lastTool
      ? lat && lat !== "—"
        ? `${lastTool} · ${lat}`
        : lastTool
      : "";
    const st = String(ctx.scope.mcpStatus ?? "ready");
    simBadge.textContent = st;
    simBadge.className = st === "ok" ? "badge ok" : st === "error" ? "badge err" : "badge";
  });

  return lmn("div", { class: "pane-fill", "data-ref": "panelSim" }, [
    makeTabBar(ctx),
    lmn("div", { class: "sub-head" }, [
      lmn("span", null, "Invoke Tool (POST /mcp)"),
      lmn("div", { class: "head-right" }, [simLatency, simBadge, simRunBtn]),
    ]),
    simToolPills,
    simToolDesc,
    lmn("div", { class: "sub-head" }, [lmn("span", null, "Arguments (JSON object)"), simArgDiag]),
    lmn("div", { class: "code-stack sim-args-fill" }, [simArgHighlight, simArgInput]),
  ]);
}

/**
 * Shared JSON output pane factory for MCP Structured and Raw panes.
 * @param {import("lmnop/layar").PaneContext<any, any>} ctx
 * @param {string} title
 * @param {string} ref
 * @param {string} scopeKey
 */
function mountJsonOutPane(ctx, title, ref, scopeKey) {
  const out = lmn("pre", { class: "out json-view pane-scroll", "data-ref": ref });
  ctx.bind(() => {
    const txt = String(ctx.scope[scopeKey] ?? "");
    if (txt) out.replaceChildren(highlightJson(txt));
    else out.textContent = "";
  });
  return lmn("div", { class: "pane-fill" }, [
    lmn("div", { class: "sub-head is-pane-top" }, [lmn("span", null, title)]),
    out,
  ]);
}

/** @param {import("lmnop/layar").PaneContext<any, any>} ctx */
export const mountMcpStructuredPane = (ctx) =>
  mountJsonOutPane(ctx, "Structured Content", "simStructuredOut", "mcpStructuredText");

/** @param {import("lmnop/layar").PaneContext<any, any>} ctx */
export const mountMcpRawPane = (ctx) =>
  mountJsonOutPane(ctx, "Raw JSON-RPC Envelope", "simRawOut", "mcpRawText");

/**
 * Right pane for Files view: Tab bar + workspace file explorer.
 * @param {import("lmnop/layar").PaneContext<any, any>} ctx
 */
export function mountFilesPane(ctx) {
  return lmn("div", { class: "pane-fill", "data-ref": "panelFiles" }, [
    makeTabBar(ctx),
    mountExplorerPane(ctx),
  ]);
}

/**
 * Top-right pane for OTel view: Tab bar + Grafana-style vis/line & 3-col vis/area charts.
 * @param {import("lmnop/layar").PaneContext<any, any>} ctx
 */
export function mountOtelChartsPane(ctx) {
  const otelLatHost = lmn("div", { class: "otel-chart-box", "data-ref": "otelSparkHost" });
  const otelRateHost = lmn("div", { class: "otel-chart-box", "data-ref": "otelRateHost" });
  /** @type {any} */
  let otelLatChart = null;
  /** @type {any} */
  let otelRateChart = null;

  ctx.signal.addEventListener("abort", () => {
    try {
      otelLatChart?.dispose?.();
      otelRateChart?.dispose?.();
    } catch {
      // ignore teardown errors
    }
    otelLatChart = null;
    otelRateChart = null;
  });

  ctx.bind(() => {
    const snap = /** @type {any} */ (ctx.scope.otelSnapshot);
    const spans = Array.isArray(snap?.spans) ? snap.spans : [];
    const now = Date.now();
    if (otelLatRing.length === 0) {
      otelLastTs = now - 1000;
      otelLatRing.push(now - 2000, 0);
      otelLatRing.push(now - 1000, 0);
    }
    if (otelRateRing.length === 0) {
      otelRateRing.push(now - 2000, 0, 0);
      otelRateRing.push(now - 1000, 0, spans.length);
    }
    let spanRunning = 0;
    for (const sp of spans) {
      spanRunning += 1;
      const seq = Number(sp.seq ?? 0);
      if (seq > otelLastSeq) {
        otelLastSeq = seq;
        otelLastTs = Math.max(otelLastTs + 1, now + seq);
        const ms = Math.max(
          0,
          (Number(sp.end_time_unix_nano ?? 0) - Number(sp.start_time_unix_nano ?? 0)) / 1_000_000,
        );
        if (String(sp.name ?? "").startsWith("exec.node.")) {
          otelLatRing.push(otelLastTs, Number(ms.toFixed(2)));
        }
        otelRateRing.push(otelLastTs, 0, spanRunning);
      }
    }

    const latFrame = otelLatRing.toFrame();
    if (!otelLatChart) {
      otelLatChart = line(latFrame, { chrome: true, interactive: true, formatX: formatClockX });
      otelLatHost.replaceChildren(/** @type {Node} */ (/** @type {unknown} */ (otelLatChart)));
    } else {
      otelLatChart.set(latFrame);
    }

    const rateFrame = otelRateRing.toFrame();
    if (!otelRateChart) {
      otelRateChart = area(rateFrame, { chrome: true, interactive: true, formatX: formatClockX });
      otelRateHost.replaceChildren(/** @type {Node} */ (/** @type {unknown} */ (otelRateChart)));
    } else {
      otelRateChart.set(rateFrame);
    }
  });

  return lmn("div", { class: "pane-fill", "data-ref": "panelOtel" }, [
    makeTabBar(ctx),
    lmn("div", { class: "sub-head" }, [
      lmn("span", null, "OTel Time-Series · Node Latency (ms) & Span Activity"),
      lmn(
        "button",
        {
          type: "button",
          class: "mini",
          do: ({ on }) => {
            on("click", () => {
              void ctx.scope.refreshOtel?.();
            });
          },
        },
        "Refresh",
      ),
    ]),
    lmn("div", { class: "otel-charts-grid" }, [
      lmn("div", { class: "otel-chart-card" }, [
        lmn("div", { class: "otel-chart-title" }, "exec.node duration (ms)"),
        otelLatHost,
      ]),
      lmn("div", { class: "otel-chart-card" }, [
        lmn("div", { class: "otel-chart-title" }, "OTel span / RPC activity"),
        otelRateHost,
      ]),
    ]),
  ]);
}

/**
 * Bottom-right pane for OTel view: Live governor & recent spans JSON snapshot.
 * @param {import("lmnop/layar").PaneContext<any, any>} ctx
 */
export function mountOtelJsonPane(ctx) {
  const otelSummaryEl = lmn("pre", {
    class: "out json-view pane-scroll",
    "data-ref": "otelSummaryOut",
  });
  ctx.bind(() => {
    const snap = /** @type {any} */ (ctx.scope.otelSnapshot);
    const spans = Array.isArray(snap?.spans) ? snap.spans : [];
    const gov = inspectGov();
    otelSummaryEl.replaceChildren(
      highlightJson(
        JSON.stringify(
          {
            sseHealth: ctx.scope.sseHealth ?? "live",
            gov,
            stats: snap?.stats ?? {},
            recentSpans: spans.slice(-12),
          },
          null,
          2,
        ),
      ),
    );
  });
  return lmn("div", { class: "pane-fill" }, [
    lmn("div", { class: "sub-head is-pane-top" }, [
      lmn("span", null, "Telemetry Snapshot & Recent Spans"),
    ]),
    otelSummaryEl,
  ]);
}
