// @ts-check
import { da, vis } from "lmnop/davis";
import { lmn } from "lmnop/dom";
import { gesture } from "lmnop/gesture";
import { lay } from "lmnop/lay";
import { loop } from "lmnop/loop";
import { op } from "lmnop/op";
import { icon } from "../icons.js";
import {
  expandSubgraph,
  indexCanonGraph,
  PILL_H,
  pickSeedNodes,
  pillEdgePath,
} from "./src_graph.js";
import {
  computeLineDiff,
  diffInlineSpan,
  formatLineNo,
  highlightCanonBuffer,
  highlightJson,
  on,
  validateCanonLines,
} from "./src_highlight.js";

/**
 * @typedef {import("../api.d.ts").AuthMeRes} AuthMeRes
 * @typedef {import("../api.d.ts").CanonRes} CanonRes
 * @typedef {import("../api.d.ts").FsEntry} FsEntry
 * @typedef {import("../api.d.ts").FsListRes} FsListRes
 * @typedef {import("../api.d.ts").SaveCanonRes} SaveCanonRes
 * @typedef {import("../api.d.ts").Envelope<AuthMeRes>} AuthMeEnv
 * @typedef {import("../api.d.ts").Envelope<CanonRes>} CanonEnv
 * @typedef {import("../api.d.ts").Envelope<FsListRes>} FsListEnv
 * @typedef {import("../api.d.ts").Envelope<SaveCanonRes>} SaveEnv
 * @typedef {import("../api.d.ts").Envelope<unknown>} GenericEnv
 * @typedef {import("lmnop/lay").StageSpec} StageSpec
 * @typedef {import("lmnop/lay").LayoutSnapshot} LayoutSnapshot
 */

/**
 * @typedef {{
 *   name: string,
 *   description: string,
 *   sampleArgs: string
 * }} McpToolMeta
 */

/**
 * @typedef {{
 *   lineIndex: number,
 *   kind: string,
 *   id: string,
 *   enabled: boolean,
 *   toggleable: boolean,
 *   detail: string
 * }} ParsedRow
 */

/**
 * @typedef {{
 *   authenticated: boolean,
 *   authRequired: boolean,
 *   actor: string,
 *   loginErr: string,
 *   themePref: "light" | "system" | "dark",
 *   cvd: boolean,
 *   showExplorer: boolean,
 *   viewMode: "list" | "group",
 *   editorTab: "editor" | "graph" | "fsa" | "sim",
 *   graphLayer: "all" | "fsa" | "dag" | "rbac",
 *   selectedEdgeId: string,
 *   graphRev: number,
 *   wrapLines: boolean,
 *   showDiff: boolean,
 *   fsaDryRun: boolean,
 *   workspace: string,
 *   primaryFile: string,
 *   searchQuery: string,
 *   selectedLine: number,
 *   fingerprint: string,
 *   csrf: string,
 *   savedText: string,
 *   rawText: string,
 *   busy: boolean,
 *   statusText: string,
 *   statusOk: boolean,
 *   fsDir: string,
 *   fsEntries: FsEntry[],
 *   mcpTools: McpToolMeta[],
 *   selectedTool: string,
 *   mcpArgsText: string,
 *   mcpLatencyMs: number,
 *   mcpHasStructured: boolean,
 *   mcpStructuredText: string,
 *   mcpParsedText: string,
 *   mcpRawText: string,
 *   mcpStatus: string,
 *   fsaOutText: string
 * }} AppState
 */

const LAYOUT_STORAGE_KEY = "exert_layar_v3";
const UI_STATE_KEY = "exert_ui_state_v1";

/**
 * @returns {{ editorTab: "editor" | "graph" | "fsa" | "sim", fsDir: string, showExplorer: boolean | null }}
 */
function loadUiState() {
  /** @type {{ editorTab: "editor" | "graph" | "fsa" | "sim", fsDir: string, showExplorer: boolean | null }} */
  const def = { editorTab: "editor", fsDir: "", showExplorer: null };
  if (typeof localStorage === "undefined") return def;
  try {
    const raw = localStorage.getItem(UI_STATE_KEY);
    if (!raw) return def;
    const parsed = JSON.parse(raw);
    if (
      parsed?.editorTab === "editor" ||
      parsed?.editorTab === "graph" ||
      parsed?.editorTab === "fsa" ||
      parsed?.editorTab === "sim"
    ) {
      def.editorTab = parsed.editorTab;
    }
    if (typeof parsed?.fsDir === "string") def.fsDir = parsed.fsDir;
    if (typeof parsed?.showExplorer === "boolean") def.showExplorer = parsed.showExplorer;
  } catch {
    // ignore corrupted storage
  }
  return def;
}

const initialUi = loadUiState();

function saveUiState() {
  if (typeof localStorage === "undefined") return;
  try {
    localStorage.setItem(
      UI_STATE_KEY,
      JSON.stringify({
        editorTab: state.editorTab,
        fsDir: state.fsDir,
        showExplorer: state.showExplorer,
      }),
    );
  } catch {
    // ignore storage quota errors
  }
}

const rawTheme = localStorage.getItem("exert_theme_pref");
/** @type {"light" | "system" | "dark"} */
const initialThemePref =
  rawTheme === "light" || rawTheme === "dark" || rawTheme === "system" ? rawTheme : "system";
const initialCvd = localStorage.getItem("exert_cvd") === "1";

const mediaLight = window.matchMedia("(prefers-color-scheme: light)");

/** @param {"light" | "system" | "dark"} pref */
function applyThemePref(pref) {
  const resolved = pref === "system" ? (mediaLight.matches ? "light" : "dark") : pref;
  document.documentElement.dataset.theme = resolved;
}
applyThemePref(initialThemePref);
document.documentElement.dataset.cvd = initialCvd ? "1" : "0";

/** @param {number} v */
const snapPx = (v) => Math.round(v);

/** @type {Set<string>} */
const expandedGraphKeys = new Set();
/** @type {Map<string, { x: number, y: number }>} */
const pinnedGraphPos = new Map();

/** @type {ReturnType<typeof indexCanonGraph>} */
let sharedGraphIndex = {
  tuples: [],
  nodes: new Map(),
  links: [],
  inMap: new Map(),
  outMap: new Map(),
};
let sharedGraphRaw = "\0";

function getGraphIndex() {
  if (sharedGraphRaw !== state.rawText) {
    sharedGraphRaw = state.rawText;
    sharedGraphIndex = indexCanonGraph(state.rawText);
  }
  return sharedGraphIndex;
}

/** @type {import("lmnop/op").Stateful<AppState>} */
const state = op.state({
  authenticated: false,
  authRequired: false,
  actor: "local.dev",
  loginErr: "",
  themePref: initialThemePref,
  cvd: initialCvd,
  showExplorer: initialUi.showExplorer ?? true,
  viewMode: "list",
  editorTab: initialUi.editorTab,
  graphLayer: "all",
  selectedEdgeId: "",
  graphRev: 0,
  wrapLines: localStorage.getItem("exert_wrap") === "1",
  showDiff: false,
  fsaDryRun: false,
  workspace: "exert",
  primaryFile: ".exert.jsonl",
  searchQuery: "",
  selectedLine: 0,
  fingerprint: "—",
  csrf: "",
  savedText: "",
  rawText: "",
  busy: false,
  statusText: "Checking session…",
  statusOk: true,
  fsDir: initialUi.fsDir,
  fsEntries: [],
  mcpTools: [],
  selectedTool: "exert_check",
  mcpArgsText: "{\n}",
  mcpLatencyMs: 0,
  mcpHasStructured: true,
  mcpStructuredText: "// Run tools/call to inspect structuredContent",
  mcpParsedText: "",
  mcpRawText: "// Raw JSON-RPC response envelope",
  mcpStatus: "ready",
  fsaOutText: "// Probe or Step JSON envelope appears here",
});

mediaLight.addEventListener("change", () => {
  if (state.themePref === "system") applyThemePref("system");
});

/** @type {HTMLInputElement | null} */
let activeSearchInput = null;

window.addEventListener(
  "keydown",
  (ev) => {
    if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "k") {
      ev.preventDefault();
      ev.stopPropagation();
      if (activeSearchInput) {
        activeSearchInput.focus();
        activeSearchInput.select();
      }
    } else if (
      ev.key === "Escape" &&
      activeSearchInput &&
      document.activeElement === activeSearchInput
    ) {
      activeSearchInput.value = "";
      state.searchQuery = "";
      activeSearchInput.blur();
    }
  },
  { capture: true },
);

/** @param {string} templateId */
function useTemplate(templateId) {
  const tpl = /** @type {HTMLTemplateElement | null} */ (document.getElementById(templateId));
  const frag = tpl
    ? /** @type {DocumentFragment} */ (tpl.content.cloneNode(true))
    : document.createDocumentFragment();
  /** @type {Record<string, HTMLElement>} */
  const refs = {};
  for (const el of frag.querySelectorAll("[data-ref]")) {
    const key = el.getAttribute("data-ref");
    if (key) refs[key] = /** @type {HTMLElement} */ (el);
  }
  return { frag, refs };
}

/** @param {number} bytes */
function fmtCompactBytes(bytes) {
  if (bytes < 1024) return `${bytes}B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)}K`;
  return `${(bytes / (1024 * 1024)).toFixed(1)}M`;
}

/**
 * @param {string} raw
 * @returns {ParsedRow[]}
 */
function parseRecords(raw) {
  /** @type {ParsedRow[]} */
  const rows = [];
  const lines = raw.split("\n");
  for (let i = 0; i < lines.length; i++) {
    const trimmed = lines[i].trim();
    if (!trimmed) continue;
    try {
      /** @type {Record<string, unknown>} */
      const rec = JSON.parse(trimmed);
      const kind = typeof rec.kind === "string" ? rec.kind : "unknown";
      const id = typeof rec.id === "string" ? rec.id : "—";
      const enabled = rec.enabled !== false;
      const toggleable = kind !== "meta" && kind !== "decision";
      const detail =
        kind === "edge"
          ? `${String(rec.from ?? "")} --[${String(rec.on ?? "")}]--> ${String(rec.to ?? "")}`
          : Array.isArray(rec.cmd)
            ? rec.cmd.map(String).join(" ")
            : Array.isArray(rec.allow)
              ? rec.allow.map(String).join(", ")
              : String(
                  rec.kdf_env ??
                    rec.token_env ??
                    rec.op ??
                    rec.session_env ??
                    rec.desc ??
                    rec.title ??
                    rec.root ??
                    "",
                );
      rows.push({ lineIndex: i, kind, id, enabled, toggleable, detail });
    } catch {
      rows.push({
        lineIndex: i,
        kind: "error",
        id: "syntax",
        enabled: false,
        toggleable: false,
        detail: trimmed.slice(0, 64),
      });
    }
  }
  return rows;
}

/**
 * @param {ParsedRow[]} rows
 * @param {number} totalLines
 */
function computeKpis(rows, totalLines) {
  const counts = {
    gate: { a: 0, t: 0 },
    tool: { a: 0, t: 0 },
    fact: { a: 0, t: 0 },
    edge: { a: 0, t: 0 },
    actor: { a: 0, t: 0 },
    acl: { a: 0, t: 0 },
    decision: { a: 0, t: 0 },
  };
  for (const r of rows) {
    if (r.kind in counts) {
      const c = counts[/** @type {keyof typeof counts} */ (r.kind)];
      c.t += 1;
      if (r.enabled) c.a += 1;
    }
  }
  return {
    counts,
    cards: [
      {
        label: "LINES",
        iconName: "list",
        color: "var(--accent)",
        active: totalLines,
        metric: /** @type {string | null} */ (null),
        unit: "",
      },
      {
        label: "MCP LATENCY",
        iconName: "gate",
        color: "var(--k-gate)",
        active: 0,
        metric: "exert.mcp.ms",
        unit: "ms",
      },
      {
        label: "ADMIN LATENCY",
        iconName: "tool",
        color: "var(--k-tool)",
        active: 0,
        metric: "exert.admin.ms",
        unit: "ms",
      },
      {
        label: "FRAME P95",
        iconName: "fact",
        color: "var(--k-fact)",
        active: 0,
        metric: "rum.raf_p95_ms",
        unit: "ms",
      },
      {
        label: "FPS",
        iconName: "edge",
        color: "var(--k-edge)",
        active: 0,
        metric: "rum.fps",
        unit: "fps",
      },
      {
        label: "RUM RTT",
        iconName: "actor",
        color: "var(--k-actor)",
        active: 0,
        metric: "rum.rtt_ms",
        unit: "ms",
      },
      {
        label: "INPUT DELAY",
        iconName: "acl",
        color: "var(--k-acl)",
        active: 0,
        metric: "rum.inp_ms",
        unit: "ms",
      },
      {
        label: "JS HEAP",
        iconName: "decision",
        color: "var(--k-decision)",
        active: 0,
        metric: "rum.heap_mb",
        unit: "MB",
      },
    ],
  };
}

/**
 * Toggle `enabled` on a JSONL line WITHOUT JSON.stringify reformatting (preserves floats like 90.0).
 * @param {number} lineIndex
 * @param {boolean} nextEnabled
 */
function toggleRowEnabled(lineIndex, nextEnabled) {
  const lines = state.rawText.split("\n");
  const raw = lines[lineIndex];
  if (!raw) return;
  try {
    JSON.parse(raw);
  } catch {
    state.statusOk = false;
    state.statusText = `Line ${lineIndex + 1} has invalid JSON`;
    return;
  }

  let updated = raw;
  const enabledPropRe = /,\s*"enabled"\s*:\s*(?:true|false)|"enabled"\s*:\s*(?:true|false)\s*,?/;
  if (nextEnabled) {
    updated = raw.replace(enabledPropRe, "");
  } else if (/"enabled"\s*:\s*(?:true|false)/.test(raw)) {
    updated = raw.replace(/"enabled"\s*:\s*(?:true|false)/, '"enabled":false');
  } else {
    const closeIdx = raw.lastIndexOf("}");
    if (closeIdx > 0) {
      const before = raw.slice(0, closeIdx).trimEnd();
      const sep = before.endsWith("{") ? "" : ",";
      updated = `${raw.slice(0, closeIdx)}${sep}"enabled":false${raw.slice(closeIdx)}`;
    }
  }
  lines[lineIndex] = updated;
  state.rawText = lines.join("\n");
  state.selectedLine = lineIndex;
}

/** @param {number} lineIndex */
function undoRowAt(lineIndex) {
  const diff = computeLineDiff(state.savedText, state.rawText);
  const curLines = state.rawText.split("\n");
  if (diff.addedIndices.has(lineIndex)) {
    curLines.splice(lineIndex, 1);
  } else if (diff.oldByNewIdx.has(lineIndex)) {
    curLines[lineIndex] = diff.oldByNewIdx.get(lineIndex) ?? "";
  }
  state.rawText = curLines.join("\n");
  state.selectedLine = Math.min(state.selectedLine, Math.max(0, curLines.length - 1));
  state.statusOk = true;
  state.statusText = `Reverted line ${lineIndex + 1}`;
}

/**
 * @param {number} insertIndex
 * @param {string} kind
 */
function insertRowAt(insertIndex, kind) {
  const safeKind = kind === "meta" || kind === "error" || kind === "unknown" ? "fact" : kind;
  const id = `${safeKind}.new_${Date.now().toString(36).slice(-4)}`;
  /** @type {Record<string, Record<string, unknown>>} */
  const templates = {
    fact: { kind: "fact", id, default: "", desc: "New fact" },
    tool: { kind: "tool", id, cmd: ["echo", "ok"], desc: "New tool" },
    gate: { kind: "gate", id, cmd: ["true"], desc: "New gate" },
    edge: { kind: "edge", id, from: "dev", on: "submit", to: "checked", gates: [] },
    acl: { kind: "acl", id, allow: ["admin:read"] },
    actor: { kind: "actor", id, roles: ["role.admin"], token_env: "NEW_ACTOR_TOKEN_SHA256" },
    decision: {
      kind: "decision",
      id,
      title: "Architecture decision",
      reason: "Explain why",
      ts: new Date().toISOString().slice(0, 10),
    },
  };
  const line = JSON.stringify(templates[safeKind] ?? { kind: safeKind, id });
  const lines = state.rawText.split("\n");
  let idx = Math.max(0, Math.min(lines.length, insertIndex));
  if (idx === lines.length && lines.length > 0 && lines[lines.length - 1] === "") {
    idx = lines.length - 1;
  }
  lines.splice(idx, 0, line);
  state.rawText = lines.join("\n");
  state.selectedLine = idx;
  state.statusOk = true;
  state.statusText = `Inserted ${safeKind} '${id}' at :${idx + 1}`;
}

/**
 * @param {string} rawJson
 * @returns {Record<string, unknown>}
 */
function parseJsonObject(rawJson) {
  const trimmed = rawJson.trim();
  if (!trimmed) return {};
  const parsed = JSON.parse(trimmed);
  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
    throw new Error("Input must be a JSON object");
  }
  return /** @type {Record<string, unknown>} */ (parsed);
}

async function checkSession() {
  try {
    const res = await fetch("/admin/me");
    /** @type {AuthMeEnv} */
    const body = await res.json();
    if (res.ok && "data" in body) {
      state.authenticated = true;
      state.authRequired = body.data.auth_required;
      state.actor = body.data.actor;
      state.csrf = body.data.csrf;
      state.loginErr = "";
      await Promise.all([loadCanon(), loadFs(state.fsDir), loadMcpTools()]);
      startTelemetryStream();
      return;
    }
  } catch {
    // fall through to login
  }
  state.authenticated = false;
  state.authRequired = true;
}

/**
 * @param {string} actor
 * @param {string} password
 */
async function login(actor, password) {
  await op({ key: "login", timeout: 10_000 }, async ({ signal }) => {
    state.busy = true;
    state.loginErr = "";
    const res = await fetch("/admin/login", {
      method: "POST",
      signal,
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ actor, password }),
    });
    /** @type {AuthMeEnv} */
    const body = await res.json();
    state.busy = false;
    if (res.ok && "data" in body) {
      state.authenticated = true;
      state.authRequired = body.data.auth_required;
      state.actor = body.data.actor;
      state.csrf = body.data.csrf;
      await Promise.all([loadCanon(), loadFs(state.fsDir), loadMcpTools()]);
      startTelemetryStream();
      return;
    }
    state.loginErr =
      "errors" in body && body.errors[0]?.msg?.[0]
        ? body.errors[0].msg[0]
        : `Login failed (${res.status})`;
  });
}

async function logout() {
  await fetch("/admin/logout", {
    method: "POST",
    headers: { "X-Exert-Csrf": state.csrf },
  });
  state.authenticated = false;
  state.rawText = "";
  state.savedText = "";
}

async function loadCanon() {
  await op({ key: "canon", timeout: 10_000 }, async ({ signal }) => {
    state.busy = true;
    const res = await fetch("/admin/canon", { signal });
    /** @type {CanonEnv} */
    const body = await res.json();
    if (!res.ok || !("data" in body)) {
      state.statusOk = false;
      state.statusText = `Canon load failed (${res.status})`;
      state.busy = false;
      return;
    }
    const { fingerprint, csrf, workspace, primary_file, files } = body.data;
    const content = files[primary_file] ?? Object.values(files)[0] ?? "";
    state.workspace = workspace;
    state.primaryFile = primary_file;
    state.fingerprint = fingerprint;
    state.csrf = csrf;
    state.savedText = content;
    state.rawText = content;
    expandedGraphKeys.clear();
    pinnedGraphPos.clear();
    state.selectedEdgeId = "";
    state.graphRev += 1;
    state.statusOk = true;
    state.statusText = `Loaded ${primary_file}`;
    state.busy = false;
  });
}

/** @param {string} dir */
async function loadFs(dir) {
  await op({ key: "fs", timeout: 8_000 }, async ({ signal }) => {
    const qs = dir ? `?dir=${encodeURIComponent(dir)}` : "";
    const res = await fetch(`/admin/fs${qs}`, { signal });
    /** @type {FsListEnv} */
    const body = await res.json();
    if (res.ok && "data" in body) {
      state.workspace = body.data.workspace;
      state.fsDir = body.data.dir;
      state.fsEntries = body.data.entries;
    }
  });
}

async function saveCanon() {
  await op({ key: "save", timeout: 10_000 }, async ({ signal }) => {
    state.busy = true;
    state.statusText = "Saving…";
    const res = await fetch("/admin/save", {
      method: "POST",
      signal,
      headers: {
        "Content-Type": "application/json",
        "X-Exert-Csrf": state.csrf,
      },
      body: JSON.stringify({
        fingerprint: state.fingerprint,
        content: state.rawText,
      }),
    });
    /** @type {SaveEnv} */
    const body = await res.json();
    if (res.ok && "data" in body) {
      state.fingerprint = body.data.fingerprint;
      state.savedText = state.rawText;
      state.showDiff = false;
      state.statusOk = true;
      state.statusText = `Saved (${state.fingerprint.slice(0, 8)})`;
      void loadMcpTools();
    } else {
      state.statusOk = false;
      state.statusText = `Save rejected (${res.status})`;
    }
    state.busy = false;
  });
}

async function loadMcpTools() {
  try {
    const res = await fetch("/mcp", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "tools/list", params: {} }),
    });
    const rpc = await res.json();
    const list = Array.isArray(rpc?.result?.tools) ? rpc.result.tools : [];
    /** @type {McpToolMeta[]} */
    const tools = list.map((/** @type {Record<string, unknown>} */ t) => {
      const name = String(t.name ?? "tool");
      const description = String(t.description ?? "");
      const schema =
        /** @type {{ properties?: Record<string, { type?: string, default?: unknown }>, required?: string[] } | undefined} */ (
          t.inputSchema
        );
      const required = new Set(Array.isArray(schema?.required) ? schema.required : []);
      /** @type {Record<string, unknown>} */
      const sample = {};
      if (schema?.properties) {
        for (const [k, prop] of Object.entries(schema.properties)) {
          if (!required.has(k)) continue;
          if (prop && "default" in prop && prop.default !== undefined) {
            sample[k] = prop.default;
          } else {
            sample[k] =
              prop?.type === "boolean"
                ? false
                : prop?.type === "array"
                  ? []
                  : prop?.type === "object"
                    ? {}
                    : prop?.type === "number" || prop?.type === "integer"
                      ? 0
                      : "";
          }
        }
      }
      return { name, description, sampleArgs: JSON.stringify(sample, null, 2) };
    });
    if (tools.length > 0) {
      state.mcpTools = tools;
      const active = tools.find((t) => t.name === state.selectedTool) ?? tools[0];
      state.selectedTool = active.name;
      state.mcpArgsText = active.sampleArgs;
    }
  } catch {
    // ignore if mcp is unreachable
  }
}

async function invokeSelectedMcpTool() {
  /** @type {Record<string, unknown>} */
  let argsObj = {};
  try {
    argsObj = parseJsonObject(state.mcpArgsText);
  } catch (err) {
    state.mcpStatus = err instanceof Error ? err.message : "Invalid arguments JSON";
    return;
  }
  await op({ key: "mcp", timeout: 30_000 }, async ({ signal }) => {
    state.busy = true;
    state.mcpStatus = "running…";
    const t0 = performance.now();
    const res = await fetch("/mcp", {
      method: "POST",
      signal,
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        jsonrpc: "2.0",
        id: Date.now(),
        method: "tools/call",
        params: { name: state.selectedTool, arguments: argsObj },
      }),
    });
    state.mcpLatencyMs = Math.max(1, Math.round(performance.now() - t0));
    const rpc = await res.json();
    state.mcpRawText = JSON.stringify(rpc, null, 2);

    if (rpc?.result?.structuredContent !== undefined) {
      state.mcpHasStructured = true;
      state.mcpStructuredText = JSON.stringify(rpc.result.structuredContent, null, 2);
      state.mcpParsedText = "";
    } else {
      state.mcpHasStructured = false;
      state.mcpStructuredText = "";
      const content = rpc?.result?.content;
      if (Array.isArray(content) && content.length > 0) {
        const texts = content
          .filter((/** @type {unknown} */ c) =>
            Boolean(c && typeof (/** @type {{ text?: unknown }} */ (c).text) === "string"),
          )
          .map((/** @type {unknown} */ c) => {
            const txt = String(/** @type {{ text: string }} */ (c).text);
            try {
              return JSON.stringify(JSON.parse(txt), null, 2);
            } catch {
              return txt;
            }
          });
        state.mcpParsedText = texts.join("\n---\n") || JSON.stringify(content, null, 2);
      } else {
        state.mcpParsedText = JSON.stringify(rpc?.result ?? rpc?.error ?? rpc, null, 2);
      }
    }

    const ok = res.ok && !rpc?.error && rpc?.result?.isError !== true;
    state.mcpStatus = ok ? "ok" : "error";
    state.busy = false;
  });
}

/**
 * @param {"probe" | "step"} mode
 * @param {string} fsaState
 * @param {string} fsaEvent
 * @param {string} rawFacts
 * @param {boolean} dryRun
 */
async function runFsa(mode, fsaState, fsaEvent, rawFacts, dryRun) {
  /** @type {Record<string, unknown>} */
  let facts = {};
  try {
    facts = parseJsonObject(rawFacts);
  } catch (err) {
    state.statusOk = false;
    state.statusText = err instanceof Error ? err.message : "Invalid facts JSON";
    return;
  }
  await op({ key: "fsa", timeout: 15_000 }, async ({ signal }) => {
    state.busy = true;
    const endpoint = mode === "probe" ? "/admin/probe" : "/admin/step";
    const payload =
      mode === "probe"
        ? { state: fsaState, event: fsaEvent || undefined, facts }
        : { state: fsaState, event: fsaEvent, dry_run: dryRun, facts };
    /** @type {Record<string, string>} */
    const headers = { "Content-Type": "application/json" };
    if (mode === "step") headers["X-Exert-Csrf"] = state.csrf;

    const res = await fetch(endpoint, {
      method: "POST",
      signal,
      headers,
      body: JSON.stringify(payload),
    });
    /** @type {GenericEnv} */
    const body = await res.json();
    state.statusOk = res.ok && !("errors" in body);
    state.statusText = state.statusOk ? `${mode} ok` : `${mode} rejected (${res.status})`;
    state.fsaOutText = JSON.stringify(body, null, 2);
    state.busy = false;
  });
}

/**
 * @param {number} insertIndex
 * @param {string} kind
 */
function buildHairline(insertIndex, kind) {
  const safeKind = kind === "meta" || kind === "error" || kind === "unknown" ? "fact" : kind;
  return /** @type {HTMLButtonElement} */ (
    lmn(
      "button",
      {
        type: "button",
        class: "hairline-insert",
        tabindex: -1,
        title: `Insert ${safeKind} at line ${insertIndex + 1}`,
        "aria-label": `Insert ${safeKind} at line ${insertIndex + 1}`,
        do: on({
          mousemove(/** @type {MouseEvent} */ ev) {
            const btn = /** @type {HTMLElement} */ (ev.currentTarget);
            const rect = btn.getBoundingClientRect();
            const px = Math.max(16, Math.min(rect.width - 16, ev.clientX - rect.left));
            btn.style.setProperty("--plus-x", `${px}px`);
          },
          mouseleave(/** @type {MouseEvent} */ ev) {
            const btn = /** @type {HTMLElement} */ (ev.currentTarget);
            btn.style.setProperty("--plus-x", "50%");
          },
          click: () => insertRowAt(insertIndex, safeKind),
        }),
      },
      [lmn("span", { class: "hairline-plus" }, "+")],
    )
  );
}

/**
 * @param {ParsedRow} r
 * @param {number} totalLines
 * @param {boolean} isEdited
 * @param {number} deg
 * @param {HTMLElement} recordsHost
 */
function buildRowCard(r, totalLines, isEdited, deg, recordsHost) {
  const row = useTemplate("tpl-row");
  const card = row.refs.card;
  const isSelected = r.lineIndex === state.selectedLine;
  const cardCls = ["row-card", isSelected ? "selected" : "", !r.enabled ? "is-disabled" : ""]
    .filter(Boolean)
    .join(" ");

  lmn(card, {
    class: cardCls,
    "data-line": String(r.lineIndex),
    "aria-selected": isSelected ? "true" : "false",
    do: on({
      click() {
        state.selectedEdgeId = "";
        state.selectedLine = r.lineIndex;
        if (state.editorTab === "graph" && r.kind !== "meta" && r.kind !== "decision") {
          const candidateKey = `${r.kind}:${r.id}`;
          if (!expandedGraphKeys.has(candidateKey)) {
            expandedGraphKeys.add(candidateKey);
            state.graphRev += 1;
          }
        }
      },
      keydown(/** @type {KeyboardEvent} */ ev) {
        if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
          ev.preventDefault();
          const cards = Array.from(recordsHost.querySelectorAll(".row-card"));
          const idx = cards.indexOf(card);
          const nextIdx = ev.key === "ArrowDown" ? idx + 1 : idx - 1;
          const target = /** @type {HTMLElement | undefined} */ (cards[nextIdx]);
          if (target) {
            const nextLine = Number(target.dataset.line ?? "0");
            state.selectedLine = nextLine;
            queueMicrotask(() => {
              const el = /** @type {HTMLElement | null} */ (
                recordsHost.querySelector(`.row-card[data-line="${nextLine}"]`)
              );
              el?.focus();
            });
          }
        } else if (ev.key === " " && r.toggleable) {
          ev.preventDefault();
          toggleRowEnabled(r.lineIndex, !r.enabled);
          queueMicrotask(() => {
            const el = /** @type {HTMLElement | null} */ (
              recordsHost.querySelector(`.row-card[data-line="${r.lineIndex}"]`)
            );
            el?.focus();
          });
        }
      },
    }),
  });

  lmn(row.refs.lineNo, null, formatLineNo(r.lineIndex + 1, totalLines));

  if (r.kind === "meta") {
    lmn(row.refs.idPill, { hidden: true });
    lmn(row.refs.metaInline, { hidden: false }, [
      lmn("span", { class: "fp" }, `fp:${state.fingerprint.slice(0, 8)}`),
      lmn(
        "span",
        { class: state.authRequired ? "badge ok" : "badge" },
        state.authRequired ? state.actor : "local.dev",
      ),
    ]);
    lmn(row.refs.detail, { class: "row-detail meta-badges" }, [
      lmn("span", { class: "badge ws-badge" }, [icon("folder"), state.workspace]),
      lmn("span", { class: "badge file-badge" }, [icon("file"), state.primaryFile]),
    ]);
  } else {
    const pillCls = ["kind-pill", "row-id-pill", `kind-${r.kind}`, !r.enabled ? "is-disabled" : ""]
      .filter(Boolean)
      .join(" ");
    lmn(
      row.refs.idPill,
      {
        class: pillCls,
        "aria-pressed": r.toggleable ? (r.enabled ? "true" : "false") : null,
        title: r.toggleable
          ? `Click pill to ${r.enabled ? "disable" : "enable"} ${r.kind} '${r.id}'`
          : `${r.kind} ${r.id}`,
        do: r.toggleable
          ? on("click", (/** @type {MouseEvent} */ ev) => {
              ev.stopPropagation();
              toggleRowEnabled(r.lineIndex, !r.enabled);
            })
          : undefined,
      },
      [
        lmn("span", { class: "icon-slot" }, [icon(r.kind)]),
        lmn("span", { class: "pill-id-text" }, r.id),
        deg > 0 ? lmn("span", { class: "pill-deg" }, `(${deg})`) : "",
      ],
    );
    lmn(row.refs.detail, null, r.detail);
  }

  lmn(row.refs.rowDirty, { hidden: !isEdited }, [icon("diamond")]);
  lmn(
    row.refs.undoBtn,
    {
      hidden: !isEdited,
      do: on("click", (/** @type {MouseEvent} */ ev) => {
        ev.stopPropagation();
        undoRowAt(r.lineIndex);
      }),
    },
    [icon("undo")],
  );

  return row.frag;
}

const TELEMETRY_MAX_PTS = 60;
/** @type {Map<string, Array<{ t: number, v: number }>>} */
const telemetrySeries = new Map();
/** @type {Map<string, { host: HTMLElement, valEl: HTMLElement, unit: string, vis: import("lmnop/davis").Visual | null, frame: import("lmnop/davis").Frame | null }>} */
const kpiVisuals = new Map();
/** @type {Set<string>} */
const dirtyMetrics = new Set();
let kpiPaintScheduled = false;
let telemetryStarted = false;

function flushKpiCharts() {
  kpiPaintScheduled = false;
  if (typeof document !== "undefined" && (document.hidden || loop.pressure() >= 2)) return;

  // Paint at most 1 dirty chart per rAF to prevent multi-chart layout thrash
  const nextIter = dirtyMetrics.values().next();
  if (nextIter.done) return;
  const metric = nextIter.value;
  dirtyMetrics.delete(metric);

  const entry = kpiVisuals.get(metric);
  const pts = telemetrySeries.get(metric);
  if (entry && pts && pts.length > 0) {
    const latest = pts[pts.length - 1].v;
    const digits = entry.unit === "fps" ? 0 : 1;
    lmn(entry.valEl, null, [
      latest.toFixed(digits),
      lmn("span", { class: "kpi-total" }, entry.unit),
    ]);
    const nowMs = Date.now();
    const cutoffMs = nowMs - 60_000;
    const lastPt = pts[pts.length - 1];
    const winPts = pts.filter((pt) => pt.t >= cutoffMs);

    /** @type {number[]} */
    const xArr = [];
    /** @type {number[]} */
    const yArr = [];
    let isStale = false;

    if (winPts.length === 0) {
      isStale = true;
      xArr.push(-60, 0);
      yArr.push(lastPt.v, lastPt.v);
    } else {
      for (const pt of winPts) {
        xArr.push(Math.min(0, (pt.t - nowMs) / 1000));
        yArr.push(pt.v);
      }
      const lastX = xArr[xArr.length - 1];
      if (lastX < -4) {
        isStale = true;
        xArr.push(0);
        yArr.push(lastPt.v);
      } else if (xArr.length === 1) {
        xArr.unshift(Math.max(-60, lastX - 1));
        yArr.unshift(lastPt.v);
      }
    }

    entry.host.classList.toggle("is-stale", isStale);

    const xs = new Float64Array(xArr);
    const ys = new Float64Array(yArr);
    const nextFrame = da.frame([xs, ys], { kind: "cols", cols: ["t", "v"] });
    const prevFrame = entry.frame;
    if (!entry.vis) {
      entry.vis = vis.line(nextFrame, {
        chrome: false,
        interactive: false,
        domainX: [-60, 0],
      });
      entry.host.replaceChildren(entry.vis);
    } else {
      entry.vis.set(nextFrame);
    }
    entry.frame = nextFrame;
    prevFrame?.release();
  }

  if (dirtyMetrics.size > 0) scheduleKpiPaint();
}

/** @param {string} [metric] */
function scheduleKpiPaint(metric) {
  if (metric) {
    dirtyMetrics.add(metric);
  } else {
    for (const k of kpiVisuals.keys()) dirtyMetrics.add(k);
  }
  if (kpiPaintScheduled || dirtyMetrics.size === 0) return;
  kpiPaintScheduled = true;
  loop.frame(() => flushKpiCharts(), { priority: "low" });
}

/** @param {{ metrics?: Array<{ ts_ns?: number, name?: string, value?: number }> }} snap */
function ingestTelemetrySnapshot(snap) {
  if (!snap || !Array.isArray(snap.metrics) || snap.metrics.length === 0) return;
  let changed = false;
  for (const m of snap.metrics) {
    if (!m?.name || typeof m.value !== "number" || !Number.isFinite(m.value)) continue;
    let arr = telemetrySeries.get(m.name);
    if (!arr) {
      arr = [];
      telemetrySeries.set(m.name, arr);
    }
    const t = (m.ts_ns ?? Date.now() * 1e6) / 1e6;
    if (arr.length > 0 && t <= arr[arr.length - 1].t) continue;
    arr.push({ t, v: m.value });
    if (arr.length > TELEMETRY_MAX_PTS) arr.splice(0, arr.length - TELEMETRY_MAX_PTS);
    dirtyMetrics.add(m.name);
    changed = true;
  }
  if (changed) scheduleKpiPaint();
}

let sashDragging = false;
if (typeof window !== "undefined") {
  window.addEventListener(
    "pointerdown",
    (ev) => {
      const el = /** @type {Element | null} */ (ev.target instanceof Element ? ev.target : null);
      if (!el?.closest("[role='separator'], [data-sash], .lay-sash, .layar-sash")) return;
      sashDragging = true;
      loop.pressure(3);
    },
    true,
  );
  const endDrag = () => {
    if (!sashDragging) return;
    sashDragging = false;
    loop.pressure(0);
    scheduleKpiPaint();
  };
  window.addEventListener("pointerup", endDrag, true);
  window.addEventListener("pointercancel", endDrag, true);
}

function startTelemetryStream() {
  if (telemetryStarted || typeof EventSource === "undefined") return;
  telemetryStarted = true;

  // Initial hydrate / offline ring fallback
  void fetch("/admin/telemetry/buffer", { credentials: "same-origin" })
    .then((r) => (r.ok ? r.json() : null))
    .then((env) => {
      if (env?.data) ingestTelemetrySnapshot(env.data);
    })
    .catch(() => {});

  const es = new EventSource("/admin/sse");
  es.addEventListener("telemetry", (ev) => {
    try {
      const snap = JSON.parse(/** @type {MessageEvent} */ (ev).data);
      ingestTelemetrySnapshot(snap);
    } catch {
      // ignore malformed frame
    }
  });

  /** @type {number | null} */
  let latestInpMs = null;
  if (typeof PerformanceObserver !== "undefined") {
    try {
      const po = new PerformanceObserver((list) => {
        for (const entry of list.getEntries()) {
          if (entry.duration > 0) latestInpMs = entry.duration;
        }
      });
      po.observe({ type: "event", buffered: true });
    } catch {
      // event timing unsupported
    }
  }

  // Periodic RUM beacon back into the local+OTLP tee
  setInterval(() => {
    if (typeof document !== "undefined" && document.hidden) return;
    const snap = loop.inspect();
    const fps = snap.frameP95Ms > 0 ? Math.min(120, 1000 / snap.frameP95Ms) : 60;
    const perfMem = /** @type {{ memory?: { usedJSHeapSize?: number } }} */ (performance).memory;
    /** @type {Array<{ name: string, value: number }>} */
    const metrics = [
      { name: "rum.raf_p95_ms", value: snap.frameP95Ms },
      { name: "rum.fps", value: fps },
    ];
    if (perfMem?.usedJSHeapSize) {
      metrics.push({ name: "rum.heap_mb", value: perfMem.usedJSHeapSize / (1024 * 1024) });
    }
    if (latestInpMs !== null) {
      metrics.push({ name: "rum.inp_ms", value: latestInpMs });
      latestInpMs = null;
    }
    scheduleKpiPaint();
    const t0 = performance.now();
    void fetch("/admin/rum", {
      method: "POST",
      credentials: "same-origin",
      headers: {
        "Content-Type": "application/json",
        "X-Exert-Csrf": state.csrf,
      },
      body: JSON.stringify({ metrics }),
    })
      .then((r) => {
        if (r.ok) {
          ingestTelemetrySnapshot({
            metrics: [
              { ts_ns: Date.now() * 1e6, name: "rum.rtt_ms", value: performance.now() - t0 },
            ],
          });
        }
      })
      .catch(() => {});
  }, 3000);
}

function mountKpiPane() {
  const { frag, refs } = useTemplate("tpl-pane-kpi");
  const kindOrder = /** @type {const} */ ([
    { kd: "gate", toggleable: true },
    { kd: "tool", toggleable: true },
    { kd: "fact", toggleable: true },
    { kd: "edge", toggleable: true },
    { kd: "actor", toggleable: true },
    { kd: "acl", toggleable: true },
    { kd: "decision", toggleable: false },
  ]);

  op.bind(
    () => `${state.rawText}\0${state.searchQuery}`,
    () => {
      const allLines = state.rawText.split("\n");
      const nonEmptyCount = allLines.filter((l) => l.trim().length > 0).length;
      const allRows = parseRecords(state.rawText);
      const { counts, cards } = computeKpis(allRows, nonEmptyCount);

      for (const entry of kpiVisuals.values()) {
        entry.vis?.destroy();
        entry.frame?.release();
      }
      kpiVisuals.clear();

      const kpiNodes = cards.map((k) => {
        const c = useTemplate("tpl-kpi");
        lmn(c.refs.kpiIcon, { style: `color: ${k.color}` }, [icon(k.iconName)]);
        lmn(c.refs.label, null, k.label);

        if (!k.metric) {
          lmn(c.refs.card, { class: "kpi-card is-lines" });
          lmn(c.refs.headVal, { hidden: false }, String(k.active));
          lmn(c.refs.val, { hidden: true });

          const pills = kindOrder
            .map((m) => ({ ...m, stat: counts[m.kd] }))
            .filter((m) => m.stat.t > 0)
            .map((m) => {
              const isOff = m.toggleable && m.stat.a === 0;
              const isFiltered = state.searchQuery === m.kd;
              const text = m.toggleable ? `${m.stat.a}/${m.stat.t}` : String(m.stat.t);
              const cls = [
                "kind-pill",
                "kpi-mini-pill",
                `kind-${m.kd}`,
                isOff ? "is-disabled" : "",
                isFiltered ? "is-selected" : "",
              ]
                .filter(Boolean)
                .join(" ");
              return lmn(
                "button",
                {
                  type: "button",
                  class: cls,
                  "data-kind-filter": m.kd,
                  title: `${m.kd}: ${text} (click to filter)`,
                  do: on("click", () => {
                    const nextQ = state.searchQuery === m.kd ? "" : m.kd;
                    state.searchQuery = nextQ;
                    if (activeSearchInput) activeSearchInput.value = nextQ;
                  }),
                },
                [
                  lmn("span", { class: "icon-slot" }, [icon(m.kd)]),
                  lmn("span", { class: "kpi-mini-count" }, text),
                ],
              );
            });
          lmn(c.refs.chartSlot, null, [lmn("div", { class: "kpi-kind-pills" }, pills)]);
        } else {
          const metricKey = k.metric;
          const unit = k.unit;
          const pts = telemetrySeries.get(metricKey);
          if (pts && pts.length > 0) {
            const digits = unit === "fps" ? 0 : 1;
            lmn(c.refs.val, null, [
              pts[pts.length - 1].v.toFixed(digits),
              lmn("span", { class: "kpi-total" }, unit),
            ]);
          } else {
            lmn(c.refs.val, null, "—");
          }
          if (c.refs.bgChart) {
            kpiVisuals.set(metricKey, {
              host: /** @type {HTMLElement} */ (c.refs.bgChart),
              valEl: /** @type {HTMLElement} */ (c.refs.val),
              unit,
              vis: /** @type {import("lmnop/davis").Visual | null} */ (null),
              frame: /** @type {import("lmnop/davis").Frame | null} */ (null),
            });
          }
        }
        return c.frag;
      });
      lmn(refs.kpiStrip, null, kpiNodes);
      scheduleKpiPaint();
    },
  );

  return /** @type {HTMLElement} */ (lmn("div", { class: "pane-fill" }, [frag]));
}

function mountRecordsPane() {
  const { frag, refs } = useTemplate("tpl-pane-records");
  const searchInput = /** @type {HTMLInputElement} */ (refs.searchInput);
  activeSearchInput = searchInput;

  lmn(refs.searchIcon, null, [icon("search")]);
  lmn(searchInput, {
    do: on({
      focus: () => lmn(refs.searchKbd, null, "Esc"),
      blur: () => lmn(refs.searchKbd, null, "Ctrl K"),
      input: () => {
        state.searchQuery = searchInput.value.trim().toLowerCase();
      },
    }),
  });

  lmn(refs.viewModeBtn, {
    do: on("click", () => {
      state.viewMode = state.viewMode === "list" ? "group" : "list";
    }),
  });

  op.bind(
    () => state.viewMode,
    (m) => {
      lmn(
        refs.viewModeBtn,
        {
          title: m === "list" ? "Switch to Grouped view" : "Switch to 1:1 list view",
        },
        [icon(m === "list" ? "list" : "layers")],
      );
    },
  );

  op.bind(
    () =>
      `${state.rawText}\0${state.savedText}\0${state.searchQuery}\0${state.viewMode}\0${state.selectedLine}\0${state.fingerprint}\0${state.workspace}\0${state.actor}`,
    () => {
      const allLines = state.rawText.split("\n");
      const diff = computeLineDiff(state.savedText, state.rawText);
      const allRows = parseRecords(state.rawText);
      const gIdx = getGraphIndex();
      const q = state.searchQuery;
      const rows = allRows.filter(
        (r) =>
          !q ||
          r.kind.toLowerCase().includes(q) ||
          r.id.toLowerCase().includes(q) ||
          r.detail.toLowerCase().includes(q),
      );

      const nonEmptyMax = Math.max(1, allRows.length);
      const maxLine = Math.max(nonEmptyMax, allLines.length - (allLines.at(-1) === "" ? 1 : 0));
      /** @param {ParsedRow} r */
      const isRowEdited = (r) => diff.editedIndices.has(r.lineIndex);
      /** @param {ParsedRow} r */
      const rowDegree = (r) => {
        const gn = gIdx.nodes.get(`${r.kind}:${r.id}`);
        return gn ? gn.inDeg + gn.outDeg : 0;
      };

      /** @type {Node[]} */
      const nodes = [];
      if (state.viewMode === "list") {
        if (rows.length === 0) {
          nodes.push(buildHairline(0, "fact"));
        } else {
          for (const r of rows) {
            nodes.push(buildRowCard(r, maxLine, isRowEdited(r), rowDegree(r), refs.recordsHost));
            nodes.push(buildHairline(r.lineIndex + 1, r.kind));
          }
        }
      } else {
        /** @type {Map<string, ParsedRow[]>} */
        const grouped = new Map();
        for (const r of rows) {
          const arr = grouped.get(r.kind) ?? [];
          arr.push(r);
          grouped.set(r.kind, arr);
        }
        for (const [kind, list] of grouped.entries()) {
          nodes.push(
            lmn("div", { class: "group-title" }, [
              lmn("span", { class: "icon-slot", style: `color: var(--k-${kind}, var(--muted))` }, [
                icon(kind),
              ]),
              `${kind} (${list.length})`,
            ]),
          );
          nodes.push(buildHairline(list[0].lineIndex, kind));
          for (const r of list) {
            nodes.push(buildRowCard(r, maxLine, isRowEdited(r), rowDegree(r), refs.recordsHost));
            nodes.push(buildHairline(r.lineIndex + 1, kind));
          }
        }
      }
      lmn(refs.recordsHost, null, nodes);
    },
  );

  return /** @type {HTMLElement} */ (lmn("div", { class: "pane-fill" }, [frag]));
}

function mountEditorPane() {
  const { frag, refs } = useTemplate("tpl-pane-editor");
  const editor = /** @type {HTMLTextAreaElement} */ (refs.editor);
  const fsaState = /** @type {HTMLInputElement} */ (refs.fsaState);
  const fsaEvent = /** @type {HTMLInputElement} */ (refs.fsaEvent);
  const fsaFacts = /** @type {HTMLInputElement} */ (refs.fsaFacts);
  const simArgInput = /** @type {HTMLTextAreaElement} */ (refs.simArgInput);

  lmn(refs.tabEditor, null, [icon("code"), "Editor"]);
  lmn(refs.tabGraph, null, [icon("graph"), "Graph"]);
  lmn(refs.tabFsa, null, [icon("play"), "FSA Probe / Step"]);
  lmn(refs.tabSim, null, [icon("terminal"), "Agent Simulator"]);
  lmn(
    refs.wrapBtn,
    {
      do: on("click", () => {
        state.wrapLines = !state.wrapLines;
        localStorage.setItem("exert_wrap", state.wrapLines ? "1" : "0");
      }),
    },
    [icon("wrap"), "Wrap"],
  );
  lmn(
    refs.diffToggleBtn,
    {
      do: on("click", () => {
        state.showDiff = !state.showDiff;
      }),
    },
    [icon("diff"), "Diff"],
  );
  lmn(
    refs.simRunBtn,
    {
      do: on("click", () => void invokeSelectedMcpTool()),
    },
    [icon("play"), "Run"],
  );

  const syncGutterHeights = () => {
    const codeLines = refs.editorHighlight.querySelectorAll(".code-line");
    const gutterRows = refs.editorGutter.querySelectorAll(".gutter-row");
    for (let idx = 0; idx < gutterRows.length; idx++) {
      const g = /** @type {HTMLElement} */ (gutterRows[idx]);
      if (state.wrapLines && codeLines[idx]) {
        const h = Number(codeLines[idx].getBoundingClientRect().height.toFixed(3));
        lmn(g, { style: h > 0 ? `height:${h}px` : null });
      } else {
        lmn(g, { style: null });
      }
    }
    refs.editorGutter.scrollTop = editor.scrollTop;
  };

  if (typeof ResizeObserver !== "undefined") {
    const ro = new ResizeObserver(() => {
      if (state.wrapLines) syncGutterHeights();
    });
    ro.observe(refs.editorShell);
  }

  // Stage pan/zoom controller via lmnop/gesture (exact integer px transforms)
  /** @type {HTMLElement | null} */
  let graphWorldEl = null;
  let panX = 0;
  let panY = 0;
  let zoomK = 1;
  let expandJobId = 0;
  let stageDraggedPx = 0;
  /** @type {Array<() => void>} */
  let pillGestureCleanups = [];

  const cancelExpandAll = () => {
    expandJobId += 1;
  };

  const runExpandAllChunked = () => {
    const jobId = ++expandJobId;
    const idx = getGraphIndex();
    const queue = Array.from(idx.nodes.values())
      .filter(
        (n) =>
          (state.graphLayer === "all" || n.layer === state.graphLayer) &&
          !expandedGraphKeys.has(n.key),
      )
      .map((n) => n.key);
    if (queue.length === 0) return;

    const CHUNK = 6;
    const step = () => {
      if (jobId !== expandJobId || state.editorTab !== "graph") return;
      const batch = queue.splice(0, CHUNK);
      for (const k of batch) expandedGraphKeys.add(k);
      state.graphRev += 1;
      if (queue.length > 0) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  };

  const applyWorldTransform = () => {
    if (graphWorldEl) {
      const sx = snapPx(panX);
      const sy = snapPx(panY);
      const tf =
        zoomK === 1
          ? `translate(${sx}px, ${sy}px)`
          : `translate(${sx}px, ${sy}px) scale(${zoomK.toFixed(3)})`;
      lmn(graphWorldEl, { style: `transform:${tf}` });
    }
  };

  const resetViewTransform = () => {
    panX = 0;
    panY = 0;
    zoomK = 1;
    applyWorldTransform();
  };

  gesture(
    refs.graphHost,
    {
      onPan(pan) {
        if (expandedGraphKeys.size === 0) return;
        stageDraggedPx += Math.hypot(pan.dx, pan.dy);
        panX += pan.dx;
        panY += pan.dy;
        applyWorldTransform();
      },
      onZoom(z) {
        if (expandedGraphKeys.size === 0) return;
        const prev = zoomK;
        const next = Math.max(0.35, Math.min(3, prev * z.factor));
        const ratio = next / prev;
        panX = z.localX - (z.localX - panX) * ratio;
        panY = z.localY - (z.localY - panY) * ratio;
        zoomK = next;
        applyWorldTransform();
      },
      onReset() {
        resetViewTransform();
      },
    },
    { wheelPan: true, zoomBounds: { min: 0.35, max: 3 } },
  );

  for (const pill of refs.graphFilterBar.querySelectorAll("button[data-layer]")) {
    lmn(pill, {
      do: on("click", () => {
        const ly = pill.getAttribute("data-layer");
        if (ly === "all" || ly === "fsa" || ly === "dag" || ly === "rbac") {
          cancelExpandAll();
          state.selectedEdgeId = "";
          state.graphLayer = ly;
        }
      }),
    });
  }

  lmn(refs.graphHost, {
    do: on({
      pointerdown() {
        stageDraggedPx = 0;
      },
      click() {
        if (stageDraggedPx > 5 || expandedGraphKeys.size === 0) return;
        state.selectedEdgeId = "";
        state.selectedLine = -1;
        lmn(refs.graphInspect, null, "Selection cleared — click any node or edge to inspect");
      },
    }),
  });

  lmn(refs.graphExpandAllBtn, {
    do: on("click", () => runExpandAllChunked()),
  });

  lmn(refs.graphHopBtn, {
    do: on("click", () => {
      const idx = getGraphIndex();
      const sub = expandSubgraph(idx, expandedGraphKeys, state.graphLayer, pinnedGraphPos);
      for (const n of sub.nodes) expandedGraphKeys.add(n.key);
      state.graphRev += 1;
    }),
  });

  lmn(refs.graphFitBtn, {
    do: on("click", () => {
      pinnedGraphPos.clear();
      state.selectedEdgeId = "";
      resetViewTransform();
      state.graphRev += 1;
    }),
  });

  lmn(refs.graphClearBtn, {
    do: on("click", () => {
      cancelExpandAll();
      expandedGraphKeys.clear();
      pinnedGraphPos.clear();
      state.selectedEdgeId = "";
      resetViewTransform();
      lmn(
        refs.graphInspect,
        null,
        "Canvas cleared — click any row on the left or a seed node to explore",
      );
      state.graphRev += 1;
    }),
  });

  for (const btn of [refs.tabEditor, refs.tabGraph, refs.tabFsa, refs.tabSim]) {
    lmn(btn, {
      do: on("click", () => {
        const next = btn.getAttribute("data-tab");
        if (next === "editor" || next === "graph" || next === "fsa" || next === "sim") {
          state.editorTab = next;
        }
      }),
    });
  }

  const syncCursorLine = () => {
    const upto = editor.value.slice(0, editor.selectionStart);
    const nextLine = upto.split("\n").length - 1;
    if (nextLine !== state.selectedLine) state.selectedLine = nextLine;
  };
  lmn(editor, {
    do: on({
      input: () => {
        state.rawText = editor.value;
      },
      scroll: () => {
        refs.editorHighlight.scrollTop = editor.scrollTop;
        refs.editorHighlight.scrollLeft = editor.scrollLeft;
        refs.editorGutter.scrollTop = editor.scrollTop;
      },
      click: syncCursorLine,
      keyup: syncCursorLine,
      select: syncCursorLine,
    }),
  });

  lmn(refs.revertBtn, {
    do: on("click", () => {
      state.rawText = state.savedText;
      state.showDiff = false;
      state.statusOk = true;
      state.statusText = "Reverted staged changes";
    }),
  });

  lmn(refs.dryRun, {
    do: on("click", () => {
      state.fsaDryRun = !state.fsaDryRun;
    }),
  });
  op.bind(
    () => state.fsaDryRun,
    (isDry) => {
      lmn(refs.dryRun, {
        class: isDry ? "toggle-pill pill-lg active" : "toggle-pill pill-lg",
        "aria-pressed": isDry ? "true" : "false",
      });
    },
  );

  lmn(refs.fsaForm, {
    do: on("submit", (/** @type {SubmitEvent} */ ev) => {
      ev.preventDefault();
      void runFsa(
        "probe",
        fsaState.value.trim(),
        fsaEvent.value.trim(),
        fsaFacts.value,
        state.fsaDryRun,
      );
    }),
  });
  lmn(refs.stepBtn, {
    do: on("click", () => {
      void runFsa(
        "step",
        fsaState.value.trim(),
        fsaEvent.value.trim(),
        fsaFacts.value,
        state.fsaDryRun,
      );
    }),
  });

  lmn(simArgInput, {
    do: on({
      input: () => {
        state.mcpArgsText = simArgInput.value;
      },
      scroll: () => {
        refs.simArgHighlight.scrollTop = simArgInput.scrollTop;
        refs.simArgHighlight.scrollLeft = simArgInput.scrollLeft;
      },
    }),
  });

  op.bind(
    () => state.editorTab,
    (tab) => {
      lmn(refs.panelEditor, { hidden: tab !== "editor" });
      lmn(refs.panelGraph, { hidden: tab !== "graph" });
      lmn(refs.panelFsa, { hidden: tab !== "fsa" });
      lmn(refs.panelSim, { hidden: tab !== "sim" });
      for (const b of [refs.tabEditor, refs.tabGraph, refs.tabFsa, refs.tabSim]) {
        const isAct = b.getAttribute("data-tab") === tab;
        lmn(b, { class: isAct ? "tab active" : "tab" });
      }
      if (tab === "editor" && state.wrapLines) {
        requestAnimationFrame(syncGutterHeights);
      }
    },
  );

  op.bind(
    () =>
      `${state.rawText}\0${state.graphLayer}\0${state.selectedLine}\0${state.selectedEdgeId}\0${state.editorTab}\0${state.graphRev}`,
    () => {
      for (const pill of refs.graphFilterBar.querySelectorAll("button[data-layer]")) {
        const isAct = pill.getAttribute("data-layer") === state.graphLayer;
        lmn(pill, {
          class: isAct ? "toggle-pill active" : "toggle-pill",
          "aria-pressed": isAct ? "true" : "false",
        });
      }
      if (state.editorTab !== "graph") return;

      for (const dispose of pillGestureCleanups) dispose();
      pillGestureCleanups = [];

      const idx = getGraphIndex();
      const totalIndexed = idx.nodes.size;
      const sub = expandSubgraph(idx, expandedGraphKeys, state.graphLayer, pinnedGraphPos);
      const hasExpanded = sub.nodes.length > 0;

      const hasMoreToExpand = sub.nodes.length < totalIndexed;
      lmn(refs.graphHopBtn, { hidden: !hasExpanded || !hasMoreToExpand });
      lmn(refs.graphExpandAllBtn, { hidden: !hasExpanded || !hasMoreToExpand });
      lmn(refs.graphFitBtn, { hidden: !hasExpanded });
      lmn(refs.graphClearBtn, { hidden: !hasExpanded });
      lmn(
        refs.graphSummary,
        null,
        hasExpanded
          ? `${sub.nodes.length}/${totalIndexed} nodes · ${sub.links.length} edges`
          : `0/${totalIndexed} drawn`,
      );

      if (!hasExpanded) {
        graphWorldEl = null;
        const seeds = pickSeedNodes(idx, state.graphLayer, 8);
        const seedBtns = seeds.map((s) =>
          lmn(
            "button",
            {
              type: "button",
              class: [
                "graph-seed-btn",
                "kind-pill",
                "pill-lg",
                `kind-${s.kind}`,
                !s.enabled ? "is-disabled" : "",
              ]
                .filter(Boolean)
                .join(" "),
              "data-seed": s.key,
              title: `Expand ${s.kind} ${s.id}`,
              do: on("click", () => {
                state.selectedEdgeId = "";
                expandedGraphKeys.add(s.key);
                if (s.lineIndex >= 0) state.selectedLine = s.lineIndex;
                lmn(refs.graphInspect, null, `Expanded ${s.kind} ${s.id}`);
                state.graphRev += 1;
              }),
            },
            [
              lmn("span", { class: "icon-slot" }, [icon(s.kind)]),
              lmn("span", { class: "pill-id-text" }, s.id),
              lmn("span", { class: "pill-deg" }, `(${s.inDeg + s.outDeg})`),
            ],
          ),
        );
        lmn(refs.graphHost, null, [
          lmn(
            "div",
            {
              class: "graph-zero",
              do: on("pointerdown", (/** @type {PointerEvent} */ ev) => ev.stopPropagation()),
            },
            [
              lmn(
                "div",
                { class: "graph-zero-title" },
                `${totalIndexed} nodes · ${idx.links.length} edges indexed (0 drawn)`,
              ),
              lmn(
                "p",
                { class: "graph-zero-sub muted" },
                "Click any record on the left or pick a seed node below to sprout its 1-hop neighborhood. Drag nodes anywhere; click any node or edge to inspect.",
              ),
              lmn("div", { class: "graph-seed-list" }, [
                ...seedBtns,
                lmn(
                  "button",
                  {
                    type: "button",
                    class: "toggle-pill pill-lg",
                    "data-ref": "graphZeroExpandAll",
                    title: "Progressively expand all indexed nodes",
                    do: on("click", () => runExpandAllChunked()),
                  },
                  "Expand All",
                ),
              ]),
            ],
          ),
        ]);
        return;
      }

      /** @type {Map<string, { x: number, y: number, w: number, h: number }>} */
      const livePos = new Map(
        sub.nodes.map((n) => [
          n.key,
          { x: snapPx(n.x), y: snapPx(n.y), w: snapPx(n.w), h: PILL_H },
        ]),
      );
      const selectedLink = sub.links.find((l) => l.id === state.selectedEdgeId);
      const selectedNode = selectedLink
        ? undefined
        : sub.nodes.find((n) => n.lineIndex >= 0 && n.lineIndex === state.selectedLine);

      if (selectedLink) {
        lmn(refs.graphInspect, null, selectedLink.label);
      } else if (selectedNode) {
        lmn(refs.graphInspect, null, selectedNode.summary);
      }

      /** @type {Array<{ link: import("./src_graph.js").GraphLink, visEl: SVGPathElement, hitEl: SVGPathElement }>} */
      const edgeBindings = [];
      const edgeGroups = sub.links.flatMap((l) => {
        const src = livePos.get(l.fromKey);
        const dst = livePos.get(l.toKey);
        if (!src || !dst) return [];
        const isEdgeSel = l.id === state.selectedEdgeId;
        const isHot =
          !isEdgeSel &&
          Boolean(selectedNode && (l.fromKey === selectedNode.key || l.toKey === selectedNode.key));
        const srcNode = idx.nodes.get(l.fromKey);
        const dstNode = idx.nodes.get(l.toKey);
        const isEdgeDisabled = Boolean(
          (srcNode && !srcNode.enabled) || (dstNode && !dstNode.enabled),
        );
        const cls = [
          "g-edge",
          l.rel === "fault_to" ? "is-fault" : "",
          isEdgeDisabled ? "is-disabled" : "",
          isEdgeSel ? "is-selected" : isHot ? "is-hot" : "",
        ]
          .filter(Boolean)
          .join(" ");
        const d = pillEdgePath(src, dst);
        const hitEl = lmn("path", { class: "g-edge-hit", d });
        const visEl = lmn("path", {
          class: cls,
          d,
          "marker-end": isEdgeSel
            ? "url(#g-arrow-sel)"
            : isHot
              ? "url(#g-arrow-hot)"
              : "url(#g-arrow)",
        });
        const grp = lmn(
          "g",
          {
            class: "g-edge-group",
            "data-edge-id": l.id,
            "data-rel": l.rel,
            do: on({
              pointerdown: (/** @type {PointerEvent} */ ev) => ev.stopPropagation(),
              click(/** @type {MouseEvent} */ ev) {
                ev.stopPropagation();
                state.selectedEdgeId = l.id;
                if (l.ownerLine >= 0) state.selectedLine = l.ownerLine;
                lmn(refs.graphInspect, null, l.label);
              },
            }),
          },
          [lmn("title", null, l.label), hitEl, visEl],
        );
        edgeBindings.push({ link: l, visEl, hitEl });
        return [grp];
      });

      const refreshIncidentEdges = (/** @type {string} */ movedKey) => {
        for (const b of edgeBindings) {
          if (b.link.fromKey === movedKey || b.link.toKey === movedKey) {
            const s = livePos.get(b.link.fromKey);
            const d = livePos.get(b.link.toKey);
            if (s && d) {
              lmn([b.visEl, b.hitEl], { d: pillEdgePath(s, d) });
            }
          }
        }
      };

      const svgLayer = lmn("svg", { class: "graph-svg-layer", "aria-label": "Graph edges" }, [
        lmn("defs", null, [
          lmn(
            "marker",
            {
              id: "g-arrow",
              viewBox: "0 0 10 10",
              refX: "8.5",
              refY: "5",
              markerWidth: "5.5",
              markerHeight: "5.5",
              orient: "auto-start-reverse",
            },
            [lmn("path", { d: "M 0 1.5 L 10 5 L 0 8.5 z", fill: "var(--muted)" })],
          ),
          lmn(
            "marker",
            {
              id: "g-arrow-hot",
              viewBox: "0 0 10 10",
              refX: "8.5",
              refY: "5",
              markerWidth: "6",
              markerHeight: "6",
              orient: "auto-start-reverse",
            },
            [lmn("path", { d: "M 0 1.5 L 10 5 L 0 8.5 z", fill: "var(--fg)" })],
          ),
          lmn(
            "marker",
            {
              id: "g-arrow-sel",
              viewBox: "0 0 10 10",
              refX: "8.5",
              refY: "5",
              markerWidth: "6",
              markerHeight: "6",
              orient: "auto-start-reverse",
            },
            [lmn("path", { d: "M 0 1.5 L 10 5 L 0 8.5 z", fill: "var(--fg)" })],
          ),
        ]),
        ...edgeGroups,
      ]);

      const pillEls = sub.nodes.map((n) => {
        const box = livePos.get(n.key) ?? {
          x: snapPx(n.x),
          y: snapPx(n.y),
          w: snapPx(n.w),
          h: PILL_H,
        };
        const isSel = Boolean(selectedNode && selectedNode.key === n.key);
        const canToggle = n.lineIndex >= 0 && n.kind !== "state" && n.kind !== "decision";
        const cls = [
          "graph-pill",
          "pill-lg",
          `kind-${n.kind}`,
          !n.enabled ? "is-disabled" : "",
          n.expanded ? "is-expanded" : "",
          isSel ? "is-selected" : "",
        ]
          .filter(Boolean)
          .join(" ");

        const hopBadgeText = !n.expanded && n.hiddenDeg > 0 ? `+${n.hiddenDeg}` : "";
        const activateNode = () => {
          state.selectedEdgeId = "";
          if (n.lineIndex >= 0) state.selectedLine = n.lineIndex;
          lmn(refs.graphInspect, null, n.summary);
          if (!expandedGraphKeys.has(n.key)) {
            expandedGraphKeys.add(n.key);
            state.graphRev += 1;
          }
        };

        let draggedPx = 0;
        let rawX = box.x;
        let rawY = box.y;

        return lmn(
          "div",
          {
            role: "button",
            tabindex: 0,
            class: cls,
            "data-key": n.key,
            "data-rank": String(n.rank),
            style: `left:${box.x}px;top:${box.y}px;width:${box.w}px;height:${PILL_H}px`,
            title: n.summary,
            do: [
              on({
                pointerdown() {
                  draggedPx = 0;
                  const cur = livePos.get(n.key);
                  if (cur) {
                    rawX = cur.x;
                    rawY = cur.y;
                  }
                },
                click(/** @type {MouseEvent} */ ev) {
                  ev.stopPropagation();
                  if (draggedPx > 5) return;
                  if (ev.altKey && canToggle) {
                    toggleRowEnabled(n.lineIndex, !n.enabled);
                    return;
                  }
                  activateNode();
                },
                keydown(/** @type {KeyboardEvent} */ ev) {
                  if (ev.key === " " && canToggle) {
                    ev.preventDefault();
                    toggleRowEnabled(n.lineIndex, !n.enabled);
                  } else if (ev.key === "Enter" || ev.key === " ") {
                    ev.preventDefault();
                    activateNode();
                  }
                },
              }),
              (el) => {
                const cleanup = gesture(
                  el,
                  {
                    onPan(pan) {
                      draggedPx += Math.hypot(pan.dx, pan.dy);
                      rawX += pan.dx / zoomK;
                      rawY += pan.dy / zoomK;
                      const sx = snapPx(rawX);
                      const sy = snapPx(rawY);
                      const cur = livePos.get(n.key) ?? { x: sx, y: sy, w: box.w, h: PILL_H };
                      cur.x = sx;
                      cur.y = sy;
                      livePos.set(n.key, cur);
                      pinnedGraphPos.set(n.key, { x: sx, y: sy });
                      lmn(el, {
                        style: `left:${sx}px;top:${sy}px;width:${box.w}px;height:${PILL_H}px`,
                      });
                      refreshIncidentEdges(n.key);
                    },
                  },
                  { stopPropagation: true, deadzone: 2 },
                );
                pillGestureCleanups.push(cleanup);
              },
            ],
          },
          [
            lmn("span", { class: "icon-slot" }, [icon(n.kind)]),
            lmn("span", { class: "graph-pill-id" }, n.id),
            hopBadgeText ? lmn("span", { class: "graph-pill-hop" }, hopBadgeText) : "",
          ],
        );
      });

      const domLayer = lmn("div", { class: "graph-dom-layer" }, pillEls);
      graphWorldEl = lmn("div", { class: "graph-world" }, [svgLayer, domLayer]);
      applyWorldTransform();
      lmn(refs.graphHost, null, [graphWorldEl]);
    },
  );

  op.bind(
    () =>
      `${state.wrapLines ? "1" : "0"}:${state.showDiff ? "1" : "0"}:${state.rawText !== state.savedText ? "1" : "0"}`,
    () => {
      const dirty = state.rawText !== state.savedText;
      lmn(refs.editorShell, {
        class: state.wrapLines ? "editor-shell is-wrap" : "editor-shell",
        hidden: state.showDiff,
      });
      lmn(refs.wrapBtn, {
        class: state.wrapLines ? "toggle-pill active" : "toggle-pill",
        "aria-pressed": state.wrapLines ? "true" : "false",
      });
      lmn(refs.diffToggleBtn, {
        class: state.showDiff ? "toggle-pill active" : "toggle-pill",
        "aria-pressed": state.showDiff ? "true" : "false",
        hidden: !dirty,
      });
      lmn(refs.diffHost, { hidden: !state.showDiff });
      requestAnimationFrame(syncGutterHeights);
    },
  );

  op.bind(
    () => `${state.rawText}\0${state.savedText}\0${state.selectedLine}`,
    () => {
      if (editor.value !== state.rawText) editor.value = state.rawText;
      lmn(refs.editorHighlight, null, [highlightCanonBuffer(state.rawText, state.selectedLine)]);

      const diff = computeLineDiff(state.savedText, state.rawText);
      const rawLines = state.rawText.split("\n");
      const maxLine = Math.max(1, rawLines.length);

      const gutterRows = rawLines.map((_, idx) => {
        const edited = diff.editedIndices.has(idx);
        return lmn(
          "div",
          { class: idx === state.selectedLine ? "gutter-row active" : "gutter-row" },
          [
            lmn("span", { class: "gutter-mark" }, edited ? [icon("diamond")] : []),
            formatLineNo(idx + 1, maxLine),
          ],
        );
      });
      lmn(refs.editorGutter, null, gutterRows);
      refs.editorGutter.scrollTop = editor.scrollTop;
      if (state.wrapLines) requestAnimationFrame(syncGutterHeights);

      const diags = validateCanonLines(state.rawText);
      lmn(
        refs.diagSummary,
        { class: diags.length === 0 ? "status-ok" : "status-err" },
        diags.length === 0
          ? "Schema valid"
          : `${diags.length} squiggle(s) — ${formatLineNo(diags[0].lineIndex + 1, maxLine)}: ${diags[0].message}`,
      );

      lmn(refs.selectedLineLabel, null, formatLineNo(state.selectedLine + 1, maxLine));
      const lineText = rawLines[state.selectedLine] ?? rawLines[0] ?? "";
      let pretty = lineText;
      try {
        pretty = JSON.stringify(JSON.parse(lineText), null, 2);
      } catch {
        // keep raw text if incomplete JSON
      }
      lmn(refs.rowPreview, null, [highlightJson(pretty || "// empty line")]);

      const dirty = state.rawText !== state.savedText;
      if (!dirty && state.showDiff) state.showDiff = false;
      lmn(refs.diffToggleBtn, { hidden: !dirty });
      lmn(refs.revertBtn, { hidden: !dirty, disabled: !dirty });

      /** @type {Node[]} */
      const fsaChipNodes = [];
      for (const ln of rawLines) {
        const t = ln.trim();
        if (!t) continue;
        try {
          const rec = JSON.parse(t);
          if (rec?.kind === "edge" && rec.enabled !== false && rec.from && rec.on) {
            fsaChipNodes.push(
              lmn(
                "button",
                {
                  type: "button",
                  class: "fsa-chip kind-pill kind-edge",
                  title: `${rec.from} --[${rec.on}]--> ${rec.to}`,
                  do: on("click", () => {
                    fsaState.value = String(rec.from);
                    fsaEvent.value = String(rec.on);
                  }),
                },
                `${rec.from} · ${rec.on}`,
              ),
            );
          }
        } catch {
          // ignore malformed JSON lines
        }
      }
      lmn(refs.fsaChips, null, fsaChipNodes);

      const diffNodes = diff.lines.map((d) => {
        if (d.kind === "mod" && d.oldText !== undefined) {
          const sp = diffInlineSpan(d.oldText, d.text);
          /** @type {(Node | string)[]} */
          const body = [];
          if (sp.prefix) body.push(sp.prefix);
          if (sp.delMid) body.push(lmn("mark", { class: "diff-del-hl" }, sp.delMid));
          if (sp.addMid) body.push(lmn("mark", { class: "diff-add-hl" }, sp.addMid));
          if (sp.suffix) body.push(sp.suffix);
          return lmn("div", { class: "diff-line" }, [
            lmn("span", null, formatLineNo(d.lineNo, maxLine)),
            lmn("span", null, "~"),
            lmn("span", null, body),
          ]);
        }
        const sign = d.kind === "add" ? "+" : d.kind === "del" ? "-" : " ";
        return lmn("div", { class: `diff-line diff-${d.kind}` }, [
          lmn("span", null, formatLineNo(d.lineNo, maxLine)),
          lmn("span", null, sign),
          lmn("span", null, d.text),
        ]);
      });
      lmn(refs.diffHost, null, diffNodes);
    },
  );

  op.bind(
    () => state.fsaOutText,
    (txt) => lmn(refs.fsaOut, null, [highlightJson(txt)]),
  );

  op.bind(
    () => `${state.selectedTool}\0${state.mcpTools.map((t) => t.name).join(",")}`,
    () => {
      const pills = state.mcpTools.map((tool) => {
        const isAct = tool.name === state.selectedTool;
        return lmn(
          "button",
          {
            type: "button",
            class: isAct ? "tool-pill toggle-pill pill-lg active" : "tool-pill toggle-pill pill-lg",
            "aria-pressed": isAct ? "true" : "false",
            do: on("click", () => {
              state.selectedTool = tool.name;
              state.mcpArgsText = tool.sampleArgs;
            }),
          },
          tool.name,
        );
      });
      lmn(refs.simToolPills, null, pills);
      const current = state.mcpTools.find((t) => t.name === state.selectedTool);
      lmn(
        refs.simToolDesc,
        null,
        current?.description || "Invoke MCP tools over JSON-RPC 2.0 Streamable HTTP.",
      );
    },
  );

  op.bind(
    () => state.mcpArgsText,
    (raw) => {
      if (simArgInput.value !== raw) simArgInput.value = raw;
      /** @type {Array<{ start: number, end: number, message: string }>} */
      const sq = [];
      try {
        parseJsonObject(raw);
        lmn(refs.simArgDiag, { class: "fp status-ok" }, "valid JSON");
      } catch (err) {
        const msg = err instanceof Error ? err.message : "invalid JSON";
        sq.push({ start: 0, end: Math.max(1, raw.length), message: msg });
        lmn(refs.simArgDiag, { class: "fp status-err" }, msg);
      }
      lmn(refs.simArgHighlight, null, [highlightJson(raw, sq)]);
    },
  );

  op.bind(
    () => state.mcpLatencyMs,
    (ms) => lmn(refs.simLatency, null, ms > 0 ? `${ms} ms` : "—"),
  );
  op.bind(
    () => state.mcpStatus,
    (st) => lmn(refs.simBadge, { class: st === "ok" ? "badge ok" : "badge" }, st),
  );
  op.bind(
    () =>
      `${state.mcpHasStructured ? "1" : "0"}\0${state.mcpStructuredText}\0${state.mcpParsedText}`,
    () => {
      lmn(refs.simStructuredHead, { hidden: !state.mcpHasStructured });
      lmn(refs.simStructuredOut, { hidden: !state.mcpHasStructured });
      lmn(refs.simParsedHead, { hidden: state.mcpHasStructured });
      lmn(refs.simParsedOut, { hidden: state.mcpHasStructured });
      if (state.mcpHasStructured) {
        lmn(refs.simStructuredOut, null, [highlightJson(state.mcpStructuredText)]);
      } else {
        lmn(refs.simParsedOut, null, [highlightJson(state.mcpParsedText)]);
      }
    },
  );
  op.bind(
    () => state.mcpRawText,
    (txt) => lmn(refs.simRawOut, null, [highlightJson(txt)]),
  );
  op.bind(
    () => state.busy,
    (busy) => lmn(refs.simRunBtn, { disabled: busy }),
  );

  return /** @type {HTMLElement} */ (lmn("div", { class: "pane-fill" }, [frag]));
}

function mountExplorerPane() {
  const { frag, refs } = useTemplate("tpl-pane-explorer");

  lmn(refs.upBtn, {
    do: on("click", () => {
      const idx = state.fsDir.lastIndexOf("/");
      const parent = idx > 0 ? state.fsDir.slice(0, idx) : "";
      void loadFs(parent);
    }),
  });

  op.bind(
    () =>
      `${state.workspace}\0${state.primaryFile}\0${state.fsDir}\0${state.fsEntries.map((e) => `${e.path}:${e.mode}:${e.readable}`).join("|")}`,
    () => {
      const label = state.fsDir ? `${state.workspace}/${state.fsDir}` : `${state.workspace}/`;
      lmn(refs.dirLabel, null, [lmn("span", { class: "icon-slot" }, [icon("folder")]), label]);
      lmn(refs.upBtn, { hidden: !state.fsDir });
      const normPrimary = state.primaryFile.replace(/^\.\//, "");

      const items = state.fsEntries.map((entry) => {
        const isActive = !entry.is_dir && entry.path === normPrimary;
        const cls = [
          "fs-item",
          entry.is_dir ? "is-dir" : "",
          !entry.readable ? "locked" : "",
          isActive ? "active-file" : "",
        ]
          .filter(Boolean)
          .join(" ");
        const ic = !entry.readable ? icon("lock") : icon(entry.is_dir ? "folder" : "file");
        const metaText = entry.is_dir
          ? entry.mode
          : `${fmtCompactBytes(entry.size)} · ${entry.mode}`;
        return lmn(
          "button",
          {
            type: "button",
            class: cls,
            disabled: !entry.readable || !entry.is_dir,
            title: !entry.readable
              ? `${entry.path} (${entry.mode} — locked)`
              : entry.is_dir
                ? `Open ${entry.path}/`
                : `${entry.path} (${entry.size} bytes, mode ${entry.mode})`,
            do:
              entry.is_dir && entry.readable
                ? on("click", () => void loadFs(entry.path))
                : undefined,
          },
          [
            lmn("span", { class: "fs-name" }, [
              lmn("span", { class: "icon-slot" }, [ic]),
              entry.is_dir ? `${entry.name}/` : entry.name,
            ]),
            lmn("span", { class: "fs-meta" }, metaText),
          ],
        );
      });
      lmn(refs.fsHost, null, items);
    },
  );

  return /** @type {HTMLElement} */ (lmn("div", { class: "pane-fill" }, [frag]));
}

const root = document.getElementById("app");
if (root) {
  const appRoot = root;

  /** @param {boolean} isAuthed */
  function mountApp(isAuthed) {
    lmn(appRoot, null, []);
    if (!isAuthed) {
      const { frag, refs } = useTemplate("tpl-login");
      const actorInput = /** @type {HTMLInputElement} */ (refs.actor);
      const pwInput = /** @type {HTMLInputElement} */ (refs.password);
      const submitBtn = /** @type {HTMLButtonElement} */ (refs.submitBtn);
      lmn(refs.form, {
        do: on("submit", (/** @type {SubmitEvent} */ ev) => {
          ev.preventDefault();
          void login(actorInput.value.trim(), pwInput.value);
        }),
      });
      op.bind(
        () => state.loginErr,
        (msg) => lmn(refs.errBox, { hidden: !msg }, msg),
      );
      op.bind(
        () => state.busy,
        (busy) => lmn(submitBtn, { disabled: busy }),
      );
      lmn(appRoot, null, [frag]);
      return;
    }

    const bar = useTemplate("tpl-topbar");

    lmn(bar.refs.cvdToggle, {
      do: on("click", () => {
        state.cvd = !state.cvd;
        document.documentElement.dataset.cvd = state.cvd ? "1" : "0";
        localStorage.setItem("exert_cvd", state.cvd ? "1" : "0");
      }),
    });
    op.bind(
      () => state.cvd,
      (isCvd) => {
        lmn(
          bar.refs.cvdToggle,
          {
            class: isCvd ? "toggle-pill pill-lg active" : "toggle-pill pill-lg",
            "aria-pressed": isCvd ? "true" : "false",
          },
          [icon(isCvd ? "contrastHalf" : "paletteDots"), "CVD"],
        );
      },
    );

    for (const [btn, pref, iconName] of /** @type {const} */ ([
      [bar.refs.themeLight, "light", "sun"],
      [bar.refs.themeSystem, "system", "monitor"],
      [bar.refs.themeDark, "dark", "moon"],
    ])) {
      lmn(
        btn,
        {
          do: on("click", () => {
            state.themePref = pref;
            applyThemePref(pref);
            localStorage.setItem("exert_theme_pref", pref);
          }),
        },
        [icon(iconName)],
      );
    }

    lmn(
      bar.refs.explorerBtn,
      {
        do: on("click", () => {
          state.showExplorer = !state.showExplorer;
        }),
      },
      [icon("sidebar")],
    );
    lmn(
      bar.refs.reloadBtn,
      {
        do: on("click", () => {
          void Promise.all([loadCanon(), loadFs(state.fsDir)]);
        }),
      },
      [icon("refresh"), "Reload"],
    );
    lmn(
      bar.refs.saveBtn,
      {
        do: on("click", () => void saveCanon()),
      },
      [icon("save"), "Save"],
    );
    lmn(bar.refs.logoutBtn, {
      do: on("click", () => void logout()),
    });

    /** @type {StageSpec} */
    const stageSpec = {
      views: {
        overview: {
          kpi: { index: 0, min: 240 },
          editor: { split: "right", of: "kpi", ratio: 0.44, min: 320 },
          records: { split: "down", of: "kpi", ratio: 0.24, min: 240 },
          explorer: { split: "right", of: "editor", size: "15rem", min: 180 },
        },
        "overview-wide": {
          kpi: { index: 0, min: 240 },
          editor: { split: "right", of: "kpi", ratio: 0.44, min: 320 },
          records: { split: "down", of: "kpi", ratio: 0.24, min: 240 },
        },
      },
      panes: {
        kpi: { mount: () => mountKpiPane() },
        records: { mount: () => mountRecordsPane() },
        editor: { mount: () => mountEditorPane() },
        explorer: { mount: () => mountExplorerPane() },
      },
    };

    /** @type {LayoutSnapshot | null} */
    let savedLayout = null;
    try {
      const rawSnap = localStorage.getItem(LAYOUT_STORAGE_KEY);
      if (rawSnap) savedLayout = /** @type {LayoutSnapshot} */ (JSON.parse(rawSnap));
    } catch {
      savedLayout = null;
    }

    const stage = lay(stageSpec, undefined, {
      view: state.showExplorer ? "overview" : "overview-wide",
      fit: "contain",
      transitions: true,
      layout: savedLayout,
    });

    const saveLayout = () => {
      try {
        localStorage.setItem(LAYOUT_STORAGE_KEY, JSON.stringify(stage.serialize()));
      } catch {
        // ignore storage quota errors
      }
    };

    window.addEventListener("pointerup", () => requestAnimationFrame(saveLayout), true);
    window.addEventListener("beforeunload", saveLayout);

    op.bind(
      () => `${state.editorTab}\0${state.showExplorer ? "1" : "0"}\0${state.fsDir}`,
      () => {
        saveUiState();
        requestAnimationFrame(saveLayout);
      },
    );

    const stageWrap = lmn("div", { class: "stage-wrap" }, [stage]);
    lmn(appRoot, null, [bar.frag, stageWrap]);

    op.bind(
      () =>
        `${state.workspace}\0${state.primaryFile}\0${state.rawText}\0${state.savedText}\0${state.statusOk ? "1" : "0"}\0${state.statusText}`,
      () => {
        const diff = computeLineDiff(state.savedText, state.rawText);
        const changed = diff.modified + diff.added + diff.removed;
        if (changed > 0) {
          lmn(bar.refs.status, { class: "status-pill fp unsynced" }, [
            lmn("span", { class: "dirty-diamond icon-slot" }, [icon("diamond")]),
            `${changed} ${changed === 1 ? "row" : "rows"} unsynced`,
          ]);
          document.title = `${state.workspace} · ${state.primaryFile} ◆ ${changed}`;
        } else {
          lmn(
            bar.refs.status,
            { class: `status-pill fp ${state.statusOk ? "status-ok" : "status-err"}` },
            [icon(state.statusOk ? "check" : "alert"), state.statusText],
          );
          document.title = `${state.workspace} · ${state.primaryFile}`;
        }
      },
    );
    op.bind(
      () => state.authRequired,
      (req) => lmn(bar.refs.logoutBtn, { hidden: !req }),
    );
    op.bind(
      () => state.themePref,
      (pref) => {
        lmn(bar.refs.themeLight, { class: pref === "light" ? "seg-btn active" : "seg-btn" });
        lmn(bar.refs.themeSystem, { class: pref === "system" ? "seg-btn active" : "seg-btn" });
        lmn(bar.refs.themeDark, { class: pref === "dark" ? "seg-btn active" : "seg-btn" });
      },
    );
    op.bind(
      () => state.showExplorer,
      (show) => {
        const targetView = show ? "overview" : "overview-wide";
        if (stage.view !== targetView) stage.view = targetView;
      },
    );
    op.bind(
      () => state.busy || state.rawText === state.savedText,
      (disabled) => lmn(bar.refs.saveBtn, { disabled }),
    );
    op.bind(
      () => state.busy,
      (busy) => lmn(bar.refs.reloadBtn, { disabled: busy }),
    );
  }

  let mountedAuthed = /** @type {boolean | null} */ (null);
  op.bind(
    () => state.authenticated,
    (isAuthed) => {
      if (mountedAuthed !== isAuthed) {
        mountedAuthed = isAuthed;
        mountApp(isAuthed);
      }
    },
  );

  void checkSession();
}
