import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { describe, it } from "node:test";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "../..");
const BUNDLE_ROOT = path.join(REPO_ROOT, "target/.cache/exert/bundle");

function findChrome() {
  if (process.env.CHROME_BIN && fs.existsSync(process.env.CHROME_BIN))
    return process.env.CHROME_BIN;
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

async function waitForCdpPage(port, timeoutMs = 25_000, proc = null) {
  const url = `http://127.0.0.1:${port}/json/list`;
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    if (proc && proc.exitCode !== null) throw new Error(`Chrome exited early (${proc.exitCode})`);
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
      // wait for debugger socket
    }
    await new Promise((r) => setTimeout(r, 80));
  }
  throw new Error(`Timed out waiting for CDP target at ${url}`);
}

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".jsonl": "application/x-ndjson; charset=utf-8",
  ".wasm": "application/wasm",
};

describe("examples/crm pure exert.wasm headless CDP verification (fail-closed)", () => {
  it("verifies favicon, Tech ? popover + JSONL jump, Business Coach + SHA diff, localStorage reload, Reset All & 0 browser errors", {
    timeout: 60_000,
  }, async () => {
    const chromeBin = findChrome();
    assert.ok(chromeBin, "FAIL-CLOSED: chromium/google-chrome binary required in PATH");
    assert.ok(
      fs.existsSync(path.join(BUNDLE_ROOT, "exert.wasm")),
      "Missing exert.wasm (run make size)",
    );
    assert.ok(
      fs.existsSync(path.join(BUNDLE_ROOT, "examples/crm/index.html")),
      "Missing crm/index.html (run make ui)",
    );

    const server = http.createServer((req, res) => {
      const reqPath = (req.url ?? "/").split("?")[0];
      const rel = reqPath.endsWith("/") ? `${reqPath}index.html` : reqPath;
      const full = path.resolve(BUNDLE_ROOT, `.${rel}`);
      if (!full.startsWith(BUNDLE_ROOT) || !fs.existsSync(full) || !fs.statSync(full).isFile()) {
        res.writeHead(404);
        res.end("Not Found");
        return;
      }
      res.writeHead(200, {
        "Content-Type": MIME[path.extname(full)] ?? "application/octet-stream",
      });
      fs.createReadStream(full).pipe(res);
    });

    await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
    const addr = server.address();
    const httpPort = typeof addr === "object" && addr ? addr.port : 0;
    const cdpPort = await getFreePort();

    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "xc-crm-"));
    const chromeTmp = path.join(tmpDir, "t");
    const chromeProfile = path.join(tmpDir, "p");
    fs.mkdirSync(chromeTmp, { recursive: true });
    fs.mkdirSync(chromeProfile, { recursive: true });

    let chrome = null;
    let ws = null;
    const errors = [];

    try {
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

      const page = await waitForCdpPage(cdpPort, 25_000, chrome);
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
          errors.push(msg.params?.exceptionDetails?.text ?? "Runtime.exceptionThrown");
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
            r.exceptionDetails.exception?.description ?? r.exceptionDetails.text ?? "eval failed",
          );
        }
        return r?.result?.value;
      };

      const waitBoot = () =>
        evalExpr(`(async () => {
          for (let i = 0; i < 80; i++) {
            const meta = document.querySelector("[data-ref='wasmMeta']")?.textContent ?? "";
            const nodes = document.querySelectorAll(".crm-gnode").length;
            if (meta.includes("ABI v2") && nodes >= 5) return true;
            await new Promise((r) => setTimeout(r, 50));
          }
          throw new Error("Timed out waiting for CRM WASM boot");
        })()`);

      await send("Page.enable");
      await send("Runtime.enable");
      await send("Page.navigate", { url: `http://127.0.0.1:${httpPort}/examples/crm/` });
      await waitBoot();

      const part1 = await evalExpr(`(async () => {
        const tick = (ms = 50) => new Promise((r) => setTimeout(r, ms));
        const hasFavicon = Boolean(document.querySelector("link[rel='icon'][href^='data:image/svg+xml']"));
        const title = document.title;
        const graphDirDefault = document.querySelector("[data-ref='graphDirBtn']")?.textContent;
        const flatResumes = document.querySelectorAll(".trace-row[data-trace-op='OP_RESUME']").length;
        const groupedTraces = document.querySelectorAll(".trace-row").length;

        document.querySelector("[data-tech-id='fact:discount_pct']").click();
        await tick();
        const popVisible = !document.querySelector("[data-ref='techPopover']").hidden;
        const popText = document.querySelector("[data-ref='techPopover']").textContent ?? "";
        document.querySelector("[data-ref='techJumpBtn']").click();
        await tick();
        const highlightedLines = document.querySelectorAll(".canon-line.is-highlight").length;
        const synTokens = document.querySelectorAll(".canon-code .syn-key").length;
        const scroller = document.querySelector("[data-ref='inspectorScroll']");
        const canonScrollable = Boolean(scroller && scroller.scrollHeight > scroller.clientHeight);

        document.querySelector("[data-ref='coachToggleBtn']").click();
        await tick();
        document.querySelector("[data-scenario-id='enterprise_discount']").click();
        await tick(60);
        const coachBlockedText = document.querySelector("[data-ref='coachStatus']")?.textContent ?? "";
        document.querySelector("[data-overlay-id='exec-waiver']").click();
        await tick(60);
        const shaBoxText = document.querySelector("[data-ref='coachShaBox']")?.textContent ?? "";

        return { hasFavicon, title, graphDirDefault, flatResumes, groupedTraces, popVisible, popText, highlightedLines, synTokens, canonScrollable, coachBlockedText, shaBoxText };
      })()`);

      assert.equal(part1.hasFavicon, true);
      assert.equal(part1.title, "Exert · CRM Deal-Desk");
      assert.equal(part1.graphDirDefault, "TB");
      assert.equal(part1.flatResumes, 0);
      assert.ok(part1.groupedTraces >= 3);
      assert.equal(part1.popVisible, true);
      assert.match(part1.popText, /base\.jsonl:/);
      assert.equal(part1.highlightedLines, 1);
      assert.ok(part1.synTokens >= 20, "Expected JSONL syntax highlight tokens");
      assert.equal(part1.canonScrollable, true, "Active JSONL must be scrollable");
      assert.match(part1.coachBlockedText, /did not pass the gates/);
      assert.match(part1.shaBoxText, /Canon SHA changed:/);

      await send("Page.reload", {});
      await new Promise((r) => setTimeout(r, 250));
      await waitBoot();

      const part2 = await evalExpr(`(async () => {
        const tick = (ms = 50) => new Promise((r) => setTimeout(r, ms));
        const restoredDiscount = document.querySelector("[data-ref='factDiscount']")?.value;
        const restoredWaiver = document.querySelector("[data-overlay-id='exec-waiver']")?.getAttribute("aria-pressed");
        const restoredCoachOpen = !document.querySelector("[data-ref='coachCard']")?.hidden;

        document.querySelector("[data-ref='resetBtn']").click();
        await tick(60);
        const resetDiscount = document.querySelector("[data-ref='factDiscount']")?.value;
        const resetWaiver = document.querySelector("[data-overlay-id='exec-waiver']")?.getAttribute("aria-pressed");

        document.querySelector("[data-overlay-id='bad-kind-override']").click();
        await tick(60);
        const badBanner = document.querySelector("[data-ref='loadErrorBanner']")?.textContent ?? "";
        document.querySelector("[data-overlay-id='bad-kind-override']").click();
        await tick(60);
        document.querySelector("[data-ref='runAiSdrBtn']").click();
        await tick(60);
        const stateAfterAi = document.querySelector("[data-ref='currentState']")?.textContent;

        return { restoredDiscount, restoredWaiver, restoredCoachOpen, resetDiscount, resetWaiver, badBanner, stateAfterAi };
      })()`);

      assert.equal(part2.restoredDiscount, "35");
      assert.equal(part2.restoredWaiver, "true");
      assert.equal(part2.restoredCoachOpen, true);
      assert.equal(part2.resetDiscount, "15");
      assert.equal(part2.resetWaiver, "false");
      assert.match(part2.badBanner, /E_OVERLAY_KIND/);
      assert.equal(part2.stateAfterAi, "legal_review");
      assert.deepEqual(errors, [], `Unexpected browser errors: ${errors.join("; ")}`);
    } finally {
      ws?.close();
      chrome?.kill("SIGKILL");
      server.close();
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });
});
