// @ts-check
import { createExertClient, createRummyTable, loadExertWasm, OVERLAY_CATALOG } from "./engine.js";

const workerScope = /** @type {{
  onmessage: ((ev: MessageEvent) => void | Promise<void>) | null,
  postMessage: (msg: unknown) => void,
}} */ (/** @type {unknown} */ (globalThis));

/** @type {ReturnType<typeof createRummyTable> | null} */
let table = null;
/** @type {any[]} */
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
        loadExertWasm(
          typeof msg.wasmUrl === "string" && msg.wasmUrl.length > 0
            ? [msg.wasmUrl]
            : ["../../../exert.wasm", "../exert.wasm", "./exert.wasm"],
        ),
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

      const sc = msg.seatCount === 2 || msg.seatCount === 3 ? msg.seatCount : 4;
      table = createRummyTable(client, ruleFiles, {
        seatCount: sc,
        activeOverlays: Array.isArray(msg.activeOverlays)
          ? msg.activeOverlays.map(String)
          : undefined,
        savedScores:
          msg.savedScores && typeof msg.savedScores === "object" ? msg.savedScores : undefined,
        roundCounter: typeof msg.roundCounter === "number" ? msg.roundCounter : 0,
      });
      recordTraces = false;
      table.initBaseline();
      recordTraces = true;
      table.reloadCanon();
      reply(reqId, true, packState());
      return;
    }

    if (!table) throw new Error("Rummy worker not initialized");

    if (msg.type === "deal") {
      await table.deal({
        seed: typeof msg.seed === "string" ? msg.seed : undefined,
        fixedTop: Array.isArray(msg.fixedTop) ? msg.fixedTop.map(String) : undefined,
      });
    } else if (msg.type === "select") {
      recordTraces = false;
      table.setSelection({
        cards: Array.isArray(msg.cards) ? msg.cards.map(String) : undefined,
        targetMeldId: typeof msg.targetMeldId === "string" ? msg.targetMeldId : undefined,
        pickDepth: typeof msg.pickDepth === "number" ? msg.pickDepth : undefined,
      });
      recordTraces = true;
    } else if (msg.type === "act") {
      table.act(String(msg.event ?? ""), {
        cards: Array.isArray(msg.cards) ? msg.cards.map(String) : undefined,
        targetMeldId: typeof msg.targetMeldId === "string" ? msg.targetMeldId : undefined,
        pickDepth: typeof msg.pickDepth === "number" ? msg.pickDepth : undefined,
      });
    } else if (msg.type === "step_ai") {
      table.stepAi();
    } else if (msg.type === "step_bot") {
      table.stepAnyBot();
    } else if (msg.type === "toggle_overlay") {
      table.toggleOverlay(String(msg.overlayId ?? ""));
    } else if (msg.type === "set_dig_mode") {
      const m = msg.digMode === "strict" ? "strict" : "off";
      table.setDigMode(m);
    } else if (msg.type === "set_overlays") {
      table.setOverlays(Array.isArray(msg.overlays) ? msg.overlays.map(String) : []);
    } else if (msg.type === "set_seat_count") {
      const sc = msg.seatCount === 2 || msg.seatCount === 3 ? msg.seatCount : 4;
      table.setSeatCount(sc);
    } else if (msg.type === "check_tags") {
      table.checkTags(Array.isArray(msg.filters) ? msg.filters.map(String) : []);
    } else if (msg.type === "clear_traces") {
      traces = [];
    } else if (msg.type === "reset_all") {
      traces = [];
      table.resetAll();
    } else if (msg.type === "scenario") {
      const sc = msg.seatCount === 2 || msg.seatCount === 3 ? msg.seatCount : 4;
      table.setSeatCount(sc);
      table.setOverlays(Array.isArray(msg.overlays) ? msg.overlays.map(String) : []);
      if (msg.autoDeal !== false) {
        await table.deal({
          seed: typeof msg.seed === "string" ? msg.seed : undefined,
          fixedTop: Array.isArray(msg.fixedTop) ? msg.fixedTop.map(String) : undefined,
        });
      }
      if (Array.isArray(msg.preSteps)) {
        for (const step of msg.preSteps) {
          if (step && typeof step === "object") {
            table.act(String(step.event ?? ""), step);
          }
        }
      }
    } else {
      throw new Error(`Unknown worker message: ${String(msg.type)}`);
    }

    reply(reqId, true, packState());
  } catch (err) {
    recordTraces = true;
    reply(reqId, false, err instanceof Error ? err.message : String(err));
  }
};
