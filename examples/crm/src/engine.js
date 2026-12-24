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

export const OVERLAY_CATALOG = [
  {
    id: "eu-gdpr",
    file: "eu-gdpr.jsonl",
    label: "+ EU GDPR",
    kind: "policy",
    summary: "Overrides g_dpa_policy to mandate a signed DPA",
  },
  {
    id: "exec-waiver",
    file: "exec-waiver.jsonl",
    label: "+ Exec Waiver",
    kind: "waiver",
    summary: "Disables g_margin_floor with on_disabled='pass' (audited in waived)",
  },
  {
    id: "quarter-freeze",
    file: "quarter-freeze.jsonl",
    label: "+ Quarter Freeze",
    kind: "breaker",
    summary: "Sets closed_won enabled=false (runtime E_STATE_DISABLED)",
  },
  {
    id: "bad-kind-override",
    file: "bad-kind-override.jsonl",
    label: "+ Bad Kind Clash",
    kind: "guard",
    summary: "Overrides gate g_margin_floor with kind='fact' -> E_OVERLAY_KIND",
  },
];

export const DEFAULT_FACTS = {
  arr_usd: 48000,
  discount_pct: 15,
  dpa_signed: false,
  credit_tier: "A",
  security_ok: true,
  region: "US",
  actor_role: "ae",
  sim_outage: false,
};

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
/**
 * Join base and active overlay JSONL sources with zero internal blank lines.
 * @param {string} baseText
 * @param {string[]} overlayTexts
 * @returns {string}
 */
export function composeCanon(baseText, overlayTexts) {
  const chunks = [baseText, ...overlayTexts]
    .map((chunk) =>
      chunk
        .replace(/\r\n/g, "\n")
        .split("\n")
        .map((l) => l.trimEnd())
        .filter((l) => l.trim().length > 0)
        .join("\n"),
    )
    .filter((chunk) => chunk.length > 0);
  return `${chunks.join("\n")}\n`;
}

/**
 * Parse composed JSONL text into deduplicated edge/record metadata for UI rendering.
 * @param {string} raw
 */
export function parseCanonMeta(raw) {
  /** @type {Map<string, Record<string, unknown>>} */
  const edges = new Map();
  /** @type {Map<string, Record<string, unknown>>} */
  const states = new Map();
  /** @type {Map<string, Record<string, unknown>>} */
  const gates = new Map();
  /** @type {Map<string, Record<string, unknown>>} */
  const tools = new Map();
  let initial = "draft";

  for (const line of raw.split("\n")) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    try {
      const rec = JSON.parse(trimmed);
      if (!rec || typeof rec !== "object") continue;
      if (rec.kind === "meta" && typeof rec.initial === "string") {
        initial = rec.initial;
      } else if (rec.kind === "edge" && typeof rec.id === "string") {
        edges.set(rec.id, rec);
      } else if (rec.kind === "state" && typeof rec.id === "string") {
        states.set(rec.id, rec);
      } else if (rec.kind === "gate" && typeof rec.id === "string") {
        gates.set(rec.id, rec);
      } else if (rec.kind === "tool" && typeof rec.id === "string") {
        tools.set(rec.id, rec);
      }
    } catch {
      // ignore invalid lines while previewing
    }
  }
  return {
    initial,
    edges: [...edges.values()],
    states,
    gates,
    tools,
  };
}

/**
 * Check the 4-byte WebAssembly magic header (\0asm).
 * @param {ArrayBuffer} buf
 * @returns {boolean}
 */
function hasWasmMagic(buf) {
  if (buf.byteLength < 4) return false;
  const b = new Uint8Array(buf, 0, 4);
  return b[0] === 0x00 && b[1] === 0x61 && b[2] === 0x73 && b[3] === 0x6d;
}

/**
 * Load pure unmodified exert.wasm from URL candidates or raw bytes.
 * Checks MIME type before instantiateStreaming and safely falls back to arrayBuffer().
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
          // Fall through cleanly to ArrayBuffer path on streaming/MIME quirks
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
 */

/**
 * Wrap a raw exert.wasm WebAssembly.Instance into a traced ABI v2 coroutine client.
 * Groups each coroutine loop (initial opcode + nested OP_RESUME hops) into one TraceEntry.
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

  /**
   * @param {number} opcode
   * @param {string} textInput
   */
  function callWasm(opcode, textInput) {
    const t0 = typeof performance !== "undefined" ? performance.now() : Date.now();
    const raw = encoder.encode(textInput);
    const inPtr = raw.length > 0 ? exportsObj.alloc(raw.length) : 0;
    if (raw.length > 0) {
      new Uint8Array(exportsObj.memory.buffer, inPtr, raw.length).set(raw);
    }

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

  /**
   * @param {number} opcode
   * @param {string} textInput
   * @param {string} summary
   * @param {unknown} [traceInput]
   */
  function callSimple(opcode, textInput, summary, traceInput = undefined) {
    const { output, durationMs } = callWasm(opcode, textInput);
    const shownInput =
      traceInput !== undefined
        ? traceInput
        : textInput.length > 240
          ? `${textInput.slice(0, 240)}...`
          : textInput;
    emitTrace(opcode, summary, shownInput, output, durationMs, []);
    return output;
  }

  /**
   * Drive OP_CHECK, OP_PROBE, or OP_STEP serially to completion via OP_RESUME.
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
 * Create stateless deterministic Handler::Op callbacks for the Deal-Desk CRM canon.
 */
export function createCrmHost() {
  /** @type {Array<{ id: string, op: string, summary: string, ok: boolean }>} */
  const ledger = [];

  /** @param {string} code @param {string} id @param {string} msg @param {string} hint */
  const fail = (code, id, msg, hint) => ({
    errors: [{ code, id, msg: [msg], hint }],
  });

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
      case "check_role": {
        const role = String(args[0] ?? "");
        const allowed = String(args[1] ?? "")
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean);
        if (allowed.includes(role)) {
          return { data: { role, allowed: true } };
        }
        return fail(
          "E_ROLE_DENIED",
          id,
          `actor '${role}' cannot run this transition (allowed: ${allowed.join(", ")})`,
          "Route through submit_legal or escalate to an AE / VP Sales persona.",
        );
      }
      case "check_credit": {
        const tier = String(args[0] ?? "C").toUpperCase();
        const arr = Number(args[1] ?? 0);
        if (tier === "C" && arr > 25000) {
          return fail(
            "E_CREDIT_LIMIT",
            id,
            `credit tier C exceeds $25,000 ARR ceiling (requested $${arr.toLocaleString("en-US")})`,
            "Lower ARR to <= $25,000 or upgrade customer credit tier to A/B.",
          );
        }
        return { data: { tier, arr } };
      }
      case "check_discount": {
        const discount = Number(args[0] ?? 0);
        const maxPct = Number(args[1] ?? 20);
        if (discount > maxPct) {
          return fail(
            "E_MARGIN_FLOOR",
            id,
            `discount ${discount}% exceeds ${maxPct}% margin floor`,
            "Reduce discount to <= 20% or enable the '+ Exec Waiver' overlay (on_disabled='pass').",
          );
        }
        return { data: { discount, maxPct } };
      }
      case "check_fast_track": {
        const arr = Number(args[0] ?? 0);
        const discount = Number(args[1] ?? 0);
        if (arr > 50000 || discount > 15) {
          return fail(
            "E_FAST_TRACK_EXCEEDED",
            id,
            `fast-track requires ARR <= $50,000 and discount <= 15% (got $${arr.toLocaleString("en-US")} / ${discount}%)`,
            "Use submit_legal to follow the standard legal_review -> deal_desk approval path.",
          );
        }
        return { data: { fast_track: true, arr, discount } };
      }
      case "check_bool": {
        const ok = Boolean(args[0]);
        const field = String(args[1] ?? "flag");
        if (!ok) {
          return fail(
            "E_SECURITY_REQUIRED",
            id,
            `${field} must be approved before advancing`,
            "Complete the security questionnaire toggle (security_ok = true).",
          );
        }
        return { data: { [field]: true } };
      }
      case "check_dpa": {
        const region = String(args[0] ?? "US").toUpperCase();
        const dpaSigned = Boolean(args[1]);
        const mode = String(args[2] ?? "optional");
        if (mode === "strict" && !dpaSigned) {
          return fail(
            "E_DPA_REQUIRED",
            id,
            `EU GDPR policy requires a countersigned DPA for region ${region}`,
            "Toggle 'DPA Signed' on before advancing under the EU GDPR overlay.",
          );
        }
        return { data: { region, dpa_signed: dpaSigned, mode } };
      }
      case "lock_quote": {
        const arr = Number(args[0] ?? 0);
        const discount = Number(args[1] ?? 0);
        const netArr = Math.round(arr * (1 - discount / 100));
        ledger.push({
          id,
          op: opName,
          summary: `Locked quote net $${netArr.toLocaleString("en-US")}`,
          ok: true,
        });
        return { data: { locked: true, net_arr_usd: netArr } };
      }
      case "book_revenue": {
        const arr = Number(args[0] ?? 0);
        const discount = Number(args[1] ?? 0);
        const actor = String(args[2] ?? "ae");
        const netArr = Math.round(arr * (1 - discount / 100));
        ledger.push({
          id,
          op: opName,
          summary: `Booked $${netArr.toLocaleString("en-US")} net ARR by ${actor}`,
          ok: true,
        });
        return { data: { booked: true, net_arr_usd: netArr, booked_by: actor } };
      }
      case "provision_tenant": {
        const region = String(args[0] ?? "US");
        const outage = Boolean(args[1]);
        if (outage) {
          ledger.push({
            id,
            op: opName,
            summary: `Outage in ${region} -> fault_to rollback_hold`,
            ok: false,
          });
          return fail(
            "E_PROVISION_OUTAGE",
            id,
            `tenant provisioning API 503 in region ${region}`,
            "Transition routed to rollback_hold via fault_to; clear 'Simulate Outage' and reopen.",
          );
        }
        ledger.push({ id, op: opName, summary: `Provisioned ${region} customer tenant`, ok: true });
        return {
          data: { provisioned: true, region, tenant_id: `ten_${region.toLowerCase()}_080` },
        };
      }
      case "emit_rollback": {
        const actor = String(args[0] ?? "ae");
        ledger.push({ id, op: opName, summary: `Rollback hold cleared by ${actor}`, ok: true });
        return { data: { reopened: true, cleared_by: actor } };
      }
      default:
        return fail(
          "E_UNKNOWN_OP",
          id,
          `unregistered host op '${opName}'`,
          "Register op in createCrmHost().",
        );
    }
  }

  return { handleOp, ledger };
}

/**
 * Extract normalized passable and blocked edge views from an OP_PROBE result.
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
    if (typeof item === "string") {
      passMap.set(item, { edge: item, waived: [] });
    } else if (item && typeof item === "object") {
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
      faultTo: typeof edge.fault_to === "string" ? edge.fault_to : null,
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
 * Scripted deterministic AI SDR turn exercising block -> hint -> probe -> dry-run -> commit.
 * @param {ReturnType<typeof createExertClient>} client
 * @param {ReturnType<typeof createCrmHost>} host
 * @param {typeof DEFAULT_FACTS} baseFacts
 */
export function runAiSdrScenario(client, host, baseFacts) {
  const sdrFacts = {
    ...baseFacts,
    actor_role: "ai_sdr",
    arr_usd: 75000,
    discount_pct: 35,
    credit_tier: "A",
  };
  /** @type {Array<{ title: string, status: "blocked" | "probe" | "dry_run" | "committed", detail: string, envelope: unknown }>} */
  const steps = [];

  // 1. AI SDR naively attempts fast_track_close -> blocked by g_actor_close & g_fast_track_cap
  const blockedAttempt = client.step(
    { state: "draft", event: "fast_track_close", facts: sdrFacts, dry_run: false },
    host.handleOp,
  );
  const firstErr = blockedAttempt?.errors?.[0];
  steps.push({
    title: "1. AI SDR attempts unilateral fast_track_close ($75k / 35% off)",
    status: "blocked",
    detail: firstErr
      ? `${firstErr.code}: ${firstErr.msg?.[0] ?? ""} — Hint: ${firstErr.hint ?? ""}`
      : "Blocked by Phase-1 gates",
    envelope: blockedAttempt,
  });

  // 2. AI SDR probes legal outgoing edges from draft
  const probeRes = client.probe({ state: "draft", event: null, facts: sdrFacts }, host.handleOp);
  const passableList = Array.isArray(probeRes?.data?.passable) ? probeRes.data.passable : [];
  const nextEvent = passableList[0]?.on ?? "submit_legal";
  steps.push({
    title: "2. AI SDR runs OP_PROBE on 'draft' to mask legal actions",
    status: "probe",
    detail: `Found ${passableList.length} passable transition(s): '${nextEvent}'`,
    envelope: probeRes,
  });

  // 3. Dry-run Phase-1 gates without running effects
  const dryRes = client.step(
    { state: "draft", event: nextEvent, facts: sdrFacts, dry_run: true },
    host.handleOp,
  );
  steps.push({
    title: `3. AI SDR previews '${nextEvent}' with dry_run=true`,
    status: "dry_run",
    detail: dryRes?.data
      ? `Phase-1 passed -> target '${dryRes.data.to}' (0 side effects executed)`
      : `Dry-run blocked: ${dryRes?.errors?.[0]?.code ?? "unknown"}`,
    envelope: dryRes,
  });

  // 4. Commit transition
  const commitRes = client.step(
    { state: "draft", event: nextEvent, facts: sdrFacts, dry_run: false },
    host.handleOp,
  );
  steps.push({
    title: `4. AI SDR commits '${nextEvent}' (Phase-1 gates -> Phase-2 t_lock_quote)`,
    status: commitRes?.data?.to ? "committed" : "blocked",
    detail: commitRes?.data?.to
      ? `Transitioned draft -> ${commitRes.data.to} (locked net ARR $${commitRes.data.effects?.t_lock_quote?.net_arr_usd?.toLocaleString("en-US") ?? ""})`
      : `Commit failed: ${commitRes?.errors?.[0]?.code ?? "unknown"}`,
    envelope: commitRes,
  });

  return {
    facts: sdrFacts,
    nextState: commitRes?.data?.to ?? "draft",
    steps,
  };
}
