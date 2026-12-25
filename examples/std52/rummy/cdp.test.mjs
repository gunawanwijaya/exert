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
const REPO_ROOT = path.resolve(__dirname, "../../..");
const BUNDLE_ROOT = path.join(REPO_ROOT, "target/.cache/exert/bundle");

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

describe("examples/std52/rummy Top-Down 4P + Remi Indonesia + Stack Dig + FoW + Mobile CDP (fail-closed)", () => {
  it("verifies 4P compass summaries, Race to 500, Ace High Only gate, Stack Dig SHA, Deck customizer, Engine graph, SHA-256 settle & 390x844 mobile", {
    timeout: 60_000,
  }, async () => {
    const chromeBin = findChrome();
    assert.ok(chromeBin, "FAIL-CLOSED: chromium/google-chrome binary required in PATH");
    assert.ok(fs.existsSync(path.join(BUNDLE_ROOT, "exert.wasm")), "Missing exert.wasm");
    assert.ok(
      fs.existsSync(path.join(BUNDLE_ROOT, "examples/std52/rummy/index.html")),
      "Missing rummy/index.html",
    );
    assert.ok(
      fs.existsSync(path.join(BUNDLE_ROOT, "examples/std52/rummy/dealer.worker.js")),
      "Missing rummy/dealer.worker.js",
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
      const ext = path.extname(full);
      res.writeHead(200, { "Content-Type": MIME[ext] ?? "application/octet-stream" });
      fs.createReadStream(full).pipe(res);
    });

    const httpPort = await getFreePort();
    await new Promise((resolve) => server.listen(httpPort, "127.0.0.1", resolve));

    const cdpPort = await getFreePort();
    const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), "exert-rummy-cdp-"));
    const chrome = spawn(
      chromeBin,
      [
        "--headless=new",
        `--remote-debugging-port=${cdpPort}`,
        `--user-data-dir=${userDataDir}`,
        "--window-size=1280,840",
        "--no-sandbox",
        "--disable-gpu",
        "about:blank",
      ],
      { stdio: "ignore" },
    );

    /** @type {WebSocket | null} */
    let ws = null;
    try {
      const page = await waitForCdpPage(cdpPort, 25_000, chrome);
      ws = new WebSocket(page.webSocketDebuggerUrl);
      await new Promise((resolve, reject) => {
        ws.addEventListener("open", resolve, { once: true });
        ws.addEventListener("error", reject, { once: true });
      });

      let msgId = 1;
      /** @type {Map<number, { resolve: (v: any) => void, reject: (e: Error) => void }>} */
      const inflight = new Map();
      /** @type {string[]} */
      const errors = [];

      ws.addEventListener("message", (ev) => {
        const d = JSON.parse(String(ev.data));
        if (d.id && inflight.has(d.id)) {
          const p = inflight.get(d.id);
          inflight.delete(d.id);
          if (d.error) p.reject(new Error(d.error.message ?? JSON.stringify(d.error)));
          else p.resolve(d.result);
          return;
        }
        if (d.method === "Runtime.exceptionThrown") {
          errors.push(`exception: ${JSON.stringify(d.params)}`);
        } else if (d.method === "Log.entryAdded" && d.params?.entry?.level === "error") {
          errors.push(`log: ${d.params.entry.text}`);
        } else if (d.method === "Runtime.consoleAPICalled" && d.params?.type === "error") {
          errors.push(`console: ${JSON.stringify(d.params.args)}`);
        }
      });

      const cdp = (method, params = {}) =>
        new Promise((resolve, reject) => {
          const id = msgId;
          msgId += 1;
          inflight.set(id, { resolve, reject });
          ws.send(JSON.stringify({ id, method, params }));
        });

      const evalJs = async (expr) => {
        const res = await cdp("Runtime.evaluate", {
          expression: `(async () => { ${expr} })()`,
          awaitPromise: true,
          returnByValue: true,
        });
        if (res.exceptionDetails) {
          throw new Error(`Eval threw: ${JSON.stringify(res.exceptionDetails)}`);
        }
        return res.result?.value;
      };

      await cdp("Page.enable");
      await cdp("Runtime.enable");
      await cdp("Log.enable");
      await cdp("Emulation.setDeviceMetricsOverride", {
        width: 1280,
        height: 840,
        deviceScaleFactor: 1,
        mobile: false,
      });

      await cdp("Page.navigate", {
        url: `http://127.0.0.1:${httpPort}/examples/std52/rummy/`,
      });

      // Wait for worker boot + Deal Round button
      const bootOk = await evalJs(`
          const deadline = Date.now() + 15000;
          while (Date.now() < deadline) {
            const btn = document.querySelector("[data-action='deal']");
            if (btn && !btn.disabled) return true;
            await new Promise((r) => setTimeout(r, 60));
          }
          return false;
        `);
      if (!bootOk) {
        const domText = await evalJs("return document.body?.innerText?.slice(0, 400) ?? '';");
        assert.equal(
          bootOk,
          true,
          `Rummy app did not finish booting (errors=${JSON.stringify(errors)}, dom=${JSON.stringify(domText)})`,
        );
      }

      // 1. Verify 4P default, 3 opponent summary tiles (no hidden card backs), Race to 500 (4 rows)
      const initState = await evalJs(`
          document.querySelector("[data-ref='feltRulesBtn']").click();
          await new Promise((r) => setTimeout(r, 40));
          const rulesOpenedByFeltPill =
            !document.querySelector("[data-ref='headerMenu']")?.hidden &&
            Boolean(document.querySelector("[data-ref='rulesDetails']")?.open);
          return {
            rulesOpenedByFeltPill,
            oppPods: document.querySelectorAll(".opp-pod").length,
            oppHiddenCards: document.querySelectorAll(".opp-pod .bj-card").length,
            raceRows: document.querySelectorAll("[data-ref='raceLeaderboard'] .race-row").length,
            remiActive: document.querySelector("[data-preset='remi']")?.classList.contains("is-active"),
            digStrictActive: document.querySelector("[data-dig-mode='strict']")?.classList.contains("is-active"),
            shaInitial: document.querySelector("[data-ref='metaChip']")?.textContent ?? "",
            noFowUiText: !document.body.innerText.includes("FoW"),
          };
        `);
      assert.equal(
        initState.rulesOpenedByFeltPill,
        true,
        "Center-felt rules pill must open ☰ Menu -> House Rules",
      );
      assert.equal(initState.oppPods, 3, "4P default should show 3 opponent summary tiles");
      assert.equal(initState.oppHiddenCards, 0, "Opponent tiles must not render hidden card rows");
      assert.equal(initState.raceRows, 4, "Race to 500 must show 4 seats");
      assert.equal(initState.remiActive, true, "Remi Indonesia should be default preset");
      assert.equal(initState.digStrictActive, true, "Stack Dig should default to Strict");
      assert.equal(initState.noFowUiText, true, "Play UI must not display FoW pills or labels");

      // 2. Toggle Dig Off inside ☰ Menu -> House Rules -> verify compiled SHA changes, then close menu
      const shaOff = await evalJs(`
          document.querySelector("[data-dig-mode='off']").click();
          await new Promise((r) => setTimeout(r, 140));
          const nextSha = document.querySelector("[data-ref='metaChip']")?.textContent ?? "";
          document.querySelector("[data-ref='menuBtn']").click();
          await new Promise((r) => setTimeout(r, 40));
          return nextSha;
        `);
      assert.notEqual(
        shaOff,
        initState.shaInitial,
        "Toggling Stack Dig must change compiled House Canon SHA",
      );

      // 3. Load deterministic Ace High Only scenario -> verify A-2-3 blocked (E_ACE_LOW_FORBIDDEN) and Q-K-A melds
      const aceCheck = await evalJs(`
          document.querySelector("[data-ref='menuBtn']").click();
          await new Promise((r) => setTimeout(r, 40));
          document.querySelector("[data-ref='scenariosBtn']").click();
          await new Promise((r) => setTimeout(r, 60));
          document.querySelector("[data-scenario='ace_high_block']").click();
          const wait = async (fn) => {
            const t = Date.now() + 6000;
            while (Date.now() < t) {
              if (fn()) return true;
              await new Promise((r) => setTimeout(r, 40));
            }
            return false;
          };
          await wait(() => document.querySelectorAll("[data-hand-card]").length === 7);
          const svgFronts = [...document.querySelectorAll(".card-front[data-tier]")];
          const svgCardsOk =
            Boolean(document.getElementById("std52-sprite")) &&
            svgFronts.length >= 7 &&
            svgFronts.every(
              (f) =>
                f.querySelectorAll(".cf-idx svg use").length === 4 &&
                Boolean(f.querySelector(".cf-hero-rank use")) &&
                Boolean(f.querySelector(".cf-split-rank use")),
            );
          const proofSealed = document.querySelector("[data-ref='proofBtn']")?.textContent ?? "";
          const oppRevealCount = document.querySelectorAll("[data-ref='oppReveal']").length;

          // Draw from stock
          document.querySelector("[data-action='draw_stock']").click();
          await wait(() => document.querySelectorAll("[data-hand-card]").length === 8);

          // Select AS, 2S, 3S -> must be blocked by E_ACE_LOW_FORBIDDEN
          for (const c of ["AS", "2S", "3S"]) {
            document.querySelector("[data-hand-card='" + c + "']").click();
            await new Promise((r) => setTimeout(r, 45));
          }
          await wait(() => document.querySelector("[data-ref='coachBox']")?.dataset.errCode === "E_ACE_LOW_FORBIDDEN");
          const lowBlocked = document.querySelector("[data-action='meld']").disabled;
          const coachErr = document.querySelector("[data-ref='coachBox']")?.dataset.errCode ?? "";
          const coachHasRawCode = /\bE_[A-Z0-9_]+\b/.test(document.querySelector("[data-ref='coachBox']")?.textContent ?? "");

          // Clear and select QS, KS, AS -> must pass and grant Seri ✓
          document.querySelector("[data-action='clear_sel']").click();
          await new Promise((r) => setTimeout(r, 60));
          for (const c of ["QS", "KS", "AS"]) {
            document.querySelector("[data-hand-card='" + c + "']").click();
            await new Promise((r) => setTimeout(r, 45));
          }
          await wait(() => !document.querySelector("[data-action='meld']").disabled);
          document.querySelector("[data-action='meld']").click();
          await wait(() => document.querySelectorAll(".meld-group").length === 1);

          return {
            svgCardsOk,
            proofSealed,
            oppRevealCount,
            lowBlocked,
            coachErr,
            coachHasRawCode,
            meldCount: document.querySelectorAll(".meld-group").length,
            seriBadge: document.querySelector("[data-ref='youSeriBadge']")?.textContent ?? "",
          };
        `);
      assert.equal(
        aceCheck.svgCardsOk,
        true,
        "Cards must render unified 17-symbol SVG sprite (dual corners + hero + split)",
      );
      assert.match(aceCheck.proofSealed, /^SEALED /, "Mid-round commitment must stay SEALED");
      assert.equal(aceCheck.oppRevealCount, 0, "Opponent cards must stay sealed mid-round (FoW)");
      assert.equal(aceCheck.lowBlocked, true, "A-2-3 must be blocked under Ace High Only");
      assert.equal(
        aceCheck.coachErr,
        "E_ACE_LOW_FORBIDDEN",
        `Expected E_ACE_LOW_FORBIDDEN, got ${aceCheck.coachErr}`,
      );
      assert.equal(aceCheck.coachHasRawCode, false, "Play coachBox must not expose raw E_* codes");
      assert.equal(aceCheck.meldCount, 1, "Q-K-A must meld onto Open Melds tray");
      assert.equal(aceCheck.seriBadge, "Seri ✓", "Melding Q-K-A must unlock Dasar Seri");

      // 3b. Verify 3 Aces (E_NEED_PURE_SERI), 9-10-J (E_RUN_CROSS_BAND), and 4 Aces opening Series
      const remiRulesCheck = await evalJs(`
          document.querySelector("[data-ref='menuBtn']").click();
          await new Promise((r) => setTimeout(r, 40));
          document.querySelector("[data-ref='scenariosBtn']").click();
          await new Promise((r) => setTimeout(r, 60));
          document.querySelector("[data-scenario='remi_4a_band']").click();
          const wait = async (fn) => {
            const t = Date.now() + 6000;
            while (Date.now() < t) {
              if (fn()) return true;
              await new Promise((r) => setTimeout(r, 40));
            }
            return false;
          };
          await wait(() => document.querySelectorAll("[data-hand-card]").length === 7 && Boolean(document.querySelector("[data-hand-card='AD']")));
          document.querySelector("[data-action='draw_stock']").click();
          await wait(() => document.querySelectorAll("[data-hand-card]").length === 8);
          for (const c of ["AS", "AH", "AC"]) {
            document.querySelector("[data-hand-card='" + c + "']").click();
            await new Promise((r) => setTimeout(r, 40));
          }
          await wait(() => document.querySelector("[data-ref='coachBox']")?.dataset.errCode === "E_NEED_PURE_SERI");
          const threeAcesErr = document.querySelector("[data-ref='coachBox']")?.dataset.errCode ?? "";
          document.querySelector("[data-action='clear_sel']").click();
          await new Promise((r) => setTimeout(r, 50));
          for (const c of ["9S", "TS", "JS"]) {
            document.querySelector("[data-hand-card='" + c + "']").click();
            await new Promise((r) => setTimeout(r, 40));
          }
          await wait(() => document.querySelector("[data-ref='coachBox']")?.dataset.errCode === "E_RUN_CROSS_BAND");
          const crossBandErr = document.querySelector("[data-ref='coachBox']")?.dataset.errCode ?? "";
          document.querySelector("[data-action='clear_sel']").click();
          await new Promise((r) => setTimeout(r, 50));
          for (const c of ["AS", "AH", "AC", "AD"]) {
            document.querySelector("[data-hand-card='" + c + "']").click();
            await new Promise((r) => setTimeout(r, 40));
          }
          await wait(() => !document.querySelector("[data-action='meld']").disabled);
          document.querySelector("[data-action='meld']").click();
          await wait(() => document.querySelectorAll(".meld-group").length === 1);
          return {
            threeAcesErr,
            crossBandErr,
            meldKind: document.querySelector(".meld-kind")?.textContent ?? "",
            seriBadge: document.querySelector("[data-ref='youSeriBadge']")?.textContent ?? "",
          };
        `);
      assert.ok(
        remiRulesCheck.threeAcesErr.includes("E_NEED_PURE_SERI"),
        `Expected E_NEED_PURE_SERI, got ${remiRulesCheck.threeAcesErr}`,
      );
      assert.ok(
        remiRulesCheck.crossBandErr.includes("E_RUN_CROSS_BAND"),
        `Expected E_RUN_CROSS_BAND, got ${remiRulesCheck.crossBandErr}`,
      );
      assert.equal(remiRulesCheck.meldKind, "4A SERI", "4 Aces meld should be badged 4A SERI");
      assert.equal(remiRulesCheck.seriBadge, "Seri ✓", "4 Aces must unlock Dasar Seri");

      // 3c. Verify No Middle Pick (E_NO_MIDDLE_PICK) & Ace discard lock (E_NO_ACE_DISCARD_BEFORE_SERI)
      const edgeAceCheck = await evalJs(`
          document.querySelector("[data-ref='menuBtn']").click();
          await new Promise((r) => setTimeout(r, 40));
          document.querySelector("[data-ref='scenariosBtn']").click();
          await new Promise((r) => setTimeout(r, 60));
          document.querySelector("[data-scenario='remi_edge_ace']").click();
          const wait = async (fn) => {
            const t = Date.now() + 6000;
            while (Date.now() < t) { if (fn()) return true; await new Promise((r) => setTimeout(r, 40)); }
            return false;
          };
          await wait(() => Boolean(document.querySelector("[data-hand-card='AS']")) && document.querySelectorAll("[data-hand-card]").length === 7);
          await wait(() => document.querySelector("[data-ref='coachBox']")?.dataset.errCode === "E_NO_MIDDLE_PICK");
          const eatMidErr = document.querySelector("[data-ref='coachBox']")?.dataset.errCode ?? "";
          const eatDisabled = document.querySelector("[data-action='eat_discard']").disabled;
          document.querySelector("[data-action='draw_stock']").click();
          await wait(() => document.querySelectorAll("[data-hand-card]").length === 8);
          document.querySelector("[data-hand-card='AS']").click();
          await wait(() => document.querySelector("[data-ref='coachBox']")?.dataset.errCode === "E_NO_ACE_DISCARD_BEFORE_SERI");
          const aceErr = document.querySelector("[data-ref='coachBox']")?.dataset.errCode ?? "";
          const aceDiscardDisabled = document.querySelector("[data-action='discard']").disabled;
          document.querySelector("[data-action='clear_sel']").click();
          await new Promise((r) => setTimeout(r, 50));
          for (const c of ["5H", "6H", "7H"]) {
            document.querySelector("[data-hand-card='" + c + "']").click();
            await new Promise((r) => setTimeout(r, 40));
          }
          await wait(() => !document.querySelector("[data-action='meld']").disabled);
          document.querySelector("[data-action='meld']").click();
          await wait(() => (document.querySelector("[data-ref='youSeriBadge']")?.textContent ?? "") === "Seri ✓");
          document.querySelector("[data-hand-card='AS']").click();
          await wait(() => !document.querySelector("[data-action='discard']").disabled);
          return { eatMidErr, eatDisabled, aceErr, aceDiscardDisabled, aceUnlocked: !document.querySelector("[data-action='discard']").disabled };
        `);
      assert.equal(edgeAceCheck.eatDisabled, true, "Middle-pick eat QH must be disabled");
      assert.ok(
        edgeAceCheck.eatMidErr.includes("E_NO_MIDDLE_PICK"),
        `Expected E_NO_MIDDLE_PICK, got ${edgeAceCheck.eatMidErr}`,
      );
      assert.equal(
        edgeAceCheck.aceDiscardDisabled,
        true,
        "Ace discard before Series must be disabled",
      );
      assert.ok(
        edgeAceCheck.aceErr.includes("E_NO_ACE_DISCARD_BEFORE_SERI"),
        `Expected E_NO_ACE_DISCARD_BEFORE_SERI, got ${edgeAceCheck.aceErr}`,
      );
      assert.equal(edgeAceCheck.aceUnlocked, true, "Ace discard must unlock after opening Series");

      // 3d. Verify 4P/3P/2P edge-hugging compass, always-open Option B RTL discard, 3rem card box & colored badges
      const rtlCompassCheck = await evalJs(`
          const wait = async (fn) => {
            const t = Date.now() + 4000;
            while (Date.now() < t) {
              if (fn()) return true;
              await new Promise((r) => setTimeout(r, 35));
            }
            return false;
          };
          const clickSeats = (lbl) => {
            const btn = Array.from(document.querySelectorAll("header button")).find(
              (b) => b.textContent?.trim() === lbl,
            );
            btn?.click();
          };
          const menuBtn = document.querySelector("[data-ref='menuBtn']");
          menuBtn?.click();
          await new Promise((r) => setTimeout(r, 40));
          const openedMenu = document.querySelector("[data-ref='headerMenu']");
          const menuOpenOk = Boolean(openedMenu && !openedMenu.hidden);
          window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
          await new Promise((r) => setTimeout(r, 40));
          const closedMenu = document.querySelector("[data-ref='headerMenu']");
          const menuEscClosed = Boolean(closedMenu && closedMenu.hidden);
          const handPodWidth = document.querySelector("[data-ref='handPod']")?.getBoundingClientRect().width ?? 9999;
          const has4pEdges = Boolean(
            document.querySelector(".seat-slot.pos-west") &&
              document.querySelector(".seat-slot.pos-north") &&
              document.querySelector(".seat-slot.pos-east"),
          );
          const noDigTrayToggle =
            !document.querySelector("[data-action='open_dig']") &&
            !document.querySelector("[data-ref='digToggleBtn']");
          const hasInlineRtl = Boolean(document.querySelector("[data-ref='discardRtlRow']"));
          const rtlSlots = Array.from(document.querySelectorAll("[data-ref='discardRtlRow'] .rtl-slot"));
          const discardZDesc =
            rtlSlots.length >= 2
              ? Number(getComputedStyle(rtlSlots[0]).zIndex) >
                  Number(getComputedStyle(rtlSlots[1]).zIndex) &&
                rtlSlots[0].getBoundingClientRect().left < rtlSlots[1].getBoundingClientRect().left
              : rtlSlots.length === 1 && Number(getComputedStyle(rtlSlots[0]).zIndex) >= 1;
          const spriteMounted = Boolean(document.getElementById("std52-sprite"));
          const hasCardMiniBadges = document.querySelectorAll(".card-mini").length > 0;
          const oppCardRectM = document.querySelector(".opp-card-box")?.getBoundingClientRect();
          const youCardRectM = document.querySelector(".hand-card-btn .bj-card")?.getBoundingClientRect();
          const cardBoxHeight = oppCardRectM?.height ?? 0;
          const oppMatchesYouSize =
            Boolean(oppCardRectM && youCardRectM) &&
            Math.abs((oppCardRectM?.width ?? 0) - (youCardRectM?.width ?? 999)) <= 2;
          clickSeats("3P");
          await wait(() =>
            Boolean(
              document.querySelector(".seat-slot.pos-tl") &&
                document.querySelector(".seat-slot.pos-tr"),
            ),
          );
          const has3pCorners = Boolean(
            document.querySelector(".seat-slot.pos-tl") &&
              document.querySelector(".seat-slot.pos-tr"),
          );
          clickSeats("2P");
          await wait(
            () =>
              document.querySelectorAll(".seat-slot").length === 1 &&
              Boolean(document.querySelector(".seat-slot.pos-north")),
          );
          const has2pTop =
            document.querySelectorAll(".seat-slot").length === 1 &&
            Boolean(document.querySelector(".seat-slot.pos-north"));
          clickSeats("4P");
          await wait(() => document.querySelectorAll(".seat-slot").length === 3);
          const readyStockR = document
            .querySelector("[data-ref='stockPile'] .pile-card-wrap")
            ?.getBoundingClientRect();
          const readyEmptyR = document
            .querySelector("[data-ref='discardPile'] .pile-empty")
            ?.getBoundingClientRect();
          const readyPileDrift =
            readyStockR && readyEmptyR
              ? Math.max(
                  Math.abs(readyStockR.top - readyEmptyR.top),
                  Math.abs(readyStockR.height - readyEmptyR.height),
                )
              : 999;
          const dealBtn = document.querySelector("[data-action='deal']");
          if (dealBtn && !dealBtn.disabled) {
            dealBtn.click();
            await wait(() => document.querySelectorAll("[data-hand-card]").length === 7);
          }
          const dealtStockR = document
            .querySelector("[data-ref='stockPile'] .pile-card-wrap")
            ?.getBoundingClientRect();
          const dealtSlotR = document
            .querySelector("[data-ref='discardRtlRow'] .rtl-slot")
            ?.getBoundingClientRect();
          const dealtPileDrift =
            dealtStockR && dealtSlotR ? Math.abs(dealtStockR.top - dealtSlotR.top) : 999;
          const drawBtn = document.querySelector("[data-action='draw_stock']");
          const drawBtnHeight = drawBtn?.getBoundingClientRect().height ?? 0;
          const drawBtnText = drawBtn?.querySelector("span")?.textContent?.trim() ?? "";
          const topDiscardOpacity = getComputedStyle(
            document.querySelector(".rtl-card-btn") ?? document.body,
          ).opacity;
          const noOverflowRow = !document.querySelector("[data-ref='discardOverflowRow']");
          const oppPodEl = document.querySelector(".opp-pod") ?? document.body;
          const darkPodBg = getComputedStyle(oppPodEl).backgroundColor;
          const darkAutoStock = document.documentElement.getAttribute("data-card-stock");
          document.querySelector("[data-ref='menuBtn']")?.click();
          await new Promise((r) => setTimeout(r, 40));
          document.querySelector("[data-set-theme='light']")?.click();
          await new Promise((r) => setTimeout(r, 60));
          const lightPodBg = getComputedStyle(oppPodEl).backgroundColor;
          const lightAutoStock = document.documentElement.getAttribute("data-card-stock");
          document.querySelector("[data-set-theme='dark']")?.click();
          await new Promise((r) => setTimeout(r, 60));
          const hintsSwitchRole =
            document.querySelector("[data-ref='hintsBtn']")?.getAttribute("role") ?? "";
          const themeBtnsCount = document.querySelectorAll("[data-set-theme]").length;
          const scenariosCollapsedByDefault = !document.querySelector("[data-ref='scenariosDetails']")?.open;
          const navyLbl =
            document.querySelector("[data-set-verso='navy'] .verso-opt-lbl")?.textContent?.trim() ?? "";
          const hasAmberVerso = Boolean(document.querySelector("[data-set-verso='amber']"));
          const oppBoxText =
            document.querySelector(".opp-card-box .opp-card-num")?.textContent?.trim() ?? "";
          const oppBoxHasVerso = Boolean(document.querySelector(".opp-card-box .verso-frame"));
          const menuItemH =
            document.querySelector("[data-ref='scenariosBtn']")?.getBoundingClientRect().height ?? 0;
          const metaBorder = getComputedStyle(
            document.querySelector("[data-ref='metaChip']") ?? document.body,
          ).borderTopStyle;
          window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
          await new Promise((r) => setTimeout(r, 40));
          const adaW =
            document.querySelector(".seat-slot.pos-north")?.getBoundingClientRect().width ?? 0;
          const budiRect = document.querySelector(".seat-slot.pos-west")?.getBoundingClientRect();
          const coreRect = document
            .querySelector("[data-ref='tableCore']")
            ?.getBoundingClientRect();
          const tableCoreBelowFlanks = Boolean(
            budiRect && coreRect && coreRect.top >= budiRect.bottom - 2,
          );
          return {
            readyPileDrift,
            dealtPileDrift,
            hintsSwitchRole,
            themeBtnsCount,
            scenariosCollapsedByDefault,
            navyLbl,
            hasAmberVerso,
            oppBoxText,
            oppBoxHasVerso,
            darkAutoStock,
            lightAutoStock,
            discardZDesc,
            spriteMounted,
            menuItemH,
            metaBorder,
            adaW,
            tableCoreBelowFlanks,
            menuOpenOk,
            menuEscClosed,
            handPodWidth,
            drawBtnHeight,
            drawBtnText,
            topDiscardOpacity,
            noOverflowRow,
            darkPodBg,
            lightPodBg,
            has4pEdges,
            noDigTrayToggle,
            hasInlineRtl,
            hasCardMiniBadges,
            cardBoxHeight,
            oppMatchesYouSize,
            has3pCorners,
            has2pTop,
          };
        `);
      assert.equal(rtlCompassCheck.menuOpenOk, true, "☰ menu dropdown must open on click");
      assert.equal(rtlCompassCheck.hintsSwitchRole, "switch", "Hints must render as a switch");
      assert.equal(
        rtlCompassCheck.themeBtnsCount,
        3,
        "Theme must render Light/System/Dark segmented controls",
      );
      assert.equal(
        rtlCompassCheck.scenariosCollapsedByDefault,
        true,
        "Scenarios <details> must start collapsed",
      );
      assert.equal(rtlCompassCheck.navyLbl, "Navy", "Navy verso label must be 1-word single-row");
      assert.equal(
        rtlCompassCheck.hasAmberVerso,
        true,
        "RGBY versos must include Amber (replacing duplicate Obsidian)",
      );
      assert.match(
        rtlCompassCheck.oppBoxText,
        /^×\d+$/,
        "Opponent card count must display ×N format",
      );
      assert.equal(
        rtlCompassCheck.oppBoxHasVerso,
        true,
        "Opponent card count box must render active Verso",
      );
      assert.equal(
        rtlCompassCheck.darkAutoStock,
        "obsidian",
        "Auto card stock must resolve to obsidian in Dark theme",
      );
      assert.equal(
        rtlCompassCheck.lightAutoStock,
        "ivory",
        "Auto card stock must resolve to ivory in Light theme",
      );
      assert.equal(
        rtlCompassCheck.discardZDesc,
        true,
        "Discard 1·TOP must have higher z-index than buried card 2",
      );
      assert.equal(rtlCompassCheck.spriteMounted, true, "17-symbol SVG sprite must be mounted");
      assert.ok(
        rtlCompassCheck.menuItemH >= 34,
        `Menu items must have generous touch padding (got ${rtlCompassCheck.menuItemH}px)`,
      );
      assert.equal(
        rtlCompassCheck.metaBorder,
        "none",
        "Metadata footer must be plain borderless text",
      );
      assert.ok(
        rtlCompassCheck.adaW >= 220,
        `Ada pod must not be horizontally crushed (got ${rtlCompassCheck.adaW}px)`,
      );
      assert.equal(
        rtlCompassCheck.tableCoreBelowFlanks,
        true,
        "Stock & Discard must sit on their own dedicated row below Budi & Max",
      );
      assert.equal(rtlCompassCheck.menuEscClosed, true, "☰ menu dropdown must close on Escape");
      assert.ok(
        rtlCompassCheck.handPodWidth < 960,
        `Desktop hand-pod must hug cards compactly (got ${rtlCompassCheck.handPodWidth}px)`,
      );
      assert.equal(rtlCompassCheck.has4pEdges, true, "4P must hug West, North, East edges");
      assert.equal(rtlCompassCheck.noDigTrayToggle, true, "Old G dig-tray toggle must be removed");
      assert.equal(
        rtlCompassCheck.hasInlineRtl,
        true,
        "Option B inline RTL discard row must be open under Strict Dig",
      );
      assert.ok(
        rtlCompassCheck.readyPileDrift <= 1.5,
        `Ready Stock & empty Discard placeholder must align on top & height (drift=${rtlCompassCheck.readyPileDrift}px)`,
      );
      assert.ok(
        rtlCompassCheck.dealtPileDrift <= 1.5,
        `Dealt Stock & resting Discard baseline must align (drift=${rtlCompassCheck.dealtPileDrift}px)`,
      );
      assert.equal(
        rtlCompassCheck.hasCardMiniBadges,
        true,
        "Colored suit mini-badges (.card-mini) must render",
      );
      assert.ok(
        rtlCompassCheck.cardBoxHeight >= 90,
        `Opponent ×N verso card must render at full card height (got ${rtlCompassCheck.cardBoxHeight}px)`,
      );
      assert.equal(
        rtlCompassCheck.oppMatchesYouSize,
        true,
        "Opponent ×N verso card width must match You hand card width (respects S/M/L card size)",
      );
      assert.equal(
        rtlCompassCheck.has3pCorners,
        true,
        "3P must place opponents at top-left & top-right",
      );
      assert.equal(rtlCompassCheck.has2pTop, true, "2P must place opponent at top center");
      assert.equal(
        rtlCompassCheck.drawBtnText,
        "DRAW",
        "Draw CTA must be compact single-word DRAW",
      );
      assert.ok(
        rtlCompassCheck.drawBtnHeight > 0 && rtlCompassCheck.drawBtnHeight <= 42,
        `DRAW button must remain single-row compact (got ${rtlCompassCheck.drawBtnHeight}px)`,
      );
      assert.equal(
        rtlCompassCheck.topDiscardOpacity,
        "1",
        "Discard cards must remain fully opaque (no bleed-through)",
      );
      assert.equal(
        rtlCompassCheck.noOverflowRow,
        true,
        "Discard must use single-row sliding 7-card window (no overflow row)",
      );
      assert.notEqual(
        rtlCompassCheck.darkPodBg,
        rtlCompassCheck.lightPodBg,
        "Light theme must switch rendered opponent pod background cleanly",
      );

      // 4. Deck popover (Size + Crimson Verso) & Engine Workbench (vis-graph + Wire Trace)
      const deckAndEngine = await evalJs(`
          document.querySelector("[data-ref='menuBtn']").click();
          await new Promise((r) => setTimeout(r, 40));
          document.querySelector("[data-set-verso='crimson']").click();
          await new Promise((r) => setTimeout(r, 60));
          const verso = document.documentElement.getAttribute("data-card-verso");
          window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
          await new Promise((r) => setTimeout(r, 40));

          document.querySelector("[data-mode='engine']").click();
          await new Promise((r) => setTimeout(r, 200));
          const graphNodes = document.querySelectorAll(".rm-gnode").length;
          const traces = document.querySelectorAll(".trace-item").length;

          document.querySelector("[data-mode='play']").click();
          await new Promise((r) => setTimeout(r, 80));
          return { verso, graphNodes, traces };
        `);
      assert.equal(deckAndEngine.verso, "crimson", "Verso customizer must update data-card-verso");
      assert.ok(
        deckAndEngine.graphNodes >= 5,
        `Expected >=5 FSA graph nodes, got ${deckAndEngine.graphNodes}`,
      );
      assert.ok(deckAndEngine.traces >= 3, `Expected >=3 wire traces, got ${deckAndEngine.traces}`);

      // 5. Verify 1-click Auto start/stop, toggle Fast speed, then settle -> SHA-256 VERIFIED ✓
      const settledCheck = await evalJs(`
          const autoBtn = document.querySelector("[data-ref='autoBtn']");
          const speedBtn = document.querySelector("[data-ref='autoSpeedBtn']");
          autoBtn.click();
          await new Promise((r) => setTimeout(r, 80));
          const startedOn = autoBtn.classList.contains("is-on");
          autoBtn.click();
          await new Promise((r) => setTimeout(r, 80));
          const stoppedByClick = !autoBtn.classList.contains("is-on");
          speedBtn.click();
          await new Promise((r) => setTimeout(r, 40));
          const speedLabel = speedBtn.textContent?.trim() ?? "";
          autoBtn.click();
          const deadline = Date.now() + 25000;
          while (Date.now() < deadline) {
            const pf = document.querySelector("[data-ref='settledProof']")?.textContent ?? "";
            if (pf.includes("SHA-256 VERIFIED")) {
              return {
                ok: true,
                startedOn,
                stoppedByClick,
                speedLabel,
                proofText: pf,
                oppReveals: document.querySelectorAll("[data-ref='oppReveal']").length,
              };
            }
            await new Promise((r) => setTimeout(r, 120));
          }
          return {
            ok: false,
            startedOn,
            stoppedByClick,
            speedLabel,
            proofText: document.querySelector("[data-ref='settledProof']")?.textContent ?? "",
          };
        `);
      assert.equal(settledCheck.startedOn, true, "Auto button must turn on when clicked");
      assert.equal(
        settledCheck.stoppedByClick,
        true,
        "Auto button must stop cleanly on second click",
      );
      assert.equal(settledCheck.speedLabel, "Fast", "Speed toggle must switch to Fast");
      assert.equal(
        settledCheck.ok,
        true,
        `Round did not settle with SHA-256 VERIFIED (${settledCheck.proofText})`,
      );
      assert.equal(settledCheck.oppReveals, 3, "All 3 opponent hands should reveal on settle");

      // 6. Mobile 390x844 viewport: zero horizontal overflow + visible hand + CTA bar
      await cdp("Emulation.setDeviceMetricsOverride", {
        width: 390,
        height: 844,
        deviceScaleFactor: 2,
        mobile: true,
      });
      await new Promise((r) => setTimeout(r, 150));
      const mobileCheck = await evalJs(`
          return {
            scrollW: document.documentElement.scrollWidth,
            innerW: window.innerWidth,
            handVisible: Boolean(document.querySelector("[data-ref='handPod']")?.getBoundingClientRect().height > 40),
            ctaVisible: Boolean(document.querySelector("[data-ref='ctaGrid']")?.getBoundingClientRect().height > 25),
          };
        `);
      assert.ok(
        mobileCheck.scrollW <= mobileCheck.innerW + 1,
        `Mobile horizontal overflow: scrollW=${mobileCheck.scrollW} > innerW=${mobileCheck.innerW}`,
      );
      assert.equal(mobileCheck.handVisible, true, "Hand pod must remain visible on 390x844 mobile");
      assert.equal(mobileCheck.ctaVisible, true, "CTA bar must remain visible on 390x844 mobile");
      const mobLayout = await evalJs(`
        const headerH = document.querySelector("header.top-bar")?.getBoundingClientRect().height ?? 999;
        const adaR = document.querySelector(".seat-slot.pos-north")?.getBoundingClientRect();
        const budiR = document.querySelector(".seat-slot.pos-west")?.getBoundingClientRect();
        const maxR = document.querySelector(".seat-slot.pos-east")?.getBoundingClientRect();
        const oppFoot = document.querySelector(".opp-foot");
        const oppFootDisp = oppFoot ? getComputedStyle(oppFoot).display : "none";
        const handRow = document.querySelector("[data-ref='handRow']");
        const firstCard = document.querySelector("[data-hand-card]");
        const leftClipped =
          handRow && firstCard
            ? firstCard.getBoundingClientRect().left < handRow.getBoundingClientRect().left - 2
            : false;
        const feltR = document.querySelector("[data-ref='rummyFelt']")?.getBoundingClientRect();
        const handR = document.querySelector("[data-ref='handPod']")?.getBoundingClientRect();
        const coreR = document.querySelector("[data-ref='tableCore']")?.getBoundingClientRect();
        const ctaR = document.querySelector("[data-ref='ctaGrid']")?.getBoundingClientRect();
        const raceEl = document.querySelector("[data-ref='raceLeaderboard']");
        const raceRect = raceEl?.getBoundingClientRect();
        const coachRect = document.querySelector("[data-ref='coachBox']")?.getBoundingClientRect();
        const noSidePills =
          !document.querySelector(".discard-slide-pill") &&
          !document.querySelector(".fan-scrubber") &&
          getComputedStyle(document.querySelector("[data-ref='handRow']") ?? document.body).overflowX === "visible";
        return {
          headerH,
          adaAboveBudi: Boolean(adaR && budiR && adaR.bottom <= budiR.top + 4),
          budiLeftOfMax: Boolean(budiR && maxR && budiR.right <= maxR.left + 4),
          oppFootDisp,
          leftClipped,
          noSidePills,
          raceSlimH: raceRect ? Math.round(raceRect.height) : 0,
          coachH: coachRect ? Math.round(coachRect.height) : 999,
          handBottomGap: feltR && handR ? Math.round(feltR.bottom - handR.bottom) : 999,
          coreBetween: Boolean(budiR && coreR && handR && coreR.top >= budiR.bottom - 2 && coreR.bottom <= handR.top + 2),
          ctaWidth: ctaR ? Math.round(ctaR.width) : 999,
          adaTopGap: adaR && feltR ? adaR.top - feltR.top : 999,
        };
      `);
      assert.ok(
        mobLayout.headerH <= 54,
        `Mobile header must stay compact single-row (got ${mobLayout.headerH}px)`,
      );
      assert.equal(mobLayout.adaAboveBudi, true, "Mobile Row 1 must place Ada above Budi");
      assert.equal(mobLayout.budiLeftOfMax, true, "Mobile Row 2 must place Budi left of Max");
      assert.notEqual(
        mobLayout.oppFootDisp,
        "none",
        "Mobile opponent pod status row must stay visible",
      );
      assert.equal(
        mobLayout.leftClipped,
        false,
        "Leftmost hand card must not clip off mobile hand row",
      );
      assert.ok(
        mobLayout.adaTopGap <= 32,
        `Mobile Ada pod must start near top without dead void (got ${mobLayout.adaTopGap}px)`,
      );
      assert.equal(mobLayout.noSidePills, true, "Obstructive side discard pills must be removed");
      assert.ok(
        mobLayout.raceSlimH > 20 && mobLayout.raceSlimH <= 84,
        `Mobile Race to 500 must render as a compact readable strip (got ${mobLayout.raceSlimH}px)`,
      );
      assert.ok(
        mobLayout.coachH <= 56,
        `Mobile coach box must stay compact (got ${mobLayout.coachH}px)`,
      );
      assert.ok(
        mobLayout.handBottomGap <= 20,
        `Mobile You hand pod must hug bottom of felt (got ${mobLayout.handBottomGap}px gap)`,
      );
      assert.equal(
        mobLayout.coreBetween,
        true,
        "Mobile Stock+Discard must sit between opponents and You",
      );
      assert.ok(
        mobLayout.ctaWidth < 340,
        `Mobile CTA buttons must stay compact centered (got ${mobLayout.ctaWidth}px)`,
      );

      assert.deepEqual(errors, [], `Browser console/page errors: ${errors.join("; ")}`);
    } finally {
      ws?.close();
      chrome.kill("SIGKILL");
      server.close();
      fs.rmSync(userDataDir, { recursive: true, force: true });
    }
  });
});
