// @ts-check
import { lmn } from "lmnop/lmn";
import { op } from "lmnop/op";
import { icon } from "../icons.js";

/**
 * Format byte size compactly.
 * @param {number} bytes
 */
function fmtBytes(bytes) {
  if (!Number.isFinite(bytes) || bytes < 0) return "—";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

/**
 * Format unix timestamp (seconds) as compact YYYY-MM-DD HH:MM.
 * @param {number} secs
 */
function fmtMtime(secs) {
  if (!Number.isFinite(secs) || secs <= 0) return "—";
  const d = new Date(secs * 1000);
  const pad = (/** @type {number} */ n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/**
 * Mount the workspace file explorer pane (GET /admin/fs) as a flat structure view.
 * Only directories (drill-down) and loaded .jsonl canon files (switch active file) are interactive.
 * @param {import("lmnop/layar").PaneContext<any, any>} ctx
 */
export function mountExplorerPane(ctx) {
  const client = /** @type {ReturnType<import("../client.js").createClient>} */ (ctx.scope.client);
  const dirLabel = lmn("span", { class: "explorer-title", "data-ref": "dirLabel" }, "workspace");
  const ignoredBtn = lmn(
    "button",
    {
      type: "button",
      class: "toggle-pill",
      "data-ref": "fsIgnoredBtn",
      "aria-pressed": "false",
      title: "Show .gitignored files and directories",
      do: ({ on }) => {
        on("click", () => {
          ctx.scope.fsShowIgnored = !ctx.scope.fsShowIgnored;
        });
      },
    },
    "Ignored",
  );
  const upBtn = lmn(
    "button",
    {
      type: "button",
      class: "mini",
      "data-ref": "upBtn",
      hidden: true,
      do: ({ on }) => {
        on("click", () => {
          const cur = String(ctx.scope.fsDir ?? ".");
          const parts = cur.split("/").filter((s) => s && s !== ".");
          parts.pop();
          ctx.scope.fsDir = parts.join("/") || ".";
        });
      },
    },
    "Up",
  );
  const fsHost = lmn("div", { class: "pane-scroll fs-list", "data-ref": "fsHost" });

  /**
   * @param {string} dir
   * @param {boolean} showAll
   */
  const loadDir = async (dir, showAll) => {
    await op({ key: "fs-list", signal: ctx.signal }, async (o) => {
      try {
        const res = await client.listFs(dir === "." ? "" : dir, o.signal, showAll);
        const loadedFiles = /** @type {Array<{ path: string, content: string }>} */ (
          ctx.scope.canonFiles ?? []
        );
        const activeFile = String(ctx.scope.activeFile ?? "");
        const ws = String(ctx.scope.workspace ?? "").trim();
        const rootLabel = ws && ws !== "." ? ws : "workspace";
        const heading = res.dir && res.dir !== "." ? `${rootLabel}/${res.dir}` : rootLabel;

        dirLabel.replaceChildren(lmn("span", { class: "icon-slot" }, [icon("folder")]), heading);
        upBtn.hidden = !res.dir || res.dir === ".";

        /** @type {Node[]} */
        const items = [];
        for (const entry of res.entries ?? []) {
          const fullRel =
            res.dir && res.dir !== "." ? `${res.dir}/${entry.name}` : String(entry.name);
          const matchedCanon = loadedFiles.find(
            (f) => f.path === fullRel || f.path.endsWith(`/${fullRel}`) || f.path === entry.name,
          );
          const isActive = Boolean(matchedCanon && matchedCanon.path === activeFile);
          const locked = !entry.is_dir && entry.readable === false;
          const interactive = Boolean(entry.is_dir || (matchedCanon && !locked));
          const sizeText = entry.is_dir ? "dir" : fmtBytes(Number(entry.size ?? 0));
          const mtimeText = fmtMtime(Number(entry.mtime ?? 0));

          const rowKids = [
            lmn("span", { class: "fs-name" }, [
              lmn("span", { class: "icon-slot" }, [
                icon(locked ? "lock" : entry.is_dir ? "folder" : "file"),
              ]),
              String(entry.name),
              matchedCanon ? lmn("span", { class: "badge" }, "canon") : "",
            ]),
            lmn("span", { class: "fs-meta" }, [
              lmn("span", { class: "fs-col fs-size" }, sizeText),
              lmn("span", { class: "fs-col fs-mtime" }, mtimeText),
              lmn("span", { class: "fs-col fs-mode" }, entry.is_dir ? "—" : String(entry.mode)),
            ]),
          ];

          if (interactive) {
            items.push(
              lmn(
                "button",
                {
                  type: "button",
                  class: `fs-row fs-item is-interactive${entry.is_dir ? " is-dir" : ""}${isActive ? " active-file" : ""}`,
                  do: ({ on }) => {
                    on("click", () => {
                      if (entry.is_dir) {
                        ctx.scope.fsDir = fullRel;
                      } else if (matchedCanon) {
                        ctx.scope.switchFile?.(matchedCanon.path);
                      }
                    });
                  },
                },
                rowKids,
              ),
            );
          } else {
            items.push(
              lmn(
                "div",
                {
                  class: `fs-row fs-item is-static${locked ? " locked" : ""}`,
                },
                rowKids,
              ),
            );
          }
        }
        fsHost.replaceChildren(...items);
      } catch (err) {
        if (err instanceof Error && err.name === "AbortError") return;
        fsHost.replaceChildren(lmn("p", { class: "muted" }, String(err)));
      }
    });
  };

  ctx.bind(() => {
    const dir = String(ctx.scope.fsDir ?? ".");
    const showAll = Boolean(ctx.scope.fsShowIgnored);
    void ctx.scope.activeFile;
    void ctx.scope.workspace;
    ignoredBtn.classList.toggle("active", showAll);
    ignoredBtn.setAttribute("aria-pressed", String(showAll));
    void loadDir(dir, showAll);
  });

  return lmn("div", { class: "pane-fill" }, [
    lmn("div", { class: "sub-head" }, [
      dirLabel,
      lmn("div", { class: "head-right" }, [ignoredBtn, upBtn]),
    ]),
    fsHost,
  ]);
}
