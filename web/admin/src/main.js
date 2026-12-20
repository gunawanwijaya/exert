// @ts-check
import { lay } from "lmnop/layar";
import { lmn } from "lmnop/lmn";
import { op } from "lmnop/op";
import { stream } from "lmnop/op/stream";
import { createClient, ExertClientError } from "./client.js";
import { computeLineDiff } from "./highlight.js";
import { brandMark, icon } from "./icons.js";
import { mountRecordsPane } from "./panes/records.js";
import {
  mountEditorCodePane,
  mountEditorPreviewPane,
  mountFilesPane,
  mountFsaPane,
  mountGraphPane,
  mountMcpArgsPane,
  mountMcpRawPane,
  mountMcpStructuredPane,
  mountOtelChartsPane,
  mountOtelJsonPane,
} from "./panes/workbench.js";

/**
 * Apply light/system/dark theme atomically onto html (unified AA-calibrated Okabe-Ito palette).
 * @param {"light" | "system" | "dark"} mode
 */
function applyTheme(mode) {
  const root = document.documentElement;
  const resolved =
    mode === "system"
      ? window.matchMedia?.("(prefers-color-scheme: light)").matches
        ? "light"
        : "dark"
      : mode;
  root.setAttribute("data-theme-switching", "1");
  root.setAttribute("data-theme", resolved);
  void root.offsetHeight;
  root.removeAttribute("data-theme-switching");
}

/**
 * Extract the root horizontal records split ratio from a serialized Layar view tree.
 * @param {unknown} tree
 * @returns {number | null}
 */
function extractRecordsRatio(tree) {
  if (
    Array.isArray(tree) &&
    tree[0] === "x" &&
    typeof tree[1] === "number" &&
    Number.isFinite(tree[1])
  ) {
    return tree[1];
  }
  return null;
}

/**
 * Apply a shared records split ratio across all serialized Layar view trees.
 * @param {Record<string, unknown> | undefined} trees
 * @param {number} ratio
 * @returns {Record<string, unknown>}
 */
function applyRecordsRatioToTrees(trees, ratio) {
  /** @type {Record<string, unknown>} */
  const next = {};
  for (const [k, t] of Object.entries(trees ?? {})) {
    next[k] = Array.isArray(t) && t[0] === "x" ? [t[0], ratio, t[2], t[3]] : t;
  }
  return next;
}

/**
 * Render the Argon2id actor login form when authentication is enabled.
 * @param {HTMLElement} appRoot
 * @param {ReturnType<typeof createClient>} client
 * @param {() => Promise<void>} onSignedIn
 */
function renderLogin(appRoot, client, onSignedIn) {
  const actorIn = lmn("input", {
    type: "text",
    name: "actor",
    autocomplete: "username",
    required: true,
    "data-ref": "actor",
  });
  const passIn = lmn("input", {
    type: "password",
    name: "password",
    autocomplete: "current-password",
    required: true,
    "data-ref": "password",
  });
  const errBox = lmn("pre", { class: "out status-err", "data-ref": "errBox", hidden: true });

  const form = lmn(
    "form",
    {
      class: "login-wrap",
      "data-ref": "loginForm",
      do: ({ on }) => {
        on("submit", async (ev) => {
          ev.preventDefault();
          errBox.hidden = true;
          try {
            await client.login(actorIn.value.trim(), passIn.value);
            await onSignedIn();
          } catch (err) {
            errBox.textContent = err instanceof Error ? err.message : String(err);
            errBox.hidden = false;
          }
        });
      },
    },
    [
      lmn("div", { class: "login-card" }, [
        lmn("h1", { class: "login-brand" }, [brandMark(24), "exert workbench"]),
        lmn("p", { class: "muted" }, "Sign in with your actor ID and password."),
        lmn("label", { class: "field" }, [lmn("span", null, "Actor ID"), actorIn]),
        lmn("label", { class: "field" }, [lmn("span", null, "Password"), passIn]),
        lmn("button", { type: "submit", class: "primary", "data-ref": "submitBtn" }, "Sign in"),
        errBox,
      ]),
    ],
  );
  appRoot.replaceChildren(form);
}

/**
 * Boot the full Layar workbench inside #app.
 */
async function boot() {
  const appRoot = document.getElementById("app");
  if (!appRoot) return;
  if (!document.querySelector('link[rel="icon"]')) {
    const svg = brandMark(64);
    svg.setAttribute("xmlns", "http://www.w3.org/2000/svg");
    const fav = document.createElement("link");
    fav.rel = "icon";
    fav.type = "image/svg+xml";
    fav.href = `data:image/svg+xml,${encodeURIComponent(svg.outerHTML)}`;
    document.head.appendChild(fav);
  }

  let csrfToken = "";
  const client = createClient(() => csrfToken);

  /** @type {"light" | "system" | "dark"} */
  let themeMode = /** @type {"light" | "system" | "dark"} */ (
    localStorage.getItem("exert.theme") ?? "dark"
  );
  applyTheme(themeMode);

  /** @type {import("./client.js").AdminMeData} */
  let me;
  try {
    me = await client.getMe();
    csrfToken = me.csrf ?? "";
  } catch (err) {
    if (err instanceof ExertClientError && err.status === 401) {
      renderLogin(appRoot, client, boot);
      return;
    }
    appRoot.replaceChildren(
      lmn("pre", { class: "out status-err" }, `Failed to reach /admin/me: ${String(err)}`),
    );
    return;
  }

  const canon = await client.getCanon();
  csrfToken = canon.csrf || csrfToken;
  const initialOtel = await client.getOtelBuffer(200).catch(() => null);

  const rootAc = new AbortController();

  /** @type {{ layout?: any, recordsRatio?: number, ui?: Record<string, unknown> } | null} */
  let savedWb = null;
  try {
    const rawWb = localStorage.getItem("exert.workbench");
    if (rawWb) savedWb = JSON.parse(rawWb);
  } catch {
    savedWb = null;
  }
  const savedUi = savedWb?.ui ?? {};
  const savedLayout =
    savedWb?.layout && typeof savedWb.layout === "object" && savedWb.layout.v === 1
      ? savedWb.layout
      : undefined;

  const validViews = new Set(["editor", "graph", "fsa", "sim", "files", "otel"]);
  const initialView =
    typeof savedLayout?.view === "string" && validViews.has(savedLayout.view)
      ? savedLayout.view
      : "editor";

  let recordsRatio =
    typeof savedWb?.recordsRatio === "number" &&
    Number.isFinite(savedWb.recordsRatio) &&
    savedWb.recordsRatio >= 0.1 &&
    savedWb.recordsRatio <= 0.9
      ? savedWb.recordsRatio
      : (extractRecordsRatio(savedLayout?.trees?.[initialView]) ?? 0.36);

  const normalizedLayout = savedLayout
    ? {
        ...savedLayout,
        trees: applyRecordsRatioToTrees(savedLayout.trees, recordsRatio),
      }
    : undefined;

  /** @type {Record<string, any>} */
  const scopeInit = {
    client,
    fingerprint: canon.fingerprint,
    activeFile: canon.file,
    workspace: canon.workspace ?? "",
    canonFiles: canon.files ?? [{ path: canon.file, content: canon.content }],
    tagLimits: canon.tag_limits ?? {},
    savedContent: canon.content,
    content: canon.content,
    selectedLine: 0,
    selectedNodeKey: null,
    searchText: "",
    kindFilter: null,
    activeTags: /** @type {Record<string, string[]>} */ ({}),
    groupByKind: typeof savedUi.groupByKind === "boolean" ? savedUi.groupByKind : false,
    activeTab: initialView,
    wrapLines: typeof savedUi.wrapLines === "boolean" ? savedUi.wrapLines : false,
    showDiff: false,
    graphLayer: "all",
    showGraphOrphans:
      typeof savedUi.showGraphOrphans === "boolean" ? savedUi.showGraphOrphans : false,
    showFullGraph: typeof savedUi.showFullGraph === "boolean" ? savedUi.showFullGraph : false,
    collapsedIn: new Set(),
    collapsedOut: new Set(),
    fsDir: ".",
    fsShowIgnored: typeof savedUi.fsShowIgnored === "boolean" ? savedUi.fsShowIgnored : false,
    otelSnapshot: initialOtel,
    sseHealth: "live",
    lastCheck: null,
    gateStatus: new Map(),
    statusKind: /** @type {"synced" | "unsynced" | "running" | "ok" | "error"} */ ("synced"),
    statusNote: "",
    refreshOtel: null,
    triggerCheck: null,
    switchFile: null,
    setActiveTab: null,
    fsaState: "",
    fsaEvent: "",
    fsaFacts: "{}",
    fsaDryRun: false,
    fsaOutText: "",
    mcpTool: "exert_check",
    mcpLastTool: "",
    mcpArgs: "{}",
    mcpStructuredText: "",
    mcpRawText: "",
    mcpLatency: "—",
    mcpStatus: "ready",
    mcpTools: null,
  };

  /** @param {string} right @param {Record<string, any>} [extra] */
  const splitView = (right, extra = {}) => ({
    records: {},
    [right]: { split: "right", of: "records", ratio: recordsRatio },
    ...extra,
  });

  /** @type {import("lmnop/layar").StageSpec} */
  const stageSpec = {
    views: {
      editor: splitView("editorCode", {
        editorPreview: { split: "down", of: "editorCode", ratio: 0.68, min: 96 },
      }),
      graph: splitView("graph"),
      fsa: splitView("fsa"),
      sim: splitView("mcpArgs", {
        mcpStructured: { split: "down", of: "mcpArgs", ratio: 0.4, min: 96 },
        mcpRaw: { split: "down", of: "mcpStructured", ratio: 0.5, min: 96 },
      }),
      files: splitView("files"),
      otel: splitView("otelCharts", {
        otelJson: { split: "down", of: "otelCharts", ratio: 0.38, min: 96 },
      }),
    },
    panes: {
      records: { mount: mountRecordsPane },
      editorCode: { mount: mountEditorCodePane },
      editorPreview: { mount: mountEditorPreviewPane },
      graph: { mount: mountGraphPane },
      fsa: { mount: mountFsaPane },
      mcpArgs: { mount: mountMcpArgsPane },
      mcpStructured: { mount: mountMcpStructuredPane },
      mcpRaw: { mount: mountMcpRawPane },
      files: { mount: mountFilesPane },
      otelCharts: { mount: mountOtelChartsPane },
      otelJson: { mount: mountOtelJsonPane },
    },
  };

  const stage = lay(
    stageSpec,
    {},
    {
      view: initialView,
      layout: normalizedLayout,
      scope: scopeInit,
      signal: rootAc.signal,
      fit: "contain",
    },
  );

  const UI_KEYS = [
    "groupByKind",
    "wrapLines",
    "showGraphOrphans",
    "showFullGraph",
    "fsShowIgnored",
  ];
  let syncingLayout = false;
  const saveWorkbench = () => {
    try {
      const snap = stage.serialize();
      const activeRatio = extractRecordsRatio(snap.trees?.[stage.view]);
      if (activeRatio !== null) recordsRatio = activeRatio;
      /** @type {Record<string, boolean>} */
      const ui = {};
      for (const k of UI_KEYS) ui[k] = Boolean(stage.scope[k]);
      localStorage.setItem(
        "exert.workbench",
        JSON.stringify({
          recordsRatio,
          layout: { ...snap, trees: applyRecordsRatioToTrees(snap.trees, recordsRatio) },
          ui,
        }),
      );
    } catch {
      // ignore storage quota or privacy-mode failures
    }
  };
  stage.addEventListener(
    "lay:layout",
    () => {
      if (!syncingLayout) saveWorkbench();
    },
    { signal: rootAc.signal },
  );
  op.bind(
    () => {
      void stage.scope.activeTab;
      for (const k of UI_KEYS) void stage.scope[k];
      saveWorkbench();
    },
    { signal: rootAc.signal },
  );

  stage.scope.setActiveTab = (/** @type {string} */ nextTab) => {
    if (!(nextTab in stageSpec.views)) return;
    const prevSnap = stage.serialize();
    const curRatio = extractRecordsRatio(prevSnap.trees?.[stage.view]);
    if (curRatio !== null) recordsRatio = curRatio;

    if (stage.view !== nextTab) {
      stage.view = nextTab;
    }
    const nextSnap = stage.serialize();
    const nextRatio = extractRecordsRatio(nextSnap.trees?.[nextTab]);
    if (nextRatio !== null && Math.abs(nextRatio - recordsRatio) > 1e-4) {
      syncingLayout = true;
      try {
        stage.restore(
          /** @type {any} */ ({
            ...nextSnap,
            view: nextTab,
            trees: applyRecordsRatioToTrees(nextSnap.trees, recordsRatio),
          }),
        );
      } finally {
        syncingLayout = false;
      }
    }
    stage.scope.activeTab = nextTab;
  };

  stage.scope.refreshOtel = async () => {
    try {
      stage.scope.otelSnapshot = await client.getOtelBuffer(200, rootAc.signal);
    } catch {
      // ignore transient poll failures
    }
  };

  stage.scope.switchFile = (/** @type {string} */ targetPath) => {
    const files = /** @type {Array<{ path: string, content: string }>} */ (
      stage.scope.canonFiles ?? []
    );
    const hit = files.find((f) => f.path === targetPath);
    if (!hit) return;
    stage.scope.activeFile = hit.path;
    stage.scope.savedContent = hit.content;
    stage.scope.content = hit.content;
    stage.scope.selectedLine = 0;
    stage.scope.showDiff = false;
    stage.scope.setActiveTab?.("editor");
  };

  stage.scope.triggerCheck = async () => {
    stage.scope.statusKind = "running";
    stage.scope.statusNote = "checking…";
    /** @type {string[]} */
    const filters = [];
    for (const [k, vals] of Object.entries(stage.scope.activeTags ?? {})) {
      if (Array.isArray(vals) && vals.length > 0) filters.push(`${k}=${vals.join(",")}`);
    }
    const checkArgs = { filters, jobs: 4 };
    stage.scope.mcpTool = "exert_check";
    stage.scope.mcpLastTool = "exert_check";
    stage.scope.mcpArgs = JSON.stringify(checkArgs);
    stage.scope.mcpLatency = "…";
    stage.scope.mcpStatus = "running";
    /** @param {unknown} err */
    const fmtErr = (err) => {
      if (err instanceof ExertClientError) {
        return err.hint ? `${err.message} — ${err.hint}` : err.message;
      }
      return err instanceof Error ? err.message : String(err);
    };
    const t0 = performance.now();
    await op({ key: "admin-check", signal: rootAc.signal }, async (o) => {
      stage.scope._localCheckInFlight = true;
      try {
        const res = await client.runCheck(checkArgs, o.signal);
        const elapsedMs = performance.now() - t0;
        stage.scope.mcpLatency = `${elapsedMs.toFixed(1)} ms`;
        stage.scope.mcpStructuredText = JSON.stringify(res?.data ?? res, null, 2);
        stage.scope.mcpRawText = JSON.stringify(res, null, 2);
        /** @type {Map<string, "pass" | "fail" | "waived" | "running">} */
        const nextMap = new Map();
        if (res?.data) {
          for (const id of res.data.passed ?? []) nextMap.set(String(id), "pass");
          for (const id of res.data.waived ?? []) nextMap.set(String(id), "waived");
          const wallMs = Number(res.data.elapsed_ms ?? 0);
          const stageTotalMs = Number(res.data.stage_total_ms ?? 0);
          stage.scope.lastCheck = {
            passed: res.data.passed ?? [],
            waived: res.data.waived ?? [],
            failed: [],
            elapsedMs: wallMs,
            stageTotalMs,
          };
          const timingNote =
            stageTotalMs > wallMs && wallMs > 0 ? ` · ${wallMs}ms/${stageTotalMs}ms` : "";
          stage.scope.statusKind = "ok";
          stage.scope.statusNote = `check ok (${(res.data.passed ?? []).length}✓${timingNote})`;
          stage.scope.mcpStatus = "ok";
        } else if (Array.isArray(res?.errors)) {
          const failedIds = res.errors.map((/** @type {any} */ e) => String(e.id ?? e.code));
          const firstHint =
            res.errors.find(
              (/** @type {any} */ e) => typeof e?.hint === "string" && e.hint.length > 0,
            )?.hint ?? "";
          for (const id of failedIds) nextMap.set(id, "fail");
          stage.scope.lastCheck = {
            passed: [],
            waived: [],
            failed: failedIds,
            elapsedMs: 0,
            stageTotalMs: 0,
          };
          stage.scope.statusKind = "error";
          stage.scope.statusNote = firstHint
            ? `check failed (${failedIds.length}✗) — ${firstHint}`
            : `check failed (${failedIds.length}✗)`;
          stage.scope.mcpStatus = "error";
          stage.scope.setActiveTab?.("sim");
        }
        stage.scope.gateStatus = nextMap;
        await stage.scope.refreshOtel();
      } catch (err) {
        if (err instanceof Error && err.name === "AbortError") return;
        const elapsedMs = performance.now() - t0;
        const errPayload =
          err instanceof ExertClientError && err.errors.length > 0
            ? { errors: err.errors }
            : { error: err instanceof Error ? err.message : String(err) };
        stage.scope.mcpLatency = `${elapsedMs.toFixed(1)} ms`;
        stage.scope.mcpStatus = "error";
        stage.scope.mcpStructuredText = JSON.stringify(errPayload, null, 2);
        stage.scope.mcpRawText = JSON.stringify(errPayload, null, 2);
        stage.scope.statusKind = "error";
        stage.scope.statusNote = fmtErr(err);
        stage.scope.setActiveTab?.("sim");
      } finally {
        stage.scope._localCheckInFlight = false;
      }
    });
  };

  const saveBtn = lmn(
    "button",
    {
      type: "button",
      class: "primary",
      "data-ref": "saveBtn",
      do: ({ on }) => {
        on("click", async () => {
          stage.scope.statusKind = "running";
          stage.scope.statusNote = "saving…";
          try {
            const res = await client.saveCanon(
              {
                fingerprint: String(stage.scope.fingerprint),
                file: String(stage.scope.activeFile),
                content: String(stage.scope.content),
              },
              rootAc.signal,
            );
            stage.scope.fingerprint = res.fingerprint;
            stage.scope.savedContent = stage.scope.content;
            stage.scope.canonFiles = (stage.scope.canonFiles ?? []).map((/** @type {any} */ f) =>
              f.path === stage.scope.activeFile ? { ...f, content: stage.scope.content } : f,
            );
            stage.scope.showDiff = false;
            stage.scope.statusKind = "ok";
            stage.scope.statusNote = "saved";
            await stage.scope.refreshOtel();
          } catch (err) {
            stage.scope.statusKind = "error";
            stage.scope.statusNote =
              err instanceof ExertClientError && err.hint
                ? `${err.message} — ${err.hint}`
                : err instanceof Error
                  ? err.message
                  : String(err);
          }
        });
      },
    },
    [lmn("span", { class: "icon-slot" }, [icon("save")]), "Save"],
  );

  const reloadBtn = lmn(
    "button",
    {
      type: "button",
      "data-ref": "reloadBtn",
      do: ({ on }) => {
        on("click", async () => {
          stage.scope.statusKind = "running";
          stage.scope.statusNote = "reloading…";
          try {
            const fresh = await client.getCanon(rootAc.signal);
            csrfToken = fresh.csrf || csrfToken;
            stage.scope.fingerprint = fresh.fingerprint;
            stage.scope.canonFiles = fresh.files;
            stage.scope.tagLimits = fresh.tag_limits ?? {};
            const cur =
              fresh.files.find((f) => f.path === stage.scope.activeFile) ?? fresh.files[0];
            if (cur) {
              stage.scope.activeFile = cur.path;
              stage.scope.workspace = fresh.workspace ?? stage.scope.workspace;
              stage.scope.savedContent = cur.content;
              stage.scope.content = cur.content;
            }
            stage.scope.statusKind = "ok";
            stage.scope.statusNote = "reloaded";
            await stage.scope.refreshOtel();
          } catch (err) {
            stage.scope.statusKind = "error";
            stage.scope.statusNote =
              err instanceof ExertClientError && err.hint
                ? `${err.message} — ${err.hint}`
                : err instanceof Error
                  ? err.message
                  : String(err);
          }
        });
      },
    },
    [lmn("span", { class: "icon-slot" }, [icon("refresh")]), "Reload"],
  );

  const checkBtn = lmn(
    "button",
    {
      type: "button",
      "data-ref": "checkBtn",
      do: ({ on }) => {
        on("click", () => {
          void stage.scope.triggerCheck();
        });
      },
    },
    [lmn("span", { class: "icon-slot" }, [icon("play")]), "Check"],
  );

  /** @type {Map<string, HTMLButtonElement>} */
  const themeBtns = new Map();
  const themeSeg = lmn(
    "fieldset",
    { class: "theme-seg", "aria-label": "Color theme" },
    [
      { opt: "light", ic: "sun", title: "Light theme" },
      { opt: "system", ic: "monitor", title: "System theme" },
      { opt: "dark", ic: "moon", title: "Dark theme" },
    ].map((t) => {
      const btn = lmn(
        "button",
        {
          type: "button",
          class: `seg-btn${themeMode === t.opt ? " active" : ""}`,
          "data-theme-opt": t.opt,
          title: t.title,
          do: ({ on }) => {
            on("click", () => {
              themeMode = /** @type {"light" | "system" | "dark"} */ (t.opt);
              localStorage.setItem("exert.theme", themeMode);
              applyTheme(themeMode);
              for (const [k, b] of themeBtns) b.classList.toggle("active", k === themeMode);
            });
          },
        },
        [icon(t.ic)],
      );
      themeBtns.set(t.opt, btn);
      return btn;
    }),
  );

  const statusPill = lmn("button", {
    type: "button",
    class: "status-pill is-synced",
    "data-ref": "status",
    "data-state": "synced",
    "aria-live": "polite",
    title: "Click to inspect last check / MCP result",
    do: ({ on }) => {
      on("click", () => {
        stage.scope.setActiveTab?.("sim");
      });
    },
  });

  const logoutBtn = lmn(
    "button",
    {
      type: "button",
      class: "logout-btn",
      "data-ref": "logoutBtn",
      hidden: !me.auth_enabled,
      do: ({ on }) => {
        on("click", async () => {
          rootAc.abort();
          await client.logout();
          renderLogin(appRoot, client, boot);
        });
      },
    },
    "Logout",
  );

  const topbar = lmn("header", { class: "topbar" }, [
    lmn("div", { class: "actions" }, [
      lmn("span", { class: "brand-pill", title: "exert workbench" }, [brandMark(20)]),
      saveBtn,
      reloadBtn,
      checkBtn,
      themeSeg,
      statusPill,
    ]),
    logoutBtn,
  ]);

  op.bind(
    () => {
      const diff = computeLineDiff(
        String(stage.scope.savedContent ?? ""),
        String(stage.scope.content ?? ""),
      );
      const dirtyRows = diff.added + diff.removed + diff.modified;
      const rawKind = String(stage.scope.statusKind ?? "synced");
      const note = String(stage.scope.statusNote ?? "");

      /** @type {"synced" | "unsynced" | "running" | "ok" | "error"} */
      let state = "synced";
      let icName = "check";
      let label = "synced";

      if (rawKind === "running") {
        state = "running";
        icName = "pulse";
        label = note || "working…";
      } else if (rawKind === "error") {
        state = "error";
        icName = "alert";
        label = note || "error";
      } else if (dirtyRows > 0) {
        state = "unsynced";
        icName = "diamond";
        label = `${dirtyRows} unsynced`;
      } else if (rawKind === "ok" && note) {
        state = "ok";
        icName = "check";
        label = note;
      }

      statusPill.className = `status-pill is-${state}`;
      statusPill.setAttribute("data-state", state);
      statusPill.title = label;
      statusPill.replaceChildren(lmn("span", { class: "icon-slot" }, [icon(icName)]), label);
      const wsTitle = String(stage.scope.workspace ?? "").trim();
      const rawFile = String(stage.scope.activeFile ?? ".exert.jsonl");
      const fileTitle =
        rawFile.slice(Math.max(rawFile.lastIndexOf("/"), rawFile.lastIndexOf("\\")) + 1) || rawFile;
      const baseTitle =
        wsTitle && wsTitle !== "." ? `${fileTitle} - ${wsTitle} - exert` : `${fileTitle} - exert`;
      document.title = dirtyRows > 0 ? `● ${baseTitle}` : baseTitle;
    },
    { signal: rootAc.signal },
  );

  const sseStream = stream(null, {
    staleAfter: 45_000,
    pauseWhenHidden: true,
    signal: rootAc.signal,
  });
  sseStream.pipe(
    () => {
      stage.scope.sseHealth = "live";
      void stage.scope.refreshOtel();
    },
    {
      onStale: () => {
        stage.scope.sseHealth = "stale";
      },
      onGap: () => {
        stage.scope.sseHealth = "gap";
      },
    },
  );

  if (typeof EventSource !== "undefined") {
    const startSeq = Number(initialOtel?.seq ?? 0);
    let sseErrors = 0;
    const es = new EventSource(`/admin/sse?after_seq=${startSeq}`);
    es.addEventListener("open", () => {
      sseErrors = 0;
      stage.scope.sseHealth = "live";
    });
    es.addEventListener("otel", (ev) => {
      sseErrors = 0;
      sseStream.push(/** @type {MessageEvent} */ (ev).data);
    });
    es.addEventListener("canon", (ev) => {
      sseErrors = 0;
      sseStream.push(/** @type {MessageEvent} */ (ev).data);
    });
    es.addEventListener("run", (ev) => {
      sseErrors = 0;
      stage.scope.sseHealth = "live";
      let msg;
      try {
        msg = JSON.parse(String(/** @type {MessageEvent} */ (ev).data ?? "{}"));
      } catch {
        return;
      }
      if (!msg || typeof msg !== "object") return;
      if (msg.kind === "run_start") {
        stage.scope.gateStatus = new Map();
        stage.scope.statusKind = "running";
        stage.scope.statusNote =
          typeof msg.total === "number" ? `running 0/${msg.total}…` : "running…";
      } else if (msg.kind === "node_start" && typeof msg.id === "string") {
        const next = new Map(stage.scope.gateStatus);
        next.set(msg.id, "running");
        stage.scope.gateStatus = next;
        if (typeof msg.total === "number" && typeof msg.done === "number") {
          stage.scope.statusKind = "running";
          stage.scope.statusNote = `running ${msg.id} (${msg.done}/${msg.total})`;
        }
      } else if (msg.kind === "node_done" && typeof msg.id === "string") {
        const next = new Map(stage.scope.gateStatus);
        next.set(msg.id, msg.ok ? "pass" : "fail");
        stage.scope.gateStatus = next;
        if (typeof msg.total === "number" && typeof msg.done === "number") {
          stage.scope.statusNote = `${msg.ok ? "✓" : "✗"} ${msg.id} (${msg.done}/${msg.total})`;
        }
      } else if (msg.kind === "run_done") {
        let hadRunning = false;
        const next = new Map(stage.scope.gateStatus);
        for (const [k, v] of next) {
          if (v === "running") {
            next.delete(k);
            hadRunning = true;
          }
        }
        if (hadRunning) stage.scope.gateStatus = next;
        if (!stage.scope._localCheckInFlight && stage.scope.statusKind === "running") {
          stage.scope.statusKind = "ok";
          stage.scope.statusNote = "check done";
        }
        void stage.scope.refreshOtel();
      }
    });
    es.addEventListener("error", () => {
      sseErrors += 1;
      if (es.readyState === EventSource.CLOSED || sseErrors >= 2) {
        sseStream.markGap();
      }
    });
    rootAc.signal.addEventListener("abort", () => {
      es.close();
      sseStream.close();
    });
  }

  appRoot.replaceChildren(topbar, lmn("div", { class: "stage-wrap" }, [stage]));
}

void boot();
