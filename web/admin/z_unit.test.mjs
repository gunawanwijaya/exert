import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { describe, it } from "node:test";
import { fileURLToPath } from "node:url";
import {
  expandSubgraph,
  indexCanonGraph,
  PILL_H,
  pillEdgePath,
  stadiumRayAnchor,
} from "./src_graph.js";
import {
  computeLineDiff,
  diffInlineSpan,
  formatLineNo,
  on,
  validateCanonLines,
} from "./src_highlight.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "../..");

function findChrome() {
  for (const bin of ["chromium", "chromium-browser", "google-chrome", "google-chrome-stable"]) {
    const paths = (process.env.PATH ?? "").split(":");
    for (const dir of paths) {
      if (!dir) continue;
      const full = path.join(dir, bin);
      if (fs.existsSync(full)) return full;
    }
  }
  return null;
}

function getFreePort() {
  return new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.listen(0, "127.0.0.1", () => {
      const addr = srv.address();
      const port = typeof addr === "object" && addr ? addr.port : 0;
      srv.close(() => resolve(port));
    });
    srv.on("error", reject);
  });
}

async function waitForHttp(url, timeoutMs = 8000, proc = null) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    if (proc && proc.exitCode !== null) {
      throw new Error(`Process exited early with code ${proc.exitCode}`);
    }
    try {
      const res = await fetch(url);
      if (res.ok) return res;
    } catch {
      // retry until ready
    }
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`Timed out waiting for ${url}`);
}

describe("admin/src_highlight & src_graph unit suite", () => {
  it("pads 1-based line numbers to totalLines width", () => {
    assert.equal(formatLineNo(1, 9), ":1");
    assert.equal(formatLineNo(3, 18), ":03");
    assert.equal(formatLineNo(18, 18), ":18");
    assert.equal(formatLineNo(7, 120), ":007");
  });

  it("wires single and mapped events via composable on() do-callback", () => {
    const target = new EventTarget();
    /** @type {string[]} */
    const seen = [];
    on("ping", () => seen.push("single"))(target);
    on({ alpha: () => seen.push("a"), beta: () => seen.push("b") })(target);
    target.dispatchEvent(new Event("ping"));
    target.dispatchEvent(new Event("alpha"));
    target.dispatchEvent(new Event("beta"));
    assert.deepEqual(seen, ["single", "a", "b"]);
  });

  it("forbids internal and duplicate trailing empty lines while allowing single trailing EOF newline", () => {
    const validWithTrailingEof = [
      '{"kind":"meta","root":"."}',
      '{"kind":"fact","id":"f1","default":"ok"}',
      "",
    ].join("\n");
    assert.equal(validateCanonLines(validWithTrailingEof).length, 0);

    const internalBlank = [
      '{"kind":"meta","root":"."}',
      "",
      '{"kind":"fact","id":"f1","default":"ok"}',
    ].join("\n");
    const diagsInternal = validateCanonLines(internalBlank);
    assert.equal(diagsInternal.length, 1);
    assert.equal(diagsInternal[0].lineIndex, 1);
    assert.match(diagsInternal[0].message, /Empty lines are not allowed/);

    const doubleTrailing = [
      '{"kind":"meta","root":"."}',
      '{"kind":"fact","id":"f1","default":"ok"}',
      "",
      "",
    ].join("\n");
    const diagsDouble = validateCanonLines(doubleTrailing);
    assert.equal(diagsDouble.length, 2);
  });

  it("validates actor strict XOR (kdf_env vs token_env) and edge fields", () => {
    const badCanon = [
      '{"kind":"actor","id":"a1","kdf_env":"K1","token_env":"T1"}',
      '{"kind":"actor","id":"a2","token_env":"bad-lower"}',
      '{"kind":"edge","id":"e1","from":"dev","on":""}',
      '{"kind":"bogus","id":"x"}',
    ].join("\n");
    const diags = validateCanonLines(badCanon);
    assert.ok(diags.some((d) => d.lineIndex === 0 && d.message.includes("strict XOR")));
    assert.ok(diags.some((d) => d.lineIndex === 1 && d.message.includes("token_env must match")));
    assert.ok(diags.some((d) => d.lineIndex === 2 && d.message.includes("edge 'on'")));
    assert.ok(diags.some((d) => d.lineIndex === 2 && d.message.includes("edge missing 'to'")));
    assert.ok(diags.some((d) => d.lineIndex === 3 && d.message.includes("Unknown kind")));
  });

  it("computes inline diff spans cleanly", () => {
    const sp = diffInlineSpan(
      '{"kind":"gate","id":"g1","cmd":["true"]}',
      '{"kind":"gate","id":"g1","cmd":["true"],"enabled":false}',
    );
    assert.equal(sp.delMid, "");
    assert.equal(sp.addMid, ',"enabled":false');
    assert.equal(sp.suffix, "}");
  });

  it("extracts [[from, edge, to]] tuples without *global*, solves Sugiyama left-to-right ranks, and routes 360-deg capsule edges", () => {
    const sample = [
      '{"kind":"meta","root":"."}',
      '{"kind":"fact","id":"min_cov","default":80}',
      '{"kind":"tool","id":"x04.cov","cmd":["tool","cov","min_cov"]}',
      '{"kind":"gate","id":"g.fast","cmd":["true"]}',
      '{"kind":"gate","id":"x04.gate","cmd":["bin/tool","cov"]}',
      '{"kind":"edge","id":"e.pre","from":"dev","on":"pre","to":"verified","gates":["x04.gate"]}',
      '{"kind":"acl","id":"role.admin","allow":["admin:*"]}',
      '{"kind":"actor","id":"actor.dev","roles":["role.admin"],"kdf_env":"DEV_KDF","enabled":false}',
    ].join("\n");

    const idx = indexCanonGraph(sample);
    assert.equal(idx.nodes.has("state:*global*"), false, "Must not synthesize fake *global* hub");
    assert.ok(idx.tuples.some((t) => t[0] === "tool:x04.cov" && t[2] === "fact:min_cov"));

    const cold = expandSubgraph(idx, new Set());
    assert.equal(cold.nodes.length, 0);
    assert.equal(cold.links.length, 0);

    const full = expandSubgraph(
      idx,
      new Set(["edge:e.pre", "gate:x04.gate", "tool:x04.cov"]),
      "all",
    );
    const byKey = new Map(full.nodes.map((n) => [n.key, n]));
    const nDev = byKey.get("state:dev");
    const nEdge = byKey.get("edge:e.pre");
    const nGate = byKey.get("gate:x04.gate");
    const nTool = byKey.get("tool:x04.cov");
    const nFact = byKey.get("fact:min_cov");
    assert.ok(nDev && nEdge && nGate && nTool && nFact);
    assert.ok(nDev.x < nEdge.x && nEdge.x < nGate.x && nGate.x < nTool.x && nTool.x < nFact.x);

    const downHit = stadiumRayAnchor({ x: 100, y: 50, w: 120, h: PILL_H }, 0, 1);
    assert.equal(downHit.x, 160);
    assert.equal(downHit.y, 50 + PILL_H);
    assert.match(
      pillEdgePath({ x: 20, y: 20, w: 120, h: PILL_H }, { x: 240, y: 60, w: 120, h: PILL_H }),
      /^M\d+\.\d,\d+\.\d C/,
    );
  });

  it("uses LCS diff so inserting a row never shift-marks rows below it", () => {
    const saved = [
      '{"kind":"meta","root":"."}',
      '{"kind":"gate","id":"g1","cmd":["true"]}',
      '{"kind":"gate","id":"g2","cmd":["true"]}',
      '{"kind":"decision","id":"d1","title":"T"}',
    ].join("\n");
    const inserted = [
      '{"kind":"meta","root":"."}',
      '{"kind":"fact","id":"inserted","default":1}',
      '{"kind":"gate","id":"g1","cmd":["true"]}',
      '{"kind":"gate","id":"g2","cmd":["true"]}',
      '{"kind":"decision","id":"d1","title":"T"}',
    ].join("\n");

    const diff = computeLineDiff(saved, inserted);
    assert.equal(diff.added, 1);
    assert.equal(diff.modified, 0);
    assert.equal(diff.removed, 0);
    assert.deepEqual([...diff.editedIndices], [1]);
    assert.deepEqual([...diff.addedIndices], [1]);
  });
});

describe("admin Layar workbench headless CDP integration", () => {
  it("boots exert serve --http and verifies unified 2-tier pills, LINES 7-pill summary, CVD single-icon toggle, Wrap gutter, integer-px Sugiyama Graph, FSA, and MCP", {
    timeout: 25_000,
  }, async (t) => {
    const chromeBin = findChrome();
    const exertBin = path.join(REPO_ROOT, "target/release-fast/exert");
    const uiHtmlPath = path.join(REPO_ROOT, "web/node_modules/.cache/exert/bundle/admin.min.html");
    if (!chromeBin) {
      t.skip("No chromium/google-chrome binary found in PATH");
      return;
    }
    if (!fs.existsSync(exertBin)) {
      t.skip("target/release-fast/exert binary not built");
      return;
    }
    if (!fs.existsSync(uiHtmlPath)) {
      t.skip("admin.min.html bundle not packed yet");
      return;
    }

    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "exert-cdp-"));
    const tmpCanon = path.join(tmpDir, ".exert.jsonl");
    const fixtureLines = [
      JSON.stringify({ $schema: "./schemas/exert.v1.json", kind: "meta", root: "." }),
      JSON.stringify({
        kind: "fact",
        id: "cfg_gpyjq",
        default: {
          environment: "staging-verification",
          notes:
            "Long multi-line wrapping fact payload to verify exact 1.25rem block gutter alignment",
        },
        desc: "Environment configuration object that wraps across multiple visual editor rows",
      }),
      JSON.stringify({
        kind: "tool",
        id: "t.echo",
        cmd: ["true", "cfg_gpyjq"],
        desc: "Reads cfg_gpyjq",
      }),
      JSON.stringify({ kind: "gate", id: "g.pass", cmd: ["true", "t.echo"], desc: "Uses t.echo" }),
      JSON.stringify({ kind: "gate", id: "g.fail", cmd: ["false"], desc: "Always fails" }),
      JSON.stringify({
        kind: "edge",
        id: "e.quick",
        from: "dev",
        on: "quick_check",
        to: "checked",
        gates: ["g.pass"],
      }),
      JSON.stringify({
        kind: "edge",
        id: "e.blocked",
        from: "dev",
        on: "blocked_step",
        to: "verified",
        gates: ["g.fail"],
      }),
      JSON.stringify({ kind: "acl", id: "role.admin", allow: ["admin:*", "mcp:*"] }),
      JSON.stringify({
        kind: "actor",
        id: "actor.dev",
        roles: ["role.admin"],
        kdf_env: "EXERT_ADMIN_KDF",
        enabled: false,
      }),
      JSON.stringify({
        kind: "decision",
        id: "adr.test",
        title: "Isolated CDP fixture",
        reason: "Verify unified 2-state solid/dashed pills, LINES summary, Wrap, Graph, FSA, MCP",
        ts: "2026-12-16",
      }),
    ];
    fs.writeFileSync(tmpCanon, `${fixtureLines.join("\n")}\n`);

    const appPort = await getFreePort();
    const cdpPort = await getFreePort();

    /** @type {import("node:child_process").ChildProcess | null} */
    let server = null;
    /** @type {import("node:child_process").ChildProcess | null} */
    let chrome = null;
    /** @type {WebSocket | null} */
    let ws = null;
    /** @type {string[]} */
    const errors = [];

    try {
      let serverOut = "";
      server = spawn(exertBin, ["serve", "--http", "--port", String(appPort), "-f", tmpCanon], {
        cwd: tmpDir,
        env: { ...process.env, EXERT_UI_FILE: uiHtmlPath },
        stdio: ["ignore", "pipe", "pipe"],
      });
      server.stdout?.on("data", (d) => {
        serverOut += String(d);
      });
      server.stderr?.on("data", (d) => {
        serverOut += String(d);
      });

      chrome = spawn(
        chromeBin,
        [
          "--headless=new",
          "--no-sandbox",
          "--disable-gpu",
          `--remote-debugging-port=${cdpPort}`,
          "--force-device-scale-factor=2",
          "--window-size=1366,900",
          "about:blank",
        ],
        { stdio: "ignore" },
      );

      await waitForHttp(`http://127.0.0.1:${appPort}/admin`, 8000, server).catch((err) => {
        throw new Error(
          `${err.message}\nserver exit=${server?.exitCode} output: ${serverOut.trim()}`,
        );
      });
      const listRes = await waitForHttp(`http://127.0.0.1:${cdpPort}/json/list`, 8000, chrome);
      const targets = await listRes.json();
      const page = targets.find((x) => x.type === "page");
      assert.ok(page?.webSocketDebuggerUrl, "Expected CDP page target");

      ws = new WebSocket(page.webSocketDebuggerUrl);
      await new Promise((res, rej) => {
        ws?.addEventListener("open", res, { once: true });
        ws?.addEventListener("error", rej, { once: true });
      });

      let seq = 1;
      const pending = new Map();

      ws.addEventListener("message", (ev) => {
        const msg = JSON.parse(String(ev.data));
        if (msg.id && pending.has(msg.id)) {
          const p = pending.get(msg.id);
          pending.delete(msg.id);
          if (msg.error) p.reject(new Error(msg.error.message));
          else p.resolve(msg.result);
        } else if (msg.method === "Runtime.exceptionThrown") {
          const desc =
            msg.params?.exceptionDetails?.exception?.description ??
            msg.params?.exceptionDetails?.text ??
            "Runtime.exceptionThrown";
          errors.push(desc);
        } else if (msg.method === "Runtime.consoleAPICalled" && msg.params?.type === "error") {
          errors.push(JSON.stringify(msg.params.args));
        }
      });

      const send = (method, params = {}) =>
        new Promise((resolve, reject) => {
          const id = seq++;
          pending.set(id, { resolve, reject });
          ws?.send(JSON.stringify({ id, method, params }));
        });

      const evalExpr = async (expression) => {
        const r = await send("Runtime.evaluate", {
          expression,
          returnByValue: true,
          awaitPromise: true,
        });
        if (r?.exceptionDetails) {
          throw new Error(
            r.exceptionDetails.exception?.description ??
              r.exceptionDetails.text ??
              "Runtime.evaluate failed",
          );
        }
        return r?.result?.value;
      };

      await send("Page.enable");
      await send("Page.bringToFront");
      await send("Runtime.enable");
      await send("Page.navigate", { url: `http://127.0.0.1:${appPort}/admin` });

      await evalExpr(`(async () => {
          for (let i = 0; i < 60; i++) {
            if (
              document.querySelector("[data-ref='searchInput']") &&
              document.querySelectorAll(".row-card").length > 0
            ) {
              return true;
            }
            await new Promise((r) => setTimeout(r, 50));
          }
          throw new Error("Timed out waiting for workbench DOM; body=" + document.body.innerHTML.slice(0, 240));
        })()`);

      // 1. Unified 2-tier pills (0 O/I switches), LINES 7-pill summary filter, single-icon CVD toggle, LCS insert, Wrap, Diff & Revert
      const uiFlow = await evalExpr(`(async () => {
          const tick = (ms = 60) => new Promise((r) => setTimeout(r, ms));
          const kpis = document.querySelectorAll(".kpi-card").length;
          const linesKindPills = document.querySelectorAll(".kpi-card.is-lines .kpi-mini-pill").length;
          const linesHeadVal = document.querySelector(".kpi-card.is-lines [data-ref='headVal']")?.textContent?.trim();
          const elecSwitches = document.querySelectorAll(".elec-switch, .elec-input").length;
          const rowsInitial = document.querySelectorAll(".row-card").length;
          const activeTheme = document.querySelectorAll(".seg-btn.active").length;
          const viewBtnOutsideSearch = !document.querySelector(".search-box [data-ref='viewModeBtn']");
          const titleBefore = document.title;

          // Single-icon CVD toggle pill swaps icon path and border style
          const cvdBtn = document.querySelector("[data-ref='cvdToggle']");
          const cvdPressedBefore = cvdBtn.getAttribute("aria-pressed");
          const cvdPathBefore = cvdBtn.querySelector("svg path")?.getAttribute("d") ?? "";
          cvdBtn.click();
          await tick(40);
          const cvdPressedOn = cvdBtn.getAttribute("aria-pressed");
          const cvdPathOn = cvdBtn.querySelector("svg path")?.getAttribute("d") ?? "";
          const cvdSvgCount = cvdBtn.querySelectorAll("svg").length;
          cvdBtn.click();
          await tick(40);

          // Click gate mini-pill inside LINES card to quick-filter rows, then click again to clear
          const gateMini = document.querySelector(".kpi-mini-pill[data-kind-filter='gate']");
          gateMini.click();
          await tick(40);
          const rowsFilteredGate = document.querySelectorAll(".row-card").length;
          document.querySelector(".kpi-mini-pill[data-kind-filter='gate']").click();
          await tick(40);

          const searchInput = document.querySelector("[data-ref='searchInput']");
          searchInput.focus();
          const kbdFocused = document.querySelector("[data-ref='searchKbd']")?.textContent;
          searchInput.blur();
          const kbdBlurred = document.querySelector("[data-ref='searchKbd']")?.textContent;

          const viewBtn = document.querySelector("[data-ref='viewModeBtn']");
          viewBtn.click();
          await tick();
          const groupTitles = document.querySelectorAll(".group-title").length;
          viewBtn.click();
          await tick();

          // Toggle first toggleable row directly via its unified .row-id-pill[aria-pressed]
          const firstTogglePill = document.querySelector(".row-card .row-id-pill[aria-pressed='true']");
          firstTogglePill.click();
          await tick();
          const pillAfterToggleStyle = getComputedStyle(
            document.querySelector(".row-card[data-line='1'] .row-id-pill"),
          ).borderTopStyle;
          const titleAfterToggle = document.title;
          const statusAfterToggle = document.querySelector("[data-ref='status']")?.textContent?.trim() ?? "";
          const diffBtnVisible = !document.querySelector("[data-ref='diffToggleBtn']").hidden;

          const hairlines = document.querySelectorAll(".hairline-insert");
          hairlines[1].click();
          await tick();
          const dirtyRowDiamonds = Array.from(document.querySelectorAll("[data-ref='rowDirty']"))
            .filter((el) => !el.hidden).length;
          const gutterMarks = document.querySelectorAll(".gutter-mark svg").length;

          document.querySelector("[data-ref='wrapBtn']").click();
          await tick(50);
          await new Promise((r) => requestAnimationFrame(r));
          const isWrap = document.querySelector("[data-ref='editorShell']").classList.contains("is-wrap");
          const wrapPressed = document.querySelector("[data-ref='wrapBtn']").getAttribute("aria-pressed");
          const codeInput = document.querySelector("[data-ref='editor']");
          const codeLayer = document.querySelector("[data-ref='editorHighlight']");
          const widthDelta = Math.abs(codeInput.clientWidth - codeLayer.clientWidth);
          const gRows = Array.from(document.querySelectorAll("[data-ref='editorGutter'] .gutter-row"));
          const cLines = Array.from(document.querySelectorAll("[data-ref='editorHighlight'] .code-line"));
          let maxTopDrift = 0;
          let hasWrappedMultiLine = false;
          for (let i = 0; i < Math.min(gRows.length, cLines.length); i++) {
            const gr = gRows[i].getBoundingClientRect();
            const cr = cLines[i].getBoundingClientRect();
            if (cr.height > 25) hasWrappedMultiLine = true;
            maxTopDrift = Math.max(maxTopDrift, Math.abs(gr.top - cr.top));
          }

          document.querySelector("[data-ref='diffToggleBtn']").click();
          await tick();
          const diffVisible = !document.querySelector("[data-ref='diffHost']").hidden;

          document.querySelector("[data-ref='revertBtn']").click();
          await tick();
          const titleAfterRevert = document.title;
          const diffBtnHiddenAfterRevert = document.querySelector("[data-ref='diffToggleBtn']").hidden;

          return {
            kpis,
            linesKindPills,
            linesHeadVal,
            elecSwitches,
            rowsInitial,
            rowsFilteredGate,
            activeTheme,
            viewBtnOutsideSearch,
            titleBefore,
            cvdPressedBefore,
            cvdPressedOn,
            cvdPathChanged: cvdPathBefore !== cvdPathOn && cvdPathOn.length > 0,
            cvdSvgCount,
            kbdFocused,
            kbdBlurred,
            groupTitles,
            pillAfterToggleStyle,
            titleAfterToggle,
            statusAfterToggle,
            diffBtnVisible,
            dirtyRowDiamonds,
            gutterMarks,
            isWrap,
            wrapPressed,
            widthDelta,
            hasWrappedMultiLine,
            maxTopDrift,
            diffVisible,
            titleAfterRevert,
            diffBtnHiddenAfterRevert,
            hairlineTab: document.querySelector(".hairline-insert")?.getAttribute("tabindex"),
            undoTab: document.querySelector(".undo-btn")?.getAttribute("tabindex"),
          };
        })()`);

      assert.equal(errors.length, 0, `Browser errors:\n${errors.join("\n")}`);
      assert.equal(uiFlow.kpis, 8);
      assert.equal(uiFlow.linesKindPills, 7, "LINES card must render 7 inline kind pills");
      assert.equal(uiFlow.linesHeadVal, "10");
      assert.equal(uiFlow.elecSwitches, 0, "All (O/I) .elec-switch elements must be removed");
      assert.equal(uiFlow.rowsInitial, 10);
      assert.equal(uiFlow.rowsFilteredGate, 2);
      assert.equal(uiFlow.activeTheme, 1);
      assert.equal(uiFlow.viewBtnOutsideSearch, true);
      assert.equal(uiFlow.cvdPressedBefore, "false");
      assert.equal(uiFlow.cvdPressedOn, "true");
      assert.equal(
        uiFlow.cvdPathChanged,
        true,
        "CVD button must swap single icon between 3-dots & contrast",
      );
      assert.equal(uiFlow.cvdSvgCount, 1);
      assert.equal(uiFlow.kbdFocused, "Esc");
      assert.equal(uiFlow.kbdBlurred, "Ctrl K");
      assert.ok(uiFlow.groupTitles >= 6);
      assert.equal(
        uiFlow.pillAfterToggleStyle,
        "dashed",
        "Disabled row pill must switch to dashed border",
      );
      assert.match(uiFlow.titleAfterToggle, /◆ 1$/);
      assert.match(uiFlow.statusAfterToggle, /1 row unsynced/);
      assert.equal(uiFlow.diffBtnVisible, true);
      assert.equal(uiFlow.dirtyRowDiamonds, 2);
      assert.equal(uiFlow.gutterMarks, 2);
      assert.equal(uiFlow.isWrap, true);
      assert.equal(uiFlow.wrapPressed, "true");
      assert.equal(uiFlow.widthDelta, 0);
      assert.equal(uiFlow.hasWrappedMultiLine, true);
      assert.ok(uiFlow.maxTopDrift <= 1.5);
      assert.equal(uiFlow.diffVisible, true);
      assert.equal(uiFlow.titleAfterRevert, uiFlow.titleBefore);
      assert.equal(uiFlow.diffBtnHiddenAfterRevert, true);
      assert.equal(uiFlow.hairlineTab, "-1");
      assert.equal(uiFlow.undoTab, "-1");

      // 2. Integer-px Sugiyama Graph pills, descender-safe lineHeight on cfg_gpyjq, clickable edges, drag & Clear
      const graphFlow = await evalExpr(`(async () => {
          const tick = (ms = 60) => new Promise((r) => setTimeout(r, ms));
          document.querySelector("[data-ref='tabGraph']").click();
          await tick(60);

          const coldPills = document.querySelectorAll(".graph-pill").length;
          document.querySelector(".graph-seed-btn[data-seed='edge:e.quick']")?.click();
          await tick(60);
          const hop1Pills = document.querySelectorAll(".graph-pill").length;
          const gatePill = document.querySelector(".graph-pill[data-key='gate:g.pass']");
          const pillBorderWidth = gatePill ? getComputedStyle(gatePill).borderTopWidth : "";
          const gateHopBadge = gatePill?.querySelector(".graph-pill-hop")?.textContent?.trim() ?? "";

          gatePill?.click();
          await tick(50);
          document.querySelector(".graph-pill[data-key='tool:t.echo']")?.click();
          await tick(50);

          const factPill = document.querySelector(".graph-pill[data-key='fact:cfg_gpyjq']");
          const idSpan = factPill?.querySelector(".graph-pill-id");
          const idStyle = idSpan ? getComputedStyle(idSpan) : null;
          const descenderSafe = idStyle
            ? parseFloat(idStyle.lineHeight) >= parseFloat(idStyle.fontSize) * 1.3 &&
              idStyle.overflowX === "hidden"
            : false;

          const allIntegerCoords = Array.from(document.querySelectorAll(".graph-pill")).every(
            (el) => /^-?\\d+px$/.test(el.style.left) && /^-?\\d+px$/.test(el.style.top),
          );

          const xGate = parseFloat(document.querySelector(".graph-pill[data-key='gate:g.pass']")?.style.left ?? "0");
          const xTool = parseFloat(document.querySelector(".graph-pill[data-key='tool:t.echo']")?.style.left ?? "0");
          const xFact = parseFloat(factPill?.style.left ?? "0");

          const toolEdgeGroup = document.querySelector(".g-edge-group[data-edge-id='tool:t.echo|reads_fact|fact:cfg_gpyjq']");
          toolEdgeGroup?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
          await tick(50);
          const selectedEdges = document.querySelectorAll(".g-edge.is-selected").length;
          const selectedRowAfterEdge = document.querySelector(".row-card.selected")?.getAttribute("data-line");
          const edgeInspect = document.querySelector("[data-ref='graphInspect']")?.textContent?.trim() ?? "";

          const edgePill = document.querySelector(".graph-pill[data-key='edge:e.quick']");
          const leftBefore = edgePill?.style.left ?? "";
          const rect = edgePill.getBoundingClientRect();
          const pInit = {
            bubbles: true,
            cancelable: true,
            composed: true,
            pointerId: 1,
            pointerType: "mouse",
            isPrimary: true,
            button: 0,
          };
          edgePill.dispatchEvent(
            new PointerEvent("pointerdown", {
              ...pInit,
              clientX: rect.left + 16,
              clientY: rect.top + 10,
              buttons: 1,
            }),
          );
          await tick(16);
          edgePill.dispatchEvent(
            new PointerEvent("pointermove", {
              ...pInit,
              clientX: rect.left + 36,
              clientY: rect.top + 24,
              buttons: 1,
            }),
          );
          await tick(16);
          edgePill.dispatchEvent(
            new PointerEvent("pointermove", {
              ...pInit,
              clientX: rect.left + 78,
              clientY: rect.top + 50,
              buttons: 1,
            }),
          );
          for (let f = 0; f < 20 && edgePill.style.left === leftBefore; f++) {
            await tick(16);
          }
          edgePill.dispatchEvent(
            new PointerEvent("pointerup", {
              ...pInit,
              clientX: rect.left + 78,
              clientY: rect.top + 50,
              buttons: 0,
            }),
          );
          await tick(30);
          const leftAfter = edgePill?.style.left ?? "";
          const draggedInteger = /^-?\\d+px$/.test(leftAfter);

          document.querySelector("[data-ref='graphClearBtn']").click();
          await tick(50);
          const clearedPills = document.querySelectorAll(".graph-pill").length;

          return {
            coldPills,
            hop1Pills,
            pillBorderWidth,
            gateHopBadge,
            descenderSafe,
            allIntegerCoords,
            xGate,
            xTool,
            xFact,
            selectedEdges,
            selectedRowAfterEdge,
            edgeInspect,
            leftBefore,
            leftAfter,
            draggedInteger,
            clearedPills,
          };
        })()`);

      assert.equal(graphFlow.coldPills, 0);
      assert.equal(graphFlow.hop1Pills, 4);
      assert.equal(graphFlow.pillBorderWidth, "1.5px");
      assert.equal(graphFlow.gateHopBadge, "+1");
      assert.equal(
        graphFlow.descenderSafe,
        true,
        "Pill label line-height must clear g/p/y/j/q descenders",
      );
      assert.equal(
        graphFlow.allIntegerCoords,
        true,
        "All graph pill left/top coords must be exact integers",
      );
      assert.ok(graphFlow.xGate < graphFlow.xTool && graphFlow.xTool < graphFlow.xFact);
      assert.equal(graphFlow.selectedEdges, 1);
      assert.equal(graphFlow.selectedRowAfterEdge, "2");
      assert.match(graphFlow.edgeInspect, /tool t\.echo → fact cfg_gpyjq/);
      assert.notEqual(graphFlow.leftAfter, graphFlow.leftBefore);
      assert.equal(graphFlow.draggedInteger, true);
      assert.equal(graphFlow.clearedPills, 0);

      // 3. FSA Probe & Step flow with unified dry-run toggle pill
      const fsaFlow = await evalExpr(`(async () => {
          const waitIdle = async () => {
            for (let i = 0; i < 40; i++) {
              await new Promise((r) => setTimeout(r, 60));
              const out = document.querySelector("[data-ref='fsaOut']")?.textContent ?? "";
              if (!out.includes("// waiting") && (out.includes('"data"') || out.includes('"errors"'))) {
                return out;
              }
            }
            return document.querySelector("[data-ref='fsaOut']")?.textContent ?? "";
          };

          document.querySelector("[data-ref='tabFsa']").click();
          await new Promise((r) => setTimeout(r, 50));
          const chips = Array.from(document.querySelectorAll(".fsa-chip"));
          const chipLabels = chips.map((c) => c.textContent?.trim());

          chips[0].click();
          const stateInput = document.querySelector("[data-ref='fsaState']");
          const eventInput = document.querySelector("[data-ref='fsaEvent']");
          const chipPopulatedState = stateInput.value;
          const chipPopulatedEvent = eventInput.value;

          document.querySelector("[data-ref='fsaOut']").textContent = "// waiting";
          eventInput.value = "";
          document.querySelector("[data-ref='probeBtn']").click();
          const probeJson = JSON.parse(await waitIdle());

          document.querySelector("[data-ref='fsaOut']").textContent = "// waiting";
          chips[0].click();
          const dryBtn = document.querySelector("[data-ref='dryRun']");
          if (dryBtn.getAttribute("aria-pressed") !== "true") dryBtn.click();
          await new Promise((r) => setTimeout(r, 20));
          const dryPressed = dryBtn.getAttribute("aria-pressed");
          document.querySelector("[data-ref='stepBtn']").click();
          const stepJson = JSON.parse(await waitIdle());

          return {
            chipLabels,
            chipPopulatedState,
            chipPopulatedEvent,
            dryPressed,
            passable: probeJson?.data?.passable ?? [],
            blockedKeys: Object.keys(probeJson?.data?.blocked ?? {}),
            stepDryRun: stepJson?.data?.dry_run,
          };
        })()`);

      assert.deepEqual(fsaFlow.chipLabels, ["dev · quick_check", "dev · blocked_step"]);
      assert.equal(fsaFlow.chipPopulatedState, "dev");
      assert.equal(fsaFlow.chipPopulatedEvent, "quick_check");
      assert.equal(fsaFlow.dryPressed, "true");
      assert.deepEqual(fsaFlow.passable, [
        { edge: "e.quick", on: "quick_check", priority: 0, to: "checked" },
      ]);
      assert.deepEqual(fsaFlow.blockedKeys, ["e.blocked"]);
      assert.equal(fsaFlow.stepDryRun, true);

      // 4. Agent Simulator (POST /mcp) -> verifies Structured Content shown & Parsed Text Content hidden
      const mcpFlow = await evalExpr(`(async () => {
          document.querySelector("[data-ref='tabSim']").click();
          await new Promise((r) => setTimeout(r, 50));
          const pills = Array.from(document.querySelectorAll(".tool-pill"));
          const checkPill = pills.find((p) => p.textContent?.trim() === "exert_check") ?? pills[0];
          if (checkPill) checkPill.click();
          await new Promise((r) => setTimeout(r, 40));

          const runBtnText = document.querySelector("[data-ref='simRunBtn']")?.textContent?.trim();
          document.querySelector("[data-ref='simRunBtn']").click();
          for (let i = 0; i < 50; i++) {
            await new Promise((r) => setTimeout(r, 60));
            const badge = document.querySelector("[data-ref='simBadge']")?.textContent?.trim();
            if (badge === "ok" || badge === "error") break;
          }

          return {
            toolCount: pills.length,
            runBtnText,
            badge: document.querySelector("[data-ref='simBadge']")?.textContent?.trim(),
            structuredHidden: document.querySelector("[data-ref='simStructuredOut']").hidden,
            parsedHidden: document.querySelector("[data-ref='simParsedOut']").hidden,
            structuredBody: document.querySelector("[data-ref='simStructuredOut']")?.textContent ?? "",
          };
        })()`);

      assert.ok(mcpFlow.toolCount >= 1);
      assert.equal(mcpFlow.runBtnText, "Run");
      assert.equal(mcpFlow.badge, "ok");
      assert.equal(mcpFlow.structuredHidden, false);
      assert.equal(mcpFlow.parsedHidden, true);
      assert.match(mcpFlow.structuredBody, /"data"/);
      assert.equal(errors.length, 0, `Browser errors after full flow:\n${errors.join("\n")}`);
    } finally {
      try {
        ws?.close();
      } catch {
        // ignore close errors
      }
      try {
        chrome?.kill("SIGKILL");
      } catch {
        // ignore kill errors
      }
      try {
        server?.stdout?.destroy();
        server?.stderr?.destroy();
        server?.kill("SIGKILL");
      } catch {
        // ignore kill errors
      }
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });
});
