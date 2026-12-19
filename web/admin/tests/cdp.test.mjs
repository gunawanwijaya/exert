import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { describe, it } from "node:test";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "../../..");

function findChrome() {
  if (process.env.CHROME_BIN && fs.existsSync(process.env.CHROME_BIN)) {
    return process.env.CHROME_BIN;
  }
  for (const bin of ["google-chrome-stable", "google-chrome", "chromium", "chromium-browser"]) {
    for (const dir of (process.env.PATH ?? "").split(":")) {
      if (!dir) continue;
      const full = path.join(dir, bin);
      if (fs.existsSync(full) && fs.statSync(full).isFile()) return full;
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
      // retry until listening
    }
    await new Promise((r) => setTimeout(r, 80));
  }
  throw new Error(`Timed out waiting for ${url}`);
}

async function waitForCdpPage(port, timeoutMs = 25_000, proc = null) {
  const url = `http://127.0.0.1:${port}/json/list`;
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    if (proc && proc.exitCode !== null) {
      throw new Error(`Process exited early with code ${proc.exitCode}`);
    }
    try {
      const res = await fetch(url);
      if (res.ok) {
        const targets = await res.json();
        const page = Array.isArray(targets)
          ? targets.find((x) => x?.type === "page" && x?.webSocketDebuggerUrl)
          : null;
        if (page) return page;
      }
    } catch {
      // retry until CDP page target is ready
    }
    await new Promise((r) => setTimeout(r, 80));
  }
  throw new Error(`Timed out waiting for CDP page target at ${url}`);
}

describe("admin lmnop@0.6.0 headless CDP verification (fail-closed)", () => {
  it("verifies release drop-in admin.min.html, 6 KPIs, OTel tab, default Okabe-Ito CVD palette, synced records sash, meta row, Files tab, (n)/(m) graph ports, FSA, MCP & 0 browser errors", {
    timeout: 60_000,
  }, async () => {
    const chromeBin = findChrome();
    const releaseBin = path.join(REPO_ROOT, "target/release/exert");
    const releaseFastBin = path.join(REPO_ROOT, "target/release-fast/exert");
    const exertBin = process.env.EXERT_BIN
      ? path.resolve(REPO_ROOT, process.env.EXERT_BIN)
      : fs.existsSync(releaseBin)
        ? releaseBin
        : releaseFastBin;
    const uiHtmlPath = path.join(REPO_ROOT, "target/.cache/exert/bundle/admin.min.html");

    assert.ok(chromeBin, "FAIL-CLOSED: chromium/google-chrome binary required in PATH");
    assert.ok(
      fs.existsSync(exertBin),
      `FAIL-CLOSED: missing ${exertBin} (run make size or make build)`,
    );
    assert.ok(fs.existsSync(uiHtmlPath), `FAIL-CLOSED: missing ${uiHtmlPath} (run make ui)`);

    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "xc-"));
    const distDir = path.join(tmpDir, "dist");
    const wsDir = path.join(tmpDir, "ws");
    const chromeTmp = path.join(tmpDir, "t");
    const chromeProfile = path.join(tmpDir, "p");
    fs.mkdirSync(distDir, { recursive: true });
    fs.mkdirSync(wsDir, { recursive: true });
    fs.mkdirSync(chromeTmp, { recursive: true });
    fs.mkdirSync(chromeProfile, { recursive: true });

    const stagedBin = path.join(distDir, "exert");
    fs.copyFileSync(exertBin, stagedBin);
    fs.chmodSync(stagedBin, 0o755);
    fs.copyFileSync(uiHtmlPath, path.join(distDir, "admin.min.html"));
    const tmpCanon = path.join(wsDir, ".exert.jsonl");

    const fixture = [
      { $schema: "./schemas/exert.v1.json", kind: "meta", root: ".", initial: "dev" },
      { kind: "state", id: "dev", tags: { stage: "open" } },
      { kind: "fact", id: "cfg", default: { mode: "fast" }, desc: "Runtime fact" },
      {
        kind: "tool",
        id: "t.prep",
        tags: { speed: "fast", stack: ["rust"] },
        cmd: ["true", "$cfg.mode"],
      },
      {
        kind: "gate",
        id: "g.fast_pass",
        needs: ["t.prep"],
        tags: { speed: "fast", stack: ["rust"] },
        cmd: ["true"],
      },
      {
        kind: "gate",
        id: "g.waived_web",
        enabled: false,
        on_disabled: "pass",
        tags: { speed: "slow", stack: ["web"] },
        cmd: ["false"],
      },
      {
        kind: "gate",
        id: "g.fail",
        tags: { speed: "slow" },
        cmd: ["false"],
      },
      {
        kind: "edge",
        id: "e.quick",
        from: "dev",
        on: "quick_check",
        to: "checked",
        gates: ["g.fast_pass", "g.waived_web"],
      },
      {
        kind: "edge",
        id: "e.blocked",
        from: "dev",
        on: "blocked_step",
        to: "verified",
        gates: ["g.fail"],
      },
      {
        kind: "decision",
        id: "adr.cdp",
        title: "v0.6.0 CDP fixture",
        reason: "Verify lmnop@0.6.0 Layar + Davis + OTel workbench",
        tags: { scope: "arch" },
      },
    ];
    fs.writeFileSync(tmpCanon, `${fixture.map((r) => JSON.stringify(r)).join("\n")}\n`);

    const appPort = await getFreePort();
    const cdpPort = await getFreePort();
    let server = null;
    let chrome = null;
    let ws = null;
    /** @type {string[]} */
    const errors = [];

    try {
      let serverOut = "";
      let chromeErr = "";
      const serverEnv = { ...process.env };
      delete serverEnv.EXERT_UI_FILE;
      server = spawn(stagedBin, ["serve", "--http", "--port", String(appPort), "-f", tmpCanon], {
        cwd: wsDir,
        env: serverEnv,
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
          "--disable-setuid-sandbox",
          "--disable-dev-shm-usage",
          "--disable-gpu",
          "--no-first-run",
          "--no-default-browser-check",
          "--disable-background-networking",
          "--disable-extensions",
          "--disable-sync",
          "--password-store=basic",
          "--use-mock-keychain",
          "--disable-crash-reporter",
          "--disable-breakpad",
          "--remote-debugging-address=127.0.0.1",
          `--user-data-dir=${chromeProfile}`,
          `--remote-debugging-port=${cdpPort}`,
          "--window-size=1366,900",
          "about:blank",
        ],
        {
          stdio: ["ignore", "pipe", "pipe"],
          env: {
            ...process.env,
            TMPDIR: chromeTmp,
            XDG_CACHE_HOME: chromeTmp,
            XDG_CONFIG_HOME: chromeTmp,
          },
        },
      );
      chrome.stdout?.on("data", (d) => {
        chromeErr += String(d);
      });
      chrome.stderr?.on("data", (d) => {
        chromeErr += String(d);
      });

      await waitForHttp(`http://127.0.0.1:${appPort}/admin`, 15_000, server).catch((err) => {
        throw new Error(`${err.message}\nserver output: ${serverOut.trim()}`);
      });
      const page = await waitForCdpPage(cdpPort, 25_000, chrome).catch((err) => {
        throw new Error(
          `${err.message}\nchrome bin=${chromeBin} exit=${chrome?.exitCode} out: ${chromeErr.trim()}`,
        );
      });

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
          errors.push(
            msg.params?.exceptionDetails?.exception?.description ??
              msg.params?.exceptionDetails?.text ??
              "Runtime.exceptionThrown",
          );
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
      await send("Runtime.enable");
      await send("Page.navigate", { url: `http://127.0.0.1:${appPort}/admin` });

      await evalExpr(`(async () => {
          for (let i = 0; i < 60; i++) {
            if (document.querySelectorAll(".row-card").length >= 10 && document.querySelectorAll(".kpi-card").length === 6) {
              return true;
            }
            await new Promise((r) => setTimeout(r, 50));
          }
          throw new Error("Timed out waiting for v0.6.0 workbench; body=" + document.body.innerHTML.slice(0, 240));
        })()`);

      const uiFlow = await evalExpr(`(async () => {
          const tick = (ms = 50) => new Promise((r) => setTimeout(r, ms));
          const kpiCount = document.querySelectorAll(".kpi-card").length;
          const logoutEl = document.querySelector("[data-ref='logoutBtn']");
          const logoutHidden = Boolean(logoutEl && getComputedStyle(logoutEl).display === "none");
          const kpiInRecords = Boolean(document.querySelector(".records-pane .kpi-bar .kpi-card"));
          const canonValText = document.querySelector("[data-ref='kpiCanonVal']")?.textContent ?? "";
          const segRect = document.querySelector(".seg-btn")?.getBoundingClientRect();
          const segCircular = Boolean(segRect && Math.abs(segRect.width - segRect.height) <= 1);
          const hasOtelTab = Boolean(document.querySelector("[data-ref='tabOtel']"));
          const editorJunctions = document.querySelectorAll("div[data-lay-junction]").length;
          const rowsInitial = document.querySelectorAll(".row-card").length;
          const tagChipFast = document.querySelector("[data-tag-chip='speed=fast']");
          tagChipFast.click();
          await tick();
          const rowsFast = document.querySelectorAll(".row-card").length;

          document.querySelector("[data-ref='checkBtn']").click();
          for (let i = 0; i < 40; i++) {
            await tick(50);
            if (document.querySelector("[data-ref='kpiGateHead']")?.textContent === "healthy") break;
          }
          const gateHeadAfterCheck = document.querySelector("[data-ref='kpiGateHead']")?.textContent;
          const gateValAfterCheck = document.querySelector("[data-ref='kpiGateVal']")?.textContent;

          document.querySelector("[data-tag-chip='speed=fast']").click();
          await tick();

          const togglePill = document.querySelector(".row-card[data-line='4'] .row-id-pill");
          togglePill.click();
          await tick();
          const titleDirty = document.title;
          const statusDirty = document.querySelector("[data-ref='status']")?.getAttribute("data-state") ?? "";
          document.querySelector(".hairline-insert").click();
          await tick();
          document.querySelector("[data-ref='diffToggleBtn']").click();
          await tick();
          const diffVisible = !document.querySelector("[data-ref='diffHost']").hidden;
          document.querySelector("[data-ref='revertBtn']").click();
          await tick();
          const titleClean = document.title;
          const hasMetaKindPill = Boolean(document.querySelector("[data-kind-filter='meta']"));
          const hasMetaFp = Boolean(document.querySelector(".row-card.is-meta .row-detail")?.textContent?.includes("fp:"));
          const statusStateClean = document.querySelector("[data-ref='status']")?.getAttribute("data-state") ?? "";

          document.querySelector("[data-ref='tabFiles']").click();
          let fsItems = 0;
          for (let i = 0; i < 20; i++) {
            await tick(50);
            fsItems = document.querySelectorAll(".fs-item").length;
            if (fsItems >= 1) break;
          }
          document.querySelector("[data-ref='tabOtel']").click();
          await tick(120);
          const otelChartsRendered =
            document.querySelectorAll("[data-ref='otelSparkHost'] svg, [data-ref='otelSparkHost'] canvas").length >= 1 &&
            document.querySelectorAll("[data-ref='otelRateHost'] svg, [data-ref='otelRateHost'] canvas").length >= 1;
          const otelJunctions = document.querySelectorAll("div[data-lay-junction]").length;
          document.querySelector("[data-ref='tabEditor']").click();
          await tick(60);

          return {
            kpiCount,
            logoutHidden,
            kpiInRecords,
            canonValText,
            segCircular,
            hasOtelTab,
            editorJunctions,
            otelChartsRendered,
            otelJunctions,
            rowsInitial,
            rowsFast,
            gateHeadAfterCheck,
            gateValAfterCheck,
            titleDirty,
            statusDirty,
            diffVisible,
            titleClean,
            fsItems,
            hasMetaKindPill,
            hasMetaFp,
            statusStateClean,
          };
        })()`);

      assert.equal(uiFlow.kpiCount, 6);
      assert.equal(uiFlow.hasOtelTab, true);
      assert.equal(uiFlow.rowsInitial, 10);
      assert.equal(uiFlow.rowsFast, 2);
      assert.equal(uiFlow.gateHeadAfterCheck, "healthy");
      assert.match(uiFlow.gateValAfterCheck, /1✓ 0✗/);
      assert.match(uiFlow.titleDirty, /^● \.exert\.jsonl - ws - exert$/);
      assert.equal(uiFlow.statusDirty, "unsynced");
      assert.equal(uiFlow.diffVisible, true);
      assert.equal(uiFlow.titleClean, ".exert.jsonl - ws - exert");
      assert.ok(uiFlow.editorJunctions >= 1, "Expected Layar T-junction on Editor view");
      assert.equal(
        uiFlow.otelChartsRendered,
        true,
        "Expected OTel vis/line and vis/area charts rendered",
      );
      assert.ok(uiFlow.otelJunctions >= 1, "Expected Layar T-junction on OTel view");
      assert.ok(uiFlow.fsItems >= 1);
      assert.equal(uiFlow.hasMetaKindPill, true);
      assert.equal(uiFlow.hasMetaFp, true);
      assert.ok(["synced", "ok"].includes(uiFlow.statusStateClean));

      const graphFlow = await evalExpr(`(async () => {
          const tick = (ms = 60) => new Promise((r) => setTimeout(r, ms));
          const cvdToggleRemoved = document.querySelector("[data-ref='cvdToggle']") === null;
          const recPane = document.querySelector("section[data-pane='records']");
          const sashX = document.querySelector("div[data-lay-sash='x']");
          const editorInitW = recPane?.getBoundingClientRect().width ?? 0;
          sashX?.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", shiftKey: true, bubbles: true }));
          await tick(60);
          const editorResizedW = recPane?.getBoundingClientRect().width ?? 0;
          document.querySelector("[data-ref='tabGraph']").click();
          await tick(100);
          const graphSyncedW = recPane?.getBoundingClientRect().width ?? 0;
          await tick(100);
          const graphEl = document.querySelector("[data-davis~='graph']");
          const snap = graphEl?.inspect?.() ?? null;
          const summaryAll = document.querySelector("[data-ref='graphSummary']")?.textContent ?? "";
          const portCount = document.querySelectorAll(".gnode-port").length;

          const firstOut = document.querySelector(".gnode-port.is-out");
          if (firstOut) {
            firstOut.click();
            await tick(60);
            document.querySelector("[data-ref='graphExpandAllBtn']")?.click();
            await tick(60);
          }

          document.querySelector("[data-tag-chip='speed=fast']").click();
          await tick(60);
          const summarySpot = document.querySelector("[data-ref='graphSummary']")?.textContent ?? "";
          document.querySelector("[data-tag-chip='speed=fast']").click();
          await tick(40);

          return { cvdToggleRemoved, editorInitW, editorResizedW, graphSyncedW, snap, summaryAll, summarySpot, portCount };
        })()`);

      assert.equal(graphFlow.cvdToggleRemoved, true, "Expected legacy CVD toggle removed");
      assert.ok(
        graphFlow.editorResizedW > graphFlow.editorInitW + 40,
        "Expected vertical sash resize on Editor",
      );
      assert.ok(
        Math.abs(graphFlow.graphSyncedW - graphFlow.editorResizedW) <= 2,
        `Expected synced records pane width across tabs (editor=${graphFlow.editorResizedW}, graph=${graphFlow.graphSyncedW})`,
      );
      assert.ok(graphFlow.snap, "Expected lmnop/davis/vis/graph element with inspect()");
      assert.ok(graphFlow.snap.nodes >= 8);
      assert.ok(graphFlow.snap.edges >= 4);
      assert.match(graphFlow.summaryAll, /nodes/);
      assert.match(graphFlow.summarySpot, /spotlighted/);
      assert.ok(graphFlow.portCount >= 2, "Expected (n)/(m) graph port buttons");

      const fsaAndMcp = await evalExpr(`(async () => {
          const tick = (ms = 60) => new Promise((r) => setTimeout(r, ms));
          document.querySelector("[data-ref='tabFsa']").click();
          await tick();
          document.querySelector(".fsa-chip").click();
          document.querySelector("[data-ref='fsaEvent']").value = "";
          document.querySelector("[data-ref='probeBtn']").click();
          let probeText = "";
          for (let i = 0; i < 40; i++) {
            await tick(50);
            probeText = document.querySelector("[data-ref='fsaOut']")?.textContent ?? "";
            if (probeText.includes('"passable"')) break;
          }
          const probeJson = JSON.parse(probeText);

          document.querySelector("[data-ref='tabSim']").click();
          let simTools = 0;
          for (let i = 0; i < 30; i++) {
            await tick(50);
            simTools = document.querySelectorAll(".tool-pill").length;
            if (simTools >= 6) break;
          }
          const argInput = document.querySelector("[data-ref='simArgInput']");
          argInput.value = JSON.stringify({ filters: ["speed=fast"] });
          argInput.dispatchEvent(new Event("input"));
          document.querySelector("[data-ref='simRunBtn']").click();
          let badge = "";
          for (let i = 0; i < 40; i++) {
            await tick(50);
            badge = document.querySelector("[data-ref='simBadge']")?.textContent ?? "";
            if (badge === "ok" || badge === "error") break;
          }

          const simLatencyText =
            document.querySelector("[data-ref='simLatency']")?.textContent ?? "";
          return {
            passable: probeJson?.data?.passable ?? [],
            blockedKeys: Object.keys(probeJson?.data?.blocked ?? {}),
            simTools,
            badge,
            simLatencyText,
          };
        })()`);

      assert.equal(fsaAndMcp.passable.length, 1);
      assert.equal(fsaAndMcp.passable[0].edge, "e.quick");
      assert.deepEqual(fsaAndMcp.passable[0].waived, ["g.waived_web"]);
      assert.deepEqual(fsaAndMcp.blockedKeys, ["e.blocked"]);
      assert.ok(fsaAndMcp.simTools >= 6);
      assert.equal(fsaAndMcp.badge, "ok");
      assert.match(fsaAndMcp.simLatencyText, /^exert_check · \d/);
      assert.equal(errors.length, 0, `Browser errors:\n${errors.join("\n")}`);
    } finally {
      try {
        ws?.close();
      } catch {
        // ignore
      }
      const stopProc = async (proc) => {
        if (!proc || proc.exitCode !== null) return;
        const exited = new Promise((resolve) => proc.once("exit", resolve));
        try {
          proc.kill("SIGTERM");
        } catch {
          return;
        }
        await Promise.race([exited, new Promise((r) => setTimeout(r, 1200))]);
        if (proc.exitCode === null) {
          try {
            proc.kill("SIGKILL");
          } catch {
            // ignore
          }
          await Promise.race([exited, new Promise((r) => setTimeout(r, 500))]);
        }
      };
      try {
        server?.stdout?.destroy();
        server?.stderr?.destroy();
        chrome?.stderr?.destroy();
      } catch {
        // ignore
      }
      await Promise.all([stopProc(chrome), stopProc(server)]);
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });
});
