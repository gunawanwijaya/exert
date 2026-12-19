// @ts-check
import { lmn } from "lmnop/lmn";
import { op } from "lmnop/op";
import { computeLineDiff, formatLineNo } from "../highlight.js";
import { icon, iconLg } from "../icons.js";
import { mountKpiPane } from "./kpi.js";

const KIND_ORDER = [
  "meta",
  "state",
  "fact",
  "tool",
  "gate",
  "edge",
  "upstream",
  "acl",
  "actor",
  "decision",
];

/**
 * Parse one JSONL canon line into a compact display row.
 * @param {string} rawLine
 * @param {number} lineIndex
 */
function parseRow(rawLine, lineIndex) {
  const trimmed = rawLine.trim();
  if (!trimmed) {
    return {
      lineIndex,
      kind: "unknown",
      id: "(empty)",
      enabled: true,
      toggleable: false,
      onDisabled: "reject",
      metaRoot: "",
      metaInit: "",
      tags: /** @type {Record<string, string | string[]>} */ ({}),
      detail: "",
      raw: rawLine,
      valid: false,
    };
  }
  try {
    const obj = JSON.parse(trimmed);
    const kind = typeof obj.kind === "string" ? obj.kind : "unknown";
    const metaRoot = kind === "meta" ? String(obj.root ?? ".") : "";
    const metaInit = kind === "meta" && obj.initial ? String(obj.initial) : "";
    const id =
      typeof obj.id === "string"
        ? obj.id
        : kind === "meta"
          ? `root:${metaRoot}${metaInit ? ` · init:${metaInit}` : ""}`
          : `(line ${lineIndex + 1})`;
    const enabled = obj.enabled !== false;
    const toggleable = kind !== "meta";
    const onDisabled = obj.on_disabled === "pass" ? "pass" : "reject";
    /** @type {Record<string, string | string[]>} */
    const tags =
      obj.tags && typeof obj.tags === "object" && !Array.isArray(obj.tags) ? obj.tags : {};
    let detail = typeof obj.desc === "string" ? obj.desc : "";
    if (!detail && kind === "edge") {
      detail = `${obj.from ?? "?"} --[${obj.on ?? "?"}]--> ${obj.to ?? "?"}`;
    } else if (!detail && Array.isArray(obj.cmd)) {
      detail = obj.cmd.join(" ");
    } else if (!detail && typeof obj.op === "string") {
      detail = `op:${obj.op}`;
    } else if (!detail && kind === "decision") {
      detail = String(obj.title ?? "");
    }
    return {
      lineIndex,
      kind,
      id,
      enabled,
      toggleable,
      onDisabled,
      metaRoot,
      metaInit,
      tags,
      detail,
      raw: rawLine,
      valid: true,
    };
  } catch {
    return {
      lineIndex,
      kind: "error",
      id: "JSON syntax error",
      enabled: true,
      toggleable: false,
      onDisabled: "reject",
      metaRoot: "",
      metaInit: "",
      tags: /** @type {Record<string, string | string[]>} */ ({}),
      detail: trimmed.slice(0, 80),
      raw: rawLine,
      valid: false,
    };
  }
}

/**
 * Toggle enabled:false on a non-meta canon line.
 * @param {string} raw
 * @param {number} lineIndex
 */
function toggleRowEnabled(raw, lineIndex) {
  const lines = raw.split("\n");
  const target = lines[lineIndex];
  if (target === undefined) return raw;
  try {
    const obj = JSON.parse(target);
    if (!obj || typeof obj !== "object" || obj.kind === "meta") return raw;
    if (obj.enabled === false) delete obj.enabled;
    else obj.enabled = false;
    lines[lineIndex] = JSON.stringify(obj);
    return lines.join("\n");
  } catch {
    return raw;
  }
}

/**
 * Build a minimal valid v0.6.0 starter JSONL record for the requested kind.
 * @param {string} kind
 */
function makeKindTemplate(kind) {
  const s = Date.now().toString(36).slice(-4);
  /** @type {Record<string, Record<string, unknown>>} */
  const map = {
    fact: { kind: "fact", id: `fact_${s}`, default: {}, desc: "New fact" },
    tool: {
      kind: "tool",
      id: `tool_${s}`,
      tags: { speed: "fast" },
      cmd: ["true"],
      desc: "New tool",
    },
    state: { kind: "state", id: `state_${s}`, desc: "New state" },
    edge: { kind: "edge", id: `edge.${s}`, from: "dev", on: `ev_${s}`, to: "dev", gates: [] },
    decision: { kind: "decision", id: `adr.${s}`, title: "New decision", reason: "" },
    acl: { kind: "acl", id: `role_${s}`, allow: ["admin:read"] },
    actor: { kind: "actor", id: `actor_${s}`, roles: [], token_env: "EXERT_TOKEN" },
  };
  return JSON.stringify(
    map[kind] ?? {
      kind: "gate",
      id: `g.new_${s}`,
      tags: { speed: "fast" },
      cmd: ["true"],
      desc: "New gate",
    },
  );
}

/**
 * Insert a new starter record at line index `atIndex` (never above :01 meta).
 * @param {string} raw
 * @param {number} atIndex
 * @param {string} [kind]
 */
function insertTemplateRow(raw, atIndex, kind = "gate") {
  const lines = raw.split("\n");
  const pos = Math.max(1, Math.min(lines.length, atIndex));
  lines.splice(pos, 0, makeKindTemplate(kind));
  return lines.join("\n");
}

/**
 * Revert a single modified or added line back to saved content.
 * @param {string} saved
 * @param {string} draft
 * @param {number} lineIndex
 */
function revertSingleLine(saved, draft, lineIndex) {
  const diff = computeLineDiff(saved, draft);
  const lines = draft.split("\n");
  if (diff.addedIndices.has(lineIndex)) {
    lines.splice(lineIndex, 1);
    return lines.join("\n");
  }
  const prev = diff.oldByNewIdx.get(lineIndex);
  if (prev !== undefined) {
    lines[lineIndex] = prev;
    return lines.join("\n");
  }
  return draft;
}

/**
 * Mount the left Records pane (locked 6-card KPI strip, search, kind/tag filters, record list).
 * @param {import("lmnop/layar").PaneContext<any, any>} ctx
 */
export function mountRecordsPane(ctx) {
  const searchKbd = lmn("kbd", { class: "kbd-hint", "data-ref": "searchKbd" }, "Ctrl K");
  const searchInput = /** @type {HTMLInputElement} */ (
    lmn("input", {
      type: "search",
      placeholder: "Filter records, IDs, tags, commands…",
      "aria-label": "Filter canon rows",
      name: "canon_filter",
      "data-ref": "searchInput",
      do: ({ el, on }) => {
        const inp = /** @type {HTMLInputElement} */ (el);
        on("input", () => {
          ctx.scope.searchText = inp.value;
        });
        on("focus", () => {
          searchKbd.textContent = "Esc";
        });
        on("blur", () => {
          searchKbd.textContent = "Ctrl K";
        });
        on("keydown", (ev) => {
          if (ev.key === "Escape") {
            inp.value = "";
            ctx.scope.searchText = "";
            inp.blur();
          }
        });
      },
    })
  );

  /** @param {KeyboardEvent} ev */
  const onGlobalKey = (ev) => {
    if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "k") {
      ev.preventDefault();
      searchInput.focus();
      searchInput.select();
    }
  };
  window.addEventListener("keydown", onGlobalKey, { signal: ctx.signal });

  const viewModeBtn = lmn("button", {
    type: "button",
    class: "icon-btn",
    "data-ref": "viewModeBtn",
    "aria-label": "Toggle list or grouped view",
    title: "Toggle list or grouped view",
    do: ({ on }) => {
      on("click", () => {
        ctx.scope.groupByKind = !ctx.scope.groupByKind;
      });
    },
  });
  const kindBar = lmn("div", { class: "kind-bar", "data-ref": "kindBar" });
  const tagBar = lmn("div", { class: "tag-bar", "data-ref": "tagBar" });
  const recordsHost = lmn("div", {
    role: "listbox",
    "aria-label": "Canon records",
    "data-ref": "recordsHost",
  });

  /** @param {number} atIndex */
  const makeInsertHairline = (atIndex) =>
    lmn(
      "button",
      {
        type: "button",
        class: "hairline-insert",
        tabindex: "-1",
        title: `Insert row at line ${atIndex + 1}`,
        do: ({ on }) => {
          on("click", () => {
            ctx.scope.content = insertTemplateRow(String(ctx.scope.content ?? ""), atIndex);
            ctx.scope.selectedLine = Math.max(1, atIndex);
            ctx.scope.setActiveTab?.("editor");
          });
        },
      },
      [lmn("span", { class: "hairline-plus", "aria-hidden": "true" }, "+")],
    );

  ctx.bind(() => {
    const raw = String(ctx.scope.content ?? "");
    const saved = String(ctx.scope.savedContent ?? "");
    const activeFile = String(ctx.scope.activeFile ?? ".exert.jsonl");
    const workspaceName = String(ctx.scope.workspace ?? "").trim();
    const fpShort = String(ctx.scope.fingerprint ?? "").slice(0, 8);
    const search = String(ctx.scope.searchText ?? "")
      .trim()
      .toLowerCase();
    const kindFilter = /** @type {string | null} */ (ctx.scope.kindFilter ?? null);
    const activeTags = /** @type {Record<string, string[]>} */ (ctx.scope.activeTags ?? {});
    const grouped = Boolean(ctx.scope.groupByKind);
    const selectedLine = Number(ctx.scope.selectedLine ?? 0);

    viewModeBtn.replaceChildren(iconLg(grouped ? "list" : "layers"));

    const lines = raw.split("\n");
    const visibleTotal =
      lines.length > 0 && lines[lines.length - 1] === "" ? lines.length - 1 : lines.length;
    const diff = computeLineDiff(saved, raw);
    /** @type {Array<ReturnType<typeof parseRow>>} */
    const rows = [];
    /** @type {Record<string, number>} */
    const kindCounts = {};
    /** @type {Map<string, Set<string>>} */
    const tagValues = new Map();

    for (let i = 0; i < visibleTotal; i++) {
      const row = parseRow(lines[i], i);
      rows.push(row);
      kindCounts[row.kind] = (kindCounts[row.kind] ?? 0) + 1;
      for (const [k, v] of Object.entries(row.tags)) {
        let set = tagValues.get(k);
        if (!set) {
          set = new Set();
          tagValues.set(k, set);
        }
        if (typeof v === "string") set.add(v);
        else if (Array.isArray(v)) {
          for (const item of v) set.add(String(item));
        }
      }
    }

    /** @type {Node[]} */
    const kPills = [];
    const allSelected = kindFilter === null;
    kPills.push(
      lmn(
        "button",
        {
          type: "button",
          class: `kind-pill kpi-mini-pill kind-all${allSelected ? " is-selected" : ""}`,
          "data-kind-filter": "all",
          "aria-pressed": String(allSelected),
          title: "Show all record kinds",
          do: ({ on }) => {
            on("click", () => {
              ctx.scope.kindFilter = null;
            });
          },
        },
        `all:${visibleTotal}`,
      ),
    );
    for (const kind of KIND_ORDER) {
      const count = kindCounts[kind] ?? 0;
      if (count === 0) continue;
      const isSelected = kindFilter === kind;
      kPills.push(
        lmn(
          "button",
          {
            type: "button",
            class: `kind-pill kpi-mini-pill kind-${kind}${isSelected ? " is-selected" : ""}`,
            "data-kind-filter": kind,
            "aria-pressed": String(isSelected),
            title: `Filter ${kind} rows`,
            do: ({ on }) => {
              on("click", () => {
                ctx.scope.kindFilter = ctx.scope.kindFilter === kind ? null : kind;
              });
            },
          },
          [lmn("span", { class: "icon-slot" }, [icon(kind)]), `${kind}:${count}`],
        ),
      );
    }
    kindBar.replaceChildren(...kPills);

    /** @type {Node[]} */
    const tChips = [];
    for (const [axis, vals] of tagValues) {
      for (const val of [...vals].sort()) {
        const active = (activeTags[axis] ?? []).includes(val);
        tChips.push(
          lmn(
            "button",
            {
              type: "button",
              class: `toggle-pill tag-chip${active ? " active" : ""}`,
              "data-tag-chip": `${axis}=${val}`,
              "aria-pressed": String(active),
              do: ({ on }) => {
                on("click", () => {
                  const next = { ...(ctx.scope.activeTags ?? {}) };
                  const set = new Set(next[axis] ?? []);
                  if (set.has(val)) set.delete(val);
                  else set.add(val);
                  if (set.size === 0) delete next[axis];
                  else next[axis] = [...set];
                  ctx.scope.activeTags = next;
                });
              },
            },
            `${axis}=${val}`,
          ),
        );
      }
    }
    tagBar.replaceChildren(...tChips);

    const activeEntries = Object.entries(activeTags).filter(([, vs]) => vs.length > 0);
    const filtered = rows.filter((row) => {
      if (kindFilter && row.kind !== kindFilter) return false;
      if (activeEntries.length > 0) {
        for (const [axis, allowed] of activeEntries) {
          const val = row.tags[axis];
          if (val === undefined) return false;
          if (typeof val === "string") {
            if (!allowed.includes(val)) return false;
          } else if (Array.isArray(val)) {
            if (!val.some((entry) => allowed.includes(entry))) return false;
          } else {
            return false;
          }
        }
      }
      if (search && !row.raw.toLowerCase().includes(search)) return false;
      return true;
    });

    /** @param {ReturnType<typeof parseRow>} row */
    const renderCard = (row) => {
      const isSelected = row.lineIndex === selectedLine;
      const isDirty = diff.editedIndices.has(row.lineIndex);
      const isWaived = !row.enabled && row.onDisabled === "pass";
      const pillLabel = row.kind === "meta" ? activeFile : row.id;

      const pillBtn = lmn(
        "button",
        {
          type: "button",
          class: `kind-pill row-id-pill kind-${row.kind}${row.enabled ? "" : " is-disabled"}`,
          tabindex: "-1",
          "data-ref": row.kind === "meta" ? "metaFilePill" : "idPill",
          "aria-pressed": row.toggleable ? String(row.enabled) : undefined,
          title: row.toggleable
            ? row.enabled
              ? `Click to disable ${row.id}`
              : `Click to enable ${row.id}`
            : activeFile,
          do: ({ on }) => {
            on("click", (ev) => {
              ev.stopPropagation();
              if (!row.toggleable) return;
              ctx.scope.content = toggleRowEnabled(String(ctx.scope.content ?? ""), row.lineIndex);
              ctx.scope.selectedLine = row.lineIndex;
            });
          },
        },
        [
          lmn("span", { class: "icon-slot" }, [icon(row.kind)]),
          lmn("span", { class: "pill-id-text" }, pillLabel),
        ],
      );

      /** @type {Node[]} */
      const slotItems = [];
      if (isWaived) {
        slotItems.push(lmn("span", { class: "badge warn", title: "on_disabled: pass" }, "waived"));
      }
      if (isDirty) {
        slotItems.push(
          lmn(
            "span",
            { class: "dirty-diamond icon-slot", "data-ref": "rowDirty", title: "Modified" },
            [icon("diamond")],
          ),
          lmn(
            "button",
            {
              type: "button",
              class: "mini undo-btn",
              tabindex: "-1",
              title: "Revert this row",
              "aria-label": "Revert this row",
              do: ({ on }) => {
                on("click", (ev) => {
                  ev.stopPropagation();
                  ctx.scope.content = revertSingleLine(
                    String(ctx.scope.savedContent ?? ""),
                    String(ctx.scope.content ?? ""),
                    row.lineIndex,
                  );
                });
              },
            },
            [icon("undo")],
          ),
        );
      }

      /** @type {Node[]} */
      const tagPills = [];
      let detail = row.detail;
      if (row.kind === "meta") {
        const folderLabel =
          workspaceName && (!row.metaRoot || row.metaRoot === ".")
            ? workspaceName
            : row.metaRoot || workspaceName || ".";
        tagPills.push(
          lmn("span", { class: "mini-tag meta-chip", "data-ref": "metaFolderChip" }, [
            lmn("span", { class: "icon-slot" }, [icon("folder")]),
            folderLabel,
          ]),
        );
        const metaParts = [];
        if (fpShort) metaParts.push(`fp:${fpShort}`);
        if (row.metaInit) metaParts.push(`initial: ${row.metaInit}`);
        if (metaParts.length > 0) {
          detail = metaParts.join("  ·  ");
        }
      } else {
        for (const [k, v] of Object.entries(row.tags)) {
          const text = `${k}=${Array.isArray(v) ? v.join(",") : v}`;
          tagPills.push(lmn("span", { class: "mini-tag" }, text));
        }
      }

      /** @type {Node[]} */
      const line1 = [
        lmn("span", { class: "lineno" }, formatLineNo(row.lineIndex + 1, visibleTotal)),
        pillBtn,
      ];
      if (tagPills.length > 0) line1.push(lmn("div", { class: "row-tags" }, tagPills));
      line1.push(lmn("span", { class: "row-slot" }, slotItems));

      /** @type {Node[]} */
      const body = [lmn("div", { class: "row-line1" }, line1)];
      if (detail) body.push(lmn("div", { class: "row-detail" }, detail));

      return lmn(
        "div",
        {
          class: `row-card${isSelected ? " selected" : ""}${row.enabled ? "" : " is-disabled"}${row.kind === "meta" ? " is-meta" : ""}`,
          role: "option",
          tabindex: "0",
          "aria-selected": String(isSelected),
          "data-line": String(row.lineIndex),
          do: ({ on }) => {
            on("click", () => {
              ctx.scope.selectedLine = row.lineIndex;
              if (row.kind !== "meta" && row.valid) {
                ctx.scope.selectedNodeKey = `${row.kind}:${row.id}`;
              }
            });
            on("keydown", (ev) => {
              if (ev.key === "Enter" || ev.key === " ") {
                ev.preventDefault();
                ctx.scope.selectedLine = row.lineIndex;
              }
            });
          },
        },
        body,
      );
    };

    /** @type {Node[]} */
    const children = [];
    if (grouped) {
      /** @type {Map<string, Array<ReturnType<typeof parseRow>>>} */
      const groups = new Map();
      for (const row of filtered) {
        const list = groups.get(row.kind) ?? [];
        list.push(row);
        groups.set(row.kind, list);
      }
      for (const [kind, list] of groups) {
        const lastIdx = list[list.length - 1]?.lineIndex ?? Math.max(0, visibleTotal - 1);
        /** @type {Array<Node | string>} */
        const hdrKids = [
          lmn("span", { class: "icon-slot" }, [icon(kind)]),
          lmn("span", null, `${kind} (${list.length})`),
        ];
        if (kind !== "meta" && kind !== "error" && kind !== "unknown") {
          hdrKids.push(
            lmn(
              "button",
              {
                type: "button",
                class: "group-add-btn",
                title: `Add new ${kind}`,
                "aria-label": `Add new ${kind}`,
                do: ({ on }) => {
                  on("click", () => {
                    const insertAt = Math.max(1, lastIdx + 1);
                    ctx.scope.content = insertTemplateRow(
                      String(ctx.scope.content ?? ""),
                      insertAt,
                      kind,
                    );
                    ctx.scope.selectedLine = insertAt;
                    ctx.scope.setActiveTab?.("editor");
                  });
                },
              },
              "+",
            ),
          );
        }
        children.push(lmn("div", { class: `group-title kind-${kind}` }, hdrKids));
        for (const row of list) {
          children.push(renderCard(row));
        }
      }
    } else {
      for (const row of filtered) {
        children.push(renderCard(row));
        children.push(makeInsertHairline(row.lineIndex + 1));
      }
    }
    recordsHost.replaceChildren(...children);
  });

  const kpiSection = lmn("section", { class: "kpi-bar", "aria-label": "Engine telemetry KPIs" }, [
    mountKpiPane({
      scope: ctx.scope,
      signal: ctx.signal,
      bind: (fn) => op.bind(fn, { signal: ctx.signal }),
    }),
  ]);

  return lmn("div", { class: "pane-fill records-pane" }, [
    kpiSection,
    lmn("div", { class: "search-shell" }, [
      lmn("div", { class: "search-box" }, [
        lmn("span", { class: "icon-slot" }, [icon("search")]),
        searchInput,
        searchKbd,
      ]),
      viewModeBtn,
    ]),
    kindBar,
    tagBar,
    lmn("div", { class: "pane-scroll" }, [recordsHost]),
  ]);
}
