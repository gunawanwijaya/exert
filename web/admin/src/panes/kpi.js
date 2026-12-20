// @ts-check
import { ring } from "lmnop/davis/da/ring";
import { spark } from "lmnop/davis/vis/spark";
import { lmn } from "lmnop/lmn";
import { icon } from "../icons.js";

/**
 * Format wall elapsed_ms and parallel stage_total_ms compactly.
 * @param {number} elapsedMs
 * @param {number} [stageTotalMs]
 */
export function formatCheckTiming(elapsedMs, stageTotalMs = 0) {
  const wall = Math.max(0, Math.round(Number(elapsedMs) || 0));
  const stage = Math.max(0, Math.round(Number(stageTotalMs) || 0));
  return stage > wall && wall > 0 ? `${wall}ms wall · ${stage}ms stages` : `${wall}ms`;
}

/**
 * Count gate/tool/edge/state/disabled/waived totals and FSA initial state.
 * @param {string} raw
 */
function summarizeKpiCanon(raw) {
  /** @type {Record<string, number>} */
  const counts = {};
  let total = 0;
  let disabled = 0;
  let waived = 0;
  let initial = "—";
  for (const line of raw.split("\n")) {
    const t = line.trim();
    if (!t) continue;
    total += 1;
    try {
      const r = JSON.parse(t);
      if (r && typeof r === "object" && typeof r.kind === "string") {
        counts[r.kind] = (counts[r.kind] ?? 0) + 1;
        if (r.kind === "meta" && typeof r.initial === "string" && r.initial) {
          initial = r.initial;
        }
        if (r.enabled === false) {
          disabled += 1;
          if (r.on_disabled === "pass") waived += 1;
        }
      }
    } catch {
      counts.error = (counts.error ?? 0) + 1;
    }
  }
  return { counts, total, disabled, waived, initial };
}

/**
 * Build one golden-ratio KPI card with concise top-right indicator and bottom-left readout.
 * @param {{
 *   cls: string,
 *   ic: string,
 *   title: string,
 *   headRef: string,
 *   valRef: string,
 *   subRef: string,
 *   headInit?: string,
 *   valInit?: string,
 *   subInit?: string,
 *   bgEl?: HTMLElement,
 * }} spec
 */
function makeCard(spec) {
  const headEl = lmn(
    "span",
    { class: "kpi-head-val", "data-ref": spec.headRef },
    spec.headInit ?? "—",
  );
  const valEl = lmn("span", { class: "kpi-val", "data-ref": spec.valRef }, spec.valInit ?? "—");
  const subEl = lmn("span", { class: "kpi-sub", "data-ref": spec.subRef }, spec.subInit ?? "");
  /** @type {Node[]} */
  const kids = [];
  if (spec.bgEl) kids.push(spec.bgEl);
  kids.push(
    lmn("div", { class: "kpi-label" }, [
      lmn("span", { class: "kpi-title" }, [
        lmn("span", { class: "icon-slot" }, [icon(spec.ic)]),
        spec.title,
      ]),
      headEl,
    ]),
    lmn("div", { class: "kpi-bottom" }, [valEl, subEl]),
  );
  const cardEl = lmn("div", { class: `kpi-card ${spec.cls}` }, kids);
  return { cardEl, headEl, valEl, subEl };
}

/**
 * Mount the 6-card (3x2) golden-ratio KPI strip (GATES, WAIVED, FSA, LATENCY, SLOWEST, MCP RPC).
 * @param {{ scope: Record<string, any>, signal: AbortSignal, bind: (fn: () => void) => unknown }} ctx
 */
export function mountKpiPane(ctx) {
  const latencyRing = ring(64, ["t", "ms"], { timeUnit: "ms" });
  let lastRingSeq = 0;
  const latChartHost = lmn("div", { class: "kpi-bg-chart", "aria-hidden": "true" });

  const cGates = makeCard({
    cls: "is-gates",
    ic: "gate",
    title: "GATES",
    headRef: "kpiGateHead",
    valRef: "kpiGateVal",
    subRef: "kpiGateSub",
    headInit: "ready",
    valInit: "0 gates",
    subInit: "idle",
  });
  const cWaived = makeCard({
    cls: "is-waived",
    ic: "waived",
    title: "WAIVED",
    headRef: "kpiWaivedHead",
    valRef: "kpiWaivedVal",
    subRef: "kpiWaivedSub",
    headInit: "0 off",
    valInit: "0",
    subInit: "pass",
  });
  const cFsa = makeCard({
    cls: "is-fsa",
    ic: "state",
    title: "FSA",
    headRef: "kpiFsaHead",
    valRef: "kpiFsaVal",
    subRef: "kpiFsaSub",
    headInit: "—",
    valInit: "0 edges",
    subInit: "init",
  });
  const cLat = makeCard({
    cls: "is-latency",
    ic: "pulse",
    title: "LATENCY",
    headRef: "kpiLatHead",
    valRef: "kpiLatVal",
    subRef: "kpiLatSub",
    headInit: "0 run",
    valInit: "—",
    subInit: "p95",
    bgEl: latChartHost,
  });
  const cSlow = makeCard({
    cls: "is-slowest",
    ic: "clock",
    title: "SLOWEST",
    headRef: "kpiSlowHead",
    valRef: "kpiSlowVal",
    subRef: "kpiSlowSub",
    headInit: "—",
    valInit: "—",
    subInit: "node",
  });
  const cMcp = makeCard({
    cls: "is-mcp",
    ic: "terminal",
    title: "MCP RPC",
    headRef: "kpiMcpHead",
    valRef: "kpiMcpVal",
    subRef: "kpiMcpSub",
    headInit: "ok",
    valInit: "0",
    subInit: "calls",
  });

  /** @type {any} */
  let sparkEl = null;
  const updateSpark = () => {
    if (latencyRing.length < 2) return;
    const frame = latencyRing.toFrame();
    if (!sparkEl) {
      sparkEl = spark(frame, { chrome: false, interactive: false });
      latChartHost.replaceChildren(/** @type {Node} */ (/** @type {unknown} */ (sparkEl)));
    } else {
      sparkEl.set(frame);
    }
  };

  ctx.signal.addEventListener("abort", () => {
    try {
      sparkEl?.dispose?.();
    } catch {
      // ignore teardown errors
    }
  });

  const strip = lmn("div", { class: "kpi-strip", "data-ref": "kpiStrip" }, [
    cGates.cardEl,
    cWaived.cardEl,
    cFsa.cardEl,
    cLat.cardEl,
    cSlow.cardEl,
    cMcp.cardEl,
  ]);

  ctx.bind(() => {
    const raw = String(ctx.scope.content ?? "");
    const sum = summarizeKpiCanon(raw);

    const tagLimits =
      ctx.scope.tagLimits && typeof ctx.scope.tagLimits === "object"
        ? Object.entries(/** @type {Record<string, number>} */ (ctx.scope.tagLimits))
        : [];
    cFsa.headEl.textContent = sum.initial;
    cFsa.valEl.textContent = `${sum.counts.edge ?? 0} edges`;
    cFsa.subEl.textContent =
      tagLimits.length > 0
        ? `${sum.counts.state ?? 0} state · ${tagLimits.length} cap${tagLimits.length === 1 ? "" : "s"}`
        : `${sum.counts.state ?? 0} state`;
    cFsa.cardEl.title =
      tagLimits.length > 0
        ? `tag_limits: ${tagLimits.map(([k, v]) => `${k}=${v}`).join(", ")}`
        : "";

    const lastCheck = /** @type {any} */ (ctx.scope.lastCheck);
    if (lastCheck) {
      const passed = Array.isArray(lastCheck.passed) ? lastCheck.passed.length : 0;
      const waived = Array.isArray(lastCheck.waived) ? lastCheck.waived.length : 0;
      const failed = Array.isArray(lastCheck.failed) ? lastCheck.failed.length : 0;
      cGates.headEl.textContent = failed > 0 ? "failing" : "healthy";
      cGates.headEl.className = `kpi-head-val ${failed > 0 ? "status-err" : "status-ok"}`;
      cGates.valEl.textContent = `${passed}✓ ${failed}✗`;
      cGates.subEl.textContent = formatCheckTiming(
        lastCheck.elapsedMs ?? 0,
        lastCheck.stageTotalMs ?? 0,
      );
      cWaived.headEl.textContent = `${sum.disabled} off`;
      cWaived.valEl.textContent = String(waived);
      cWaived.subEl.textContent = "waived";
    } else {
      cGates.headEl.textContent = "ready";
      cGates.headEl.className = "kpi-head-val";
      cGates.valEl.textContent = `${sum.counts.gate ?? 0} gates`;
      cGates.subEl.textContent = "idle";
      cWaived.headEl.textContent = `${sum.disabled} off`;
      cWaived.valEl.textContent = String(sum.waived);
      cWaived.subEl.textContent = "pass";
    }

    const otel = /** @type {any} */ (ctx.scope.otelSnapshot);
    if (otel && typeof otel === "object") {
      const spans = Array.isArray(otel.spans) ? otel.spans : [];
      /** @type {number[]} */
      const nodeMs = [];
      let slowestMs = -1;
      let slowestName = "";
      let rpcCount = 0;
      let rpcErr = 0;

      for (const sp of spans) {
        const name = String(sp.name ?? "");
        const startNs = Number(sp.start_time_unix_nano ?? 0);
        const endNs = Number(sp.end_time_unix_nano ?? startNs);
        const durMs = Math.max(0, (endNs - startNs) / 1_000_000);
        if (name.startsWith("exec.node.")) {
          nodeMs.push(durMs);
          if (durMs >= slowestMs) {
            slowestMs = durMs;
            slowestName = name.slice("exec.node.".length);
          }
          const seq = Number(sp.seq ?? 0);
          if (seq > lastRingSeq) {
            lastRingSeq = seq;
            latencyRing.push(Date.now() + seq, Number(durMs.toFixed(2)));
          }
        } else if (name.startsWith("mcp.tool.")) {
          rpcCount += 1;
          if (Number(sp.status_code ?? 0) === 2) rpcErr += 1;
        }
      }

      if (nodeMs.length > 0) {
        nodeMs.sort((a, b) => a - b);
        const p95 = nodeMs[Math.min(nodeMs.length - 1, Math.floor(nodeMs.length * 0.95))];
        cLat.headEl.textContent = `${nodeMs.length} run`;
        cLat.valEl.textContent = `${p95.toFixed(1)}ms`;
        cLat.subEl.textContent = "p95";
        updateSpark();

        cSlow.headEl.textContent = `${slowestMs.toFixed(1)}ms`;
        cSlow.valEl.textContent = slowestName || "—";
        cSlow.subEl.textContent = "max";
      }

      cMcp.headEl.textContent = rpcErr > 0 ? `${rpcErr} err` : "ok";
      cMcp.headEl.className = `kpi-head-val ${rpcErr > 0 ? "status-err" : "status-ok"}`;
      cMcp.valEl.textContent = String(rpcCount);
      cMcp.subEl.textContent = `${otel.stats?.metrics_total ?? 0} met`;
    }
  });

  return lmn("div", { class: "pane-fill kpi-pane" }, [strip]);
}
