// @ts-check
import {
  createBlackjackTable,
  createExertClient,
  loadExertWasm,
  OVERLAY_CATALOG,
} from "./engine.js";

const workerScope = /** @type {{
  onmessage: ((ev: MessageEvent) => void | Promise<void>) | null,
  postMessage: (msg: unknown) => void,
}} */ (/** @type {unknown} */ (globalThis));

/** @type {ReturnType<typeof createBlackjackTable> | null} */
let table = null;
/** @type {import("./engine.js").TraceEntry[]} */
let traces = [];
let recordTraces = true;
let metaInfo = { abi: 0, version: "", wasmBytes: 0, wasmSource: "" };

/** @param {number} reqId @param {boolean} ok @param {unknown} payload */
function reply(reqId, ok, payload) {
  workerScope.postMessage({ reqId, ok, payload });
}

function packState() {
  return {
    meta: metaInfo,
    snapshot: table?.getPublicSnapshot() ?? null,
    traces: [...traces],
  };
}

workerScope.onmessage = async (/** @type {MessageEvent} */ ev) => {
  const msg = ev.data ?? {};
  const reqId = Number(msg.reqId ?? 0);
  try {
    if (msg.type === "init") {
      const fileList = ["base.jsonl", ...OVERLAY_CATALOG.map((o) => o.file)];
      const [wasm, fetchedRules] = await Promise.all([
        loadExertWasm(["../../../exert.wasm", "./exert.wasm"]),
        Promise.all(
          fileList.map(async (name) => {
            const res = await fetch(`./rules/${name}`);
            if (!res.ok) throw new Error(`Failed to fetch ./rules/${name} (HTTP ${res.status})`);
            return /** @type {const} */ ([name, await res.text()]);
          }),
        ),
      ]);
      /** @type {Map<string, string>} */
      const ruleFiles = new Map(fetchedRules);
      traces = [];
      const client = createExertClient(wasm.instance, (entry) => {
        if (!recordTraces) return;
        traces = [...traces.slice(-59), entry];
      });
      const abiRes = client.abiVersion();
      metaInfo = {
        abi: Number(abiRes?.data?.abi ?? 0),
        version: String(abiRes?.data?.version ?? ""),
        wasmBytes: wasm.byteLength,
        wasmSource: wasm.sourceLabel,
      };

      table = createBlackjackTable(client, ruleFiles, {
        bankrollCents: typeof msg.bankrollCents === "number" ? msg.bankrollCents : undefined,
        betCents: typeof msg.betCents === "number" ? msg.betCents : undefined,
        activeOverlays: Array.isArray(msg.activeOverlays) ? msg.activeOverlays.map(String) : [],
        tableMode: msg.tableMode === "solo" ? "solo" : "three",
        stepDealer: true,
        stats: msg.stats && typeof msg.stats === "object" ? msg.stats : undefined,
      });
      recordTraces = false;
      table.initBaseline();
      recordTraces = true;
      table.reloadCanon();
      reply(reqId, true, packState());
      return;
    }

    if (!table) throw new Error("Dealer worker not initialized");

    if (msg.type === "deal") {
      await table.deal({
        seed: typeof msg.seed === "string" ? msg.seed : undefined,
        fixedTop: Array.isArray(msg.fixedTop) ? msg.fixedTop.map(String) : undefined,
      });
    } else if (msg.type === "act") {
      table.act(String(msg.event ?? ""));
    } else if (msg.type === "step_ai") {
      table.stepAiOnce();
    } else if (msg.type === "step_dealer") {
      table.stepDealerOnce();
    } else if (msg.type === "set_bet") {
      table.setBet(Number(msg.betCents ?? 2500));
    } else if (msg.type === "set_table_mode") {
      table.setTableMode(msg.tableMode === "solo" ? "solo" : "three");
    } else if (msg.type === "toggle_overlay") {
      table.toggleOverlay(String(msg.overlayId ?? ""));
    } else if (msg.type === "scenario") {
      if (msg.tableMode === "solo" || msg.tableMode === "three") table.setTableMode(msg.tableMode);
      if (Array.isArray(msg.overlays)) table.setOverlays(msg.overlays.map(String));
      if (typeof msg.betCents === "number") table.setBet(msg.betCents);
      await table.deal({
        seed: typeof msg.seed === "string" ? msg.seed : undefined,
        fixedTop: Array.isArray(msg.fixedTop) ? msg.fixedTop.map(String) : undefined,
      });
    } else if (msg.type === "check_tags") {
      table.runTagCheck(Array.isArray(msg.filters) ? msg.filters.map(String) : []);
    } else if (msg.type === "play_bot") {
      await table.playBotHand();
    } else if (msg.type === "rebuy") {
      table.rebuy();
    } else if (msg.type === "clear_traces") {
      traces = [];
    } else if (msg.type === "reset_all") {
      traces = [];
      table.resetAll();
    } else {
      throw new Error(`Unknown worker message type '${String(msg.type)}'`);
    }

    reply(reqId, true, packState());
  } catch (err) {
    reply(reqId, false, err instanceof Error ? err.message : String(err));
  }
};
