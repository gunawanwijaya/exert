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

describe("examples/std52/blackjack Symmetric 4-Pod Compass + Deck Customizer + Keyboard + Mobile CDP (fail-closed)", () => {
  it("verifies 4 equal pods, zero double border, uniform shoe, Deck S/M/L & versos, keyboard OP_PROBE gate, SHA-256 & 390x844 mobile", {
    timeout: 60_000,
  }, async () => {
    const chromeBin = findChrome();
    assert.ok(chromeBin, "FAIL-CLOSED: chromium/google-chrome binary required in PATH");
    assert.ok(fs.existsSync(path.join(BUNDLE_ROOT, "exert.wasm")), "Missing exert.wasm");
    assert.ok(
      fs.existsSync(path.join(BUNDLE_ROOT, "examples/std52/blackjack/index.html")),
      "Missing blackjack/index.html",
    );
    assert.ok(
      fs.existsSync(path.join(BUNDLE_ROOT, "examples/std52/blackjack/dealer.worker.js")),
      "Missing dealer.worker.js",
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

    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "xc-bj-"));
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
          for (let i = 0; i < 100; i++) {
            const meta = document.querySelector("[data-ref='wasmMeta']")?.textContent ?? "";
            const seats = document.querySelectorAll("[data-ref='playSeats'] .seat-pod").length;
            if (meta.includes("ABI v2") && meta.includes("sha=") && seats >= 1) return true;
            await new Promise((r) => setTimeout(r, 50));
          }
          throw new Error("Timed out waiting for Blackjack worker boot");
        })()`);

      await send("Page.enable");
      await send("Runtime.enable");
      await send("Emulation.setEmulatedMedia", {
        features: [{ name: "prefers-reduced-motion", value: "reduce" }],
      });
      await send("Page.navigate", {
        url: `http://127.0.0.1:${httpPort}/examples/std52/blackjack/`,
      });
      await waitBoot();

      const part1 = await evalExpr(`(async () => {
        const tick = (ms = 80) => new Promise((r) => setTimeout(r, ms));
        const idlePlaceholders = document.querySelectorAll(".card-slot").length;
        const feltRect = document.querySelector("[data-ref='casinoFelt']").getBoundingClientRect();
        const dockRect = document.querySelector("[data-ref='playDock']").getBoundingClientRect();
        const dockOnBottom = dockRect.top >= feltRect.bottom - 2;
        const chipsInsideYouPod = Boolean(
          document.querySelector("[data-seat-id='you'] [data-play-chip='2500']"),
        );
        const bankInsideYouPod = Boolean(
          document.querySelector("[data-seat-id='you'] [data-ref='playBankroll']"),
        );
        const noSecondRulesRow = !document.querySelector("[data-ref='playRulesBar']");
        const noFowUiText = !document.body.innerText.includes("FoW");
        document.querySelector("[data-ref='feltRulesBtn']").click();
        await tick(40);
        const feltRulesOpensMenu =
          !document.querySelector("[data-ref='headerMenu']")?.hidden &&
          Boolean(document.querySelector("[data-ref='rulesDetails']")?.open);
        document.querySelector("[data-ref='menuBtn']").click();
        await tick(40);

        // 4 identical compass pods (Dealer, Ada, Max, You) + 1:1 uniform Shoe
        const dealerRect = document.querySelector("[data-ref='playDealer']").getBoundingClientRect();
        const adaRect = document.querySelector("[data-seat-id='ai_ada']").getBoundingClientRect();
        const maxRect = document.querySelector("[data-seat-id='ai_max']").getBoundingClientRect();
        const youRect = document.querySelector("[data-seat-id='you']").getBoundingClientRect();
        const autoH = document.querySelector("[data-ref='playBotBtn']")?.getBoundingClientRect().height ?? 0;
        const speedH = document.querySelector("[data-ref='autoSpeedBtn']")?.getBoundingClientRect().height ?? 99;
        const footerUniformH = autoH >= 24 && Math.abs(autoH - speedH) <= 1;
        const allPodsSameWidth =
          dealerRect.width >= 220 &&
          Math.abs(dealerRect.width - youRect.width) <= 2 &&
          Math.abs(adaRect.width - youRect.width) <= 2 &&
          Math.abs(maxRect.width - youRect.width) <= 2;
        const shoeW = document.querySelector("[data-ref='shoeStack']").getBoundingClientRect().width;
        const dealerSlotW = document.querySelector("[data-ref='playDealer'] .card-slot").getBoundingClientRect().width;
        const shoeMatchesDealer = Math.abs(shoeW - dealerSlotW) <= 2;
        const compassDesktop =
          adaRect.right < maxRect.left &&
          youRect.top > dealerRect.bottom &&
          youRect.bottom > adaRect.bottom;

        // Unified ☰ Menu: verify Hints switch, Theme 3-way, Auto stock, 4 versos, S/M/L & collapsed Scenarios
        document.querySelector("[data-ref='menuBtn']").click();
        await tick();
        const menuOpenOk = !document.querySelector("[data-ref='headerMenu']")?.hidden;
        const hintsSwitchRole = document.querySelector("[data-ref='hintsBtn']")?.getAttribute("role") ?? "";
        const themeBtnsCount = document.querySelectorAll("[data-ref='themeGroup'] [data-set-theme]").length;
        const scenariosCollapsed = !document.querySelector("[data-ref='scenariosDetails']")?.open;

        // Auto card stock resolves to obsidian in Dark and ivory in Light (unmasked by styles.css)
        const darkAutoStock = document.documentElement.getAttribute("data-card-stock");
        document.querySelector("[data-set-theme='light']").click();
        await tick(50);
        const lightAutoStock = document.documentElement.getAttribute("data-card-stock");
        document.querySelector("[data-set-theme='dark']").click();
        await tick(50);

        document.querySelector("[data-set-verso='amber']").click();
        await tick();
        const swatchEls = [...document.querySelectorAll(".verso-opt")];
        const swatchBgs = new Set(
          swatchEls.map((el) => getComputedStyle(el.querySelector(".verso-frame")).backgroundImage),
        );
        const swatchSingleMotif = swatchEls.every(
          (el) => [...el.querySelectorAll(".vm")].filter((g) => getComputedStyle(g).display !== "none").length === 1,
        );
        const swatchesDistinct = swatchBgs.size === 4 && swatchSingleMotif;
        document.querySelector("[data-set-verso='crimson']").click();
        document.querySelector("[data-set-size='l']").click();
        await tick();
        const versoApplied = document.documentElement.getAttribute("data-card-verso");
        const shoeLargeW = document.querySelector("[data-ref='shoeStack']").getBoundingClientRect().width;
        const largeScaled = shoeLargeW > shoeW + 8;
        document.querySelector("[data-set-size='m']").click();
        await tick();

        // Expand Scenarios inside ☰ Menu -> deal Reno Double scenario (Hard 12)
        document.querySelector("[data-ref='scenariosBtn']").click();
        await tick();
        document.querySelector("[data-scenario-id='reno_double_block']").click();
        await tick(260);

        const hiddenHole = document.querySelectorAll("[data-ref='playDealer'] [data-card='hidden']").length;
        const svgFronts = [...document.querySelectorAll(".card-front[data-tier]")];
        const svgCardsOk =
          Boolean(document.getElementById("std52-sprite")) &&
          svgFronts.length >= 2 &&
          svgFronts.every(
            (f) =>
              f.querySelectorAll(".cf-idx svg use").length === 4 &&
              Boolean(f.querySelector(".cf-hero-rank use")) &&
              Boolean(f.querySelector(".cf-split-rank use")),
          );
        const doubleDisabled = Boolean(document.querySelector("[data-play-action='double']")?.disabled);
        const noDoubleBorder = document.querySelectorAll("[data-seat-id='you'] .seat-hand.is-active-sub").length === 0;
        const actionBtns = [...document.querySelectorAll("[data-ref='playActions'] .play-act-btn")];
        const btnHeights = actionBtns.map((b) => Math.round(b.getBoundingClientRect().height));
        const equalActionHeights =
          actionBtns.length === 5 && btnHeights.every((h) => Math.abs(h - btnHeights[0]) <= 1);
        const noRawErrorCodes = !actionBtns.some((b) => (b.textContent ?? "").includes("E_"));
        const oddsText = document.querySelector("[data-ref='oddsPanel']")?.textContent ?? "";
        const hintText = document.querySelector("[data-ref='hintPill']")?.textContent ?? "";

        // Blocked keyboard 'd' must be ignored by OP_PROBE; valid 's' stays & settles
        document.dispatchEvent(new KeyboardEvent("keydown", { key: "d", bubbles: true }));
        await tick(100);
        const blockedKeyIgnored =
          document.querySelector("[data-ref='currentState']")?.textContent === "player_turn";

        document.dispatchEvent(new KeyboardEvent("keydown", { key: "s", bubbles: true }));
        let settledProof = "";
        for (let i = 0; i < 60; i++) {
          await tick(80);
          const badge = document.querySelector("[data-ref='playProofBadge']")?.textContent ?? "";
          if (badge.includes("SHA-256 VERIFIED")) {
            settledProof = badge;
            break;
          }
        }
        const shoeAfter = Number(document.querySelector("[data-ref='shoeCount']")?.textContent ?? 52);
        const ratioText = document.querySelector("[data-ref='sessionRatio']")?.textContent ?? "";
        const revealedCards = document.querySelectorAll("[data-ref='playDealer'] .bj-card.is-revealed").length;

        document.dispatchEvent(new KeyboardEvent("keydown", { key: "3", bubbles: true }));
        await tick(90);
        const chip50Selected = Boolean(
          document.querySelector("[data-play-chip='5000']")?.classList.contains("is-selected"),
        );

        return {
          idlePlaceholders, dockOnBottom,
          chipsInsideYouPod,
          bankInsideYouPod,
          noSecondRulesRow,
          noFowUiText,
          feltRulesOpensMenu, footerUniformH,
          allPodsSameWidth, shoeMatchesDealer, compassDesktop,
          menuOpenOk,
          hintsSwitchRole,
          themeBtnsCount,
          scenariosCollapsed,
          darkAutoStock,
          lightAutoStock,
          swatchesDistinct,
          versoApplied, largeScaled, hiddenHole,
          svgCardsOk, doubleDisabled, noDoubleBorder,
          equalActionHeights, noRawErrorCodes, oddsText, hintText,
          blockedKeyIgnored, settledProof, shoeAfter, ratioText, revealedCards, chip50Selected,
        };
      })()`);

      assert.ok(part1.idlePlaceholders >= 8);
      assert.equal(part1.dockOnBottom, true, "Slim dock must sit at bottom matching Rummy");
      assert.equal(part1.chipsInsideYouPod, true, "Chip rack must live inside You pod");
      assert.equal(part1.bankInsideYouPod, true, "Bankroll must live inside You pod");
      assert.equal(part1.noSecondRulesRow, true, "2nd header rules row must be removed");
      assert.equal(part1.noFowUiText, true, "Play UI must not render FoW labels");
      assert.equal(
        part1.feltRulesOpensMenu,
        true,
        "Center-felt rules pill must open ☰ Menu -> House Rules",
      );
      assert.equal(
        part1.footerUniformH,
        true,
        "Auto & 1x footer buttons must have identical height",
      );
      assert.equal(
        part1.allPodsSameWidth,
        true,
        "Dealer, Ada, Max, and You pods must share identical width on desktop",
      );
      assert.equal(part1.shoeMatchesDealer, true);
      assert.equal(part1.compassDesktop, true);
      assert.equal(
        part1.swatchesDistinct,
        true,
        "All 4 verso swatches must keep distinct colors & 1 motif even when Amber is active",
      );
      assert.equal(part1.menuOpenOk, true, "☰ Menu must open on click");
      assert.equal(part1.hintsSwitchRole, "switch", "Hints must render as a switch");
      assert.equal(part1.themeBtnsCount, 3, "Theme must offer Light/System/Dark");
      assert.equal(part1.scenariosCollapsed, true, "Scenarios <details> must start collapsed");
      assert.equal(
        part1.darkAutoStock,
        "obsidian",
        "Auto card stock must resolve to obsidian in Dark",
      );
      assert.equal(part1.lightAutoStock, "ivory", "Auto card stock must resolve to ivory in Light");
      assert.equal(part1.versoApplied, "crimson");
      assert.equal(part1.largeScaled, true);
      assert.equal(part1.hiddenHole, 1);
      assert.equal(
        part1.svgCardsOk,
        true,
        "Cards must render unified 17-symbol SVG sprite (dual corners + hero + split)",
      );
      assert.equal(part1.doubleDisabled, true);
      assert.equal(
        part1.noDoubleBorder,
        true,
        "Unsplit hand must not show inner .is-active-sub border",
      );
      assert.equal(
        part1.equalActionHeights,
        true,
        "All 5 Play action buttons must share identical height",
      );
      assert.equal(
        part1.noRawErrorCodes,
        true,
        "Raw E_* error codes must be hidden on Play buttons",
      );
      assert.match(part1.oddsText, /Win \d+%/);
      assert.match(part1.hintText, /HINT: STAY/);
      assert.equal(part1.blockedKeyIgnored, true);
      assert.match(part1.settledProof, /SHA-256 VERIFIED/);
      assert.ok(part1.shoeAfter < 52);
      assert.notEqual(part1.ratioText, "0W·0P·0L");
      assert.ok(part1.revealedCards >= 2);
      assert.equal(part1.chip50Selected, true);

      // Part 2 (Mobile 390x844): Verify hidden desktop size selector, 1-row 5-CTA, 0 overflow, Engine tabs
      await send("Emulation.setDeviceMetricsOverride", {
        width: 390,
        height: 844,
        deviceScaleFactor: 2,
        mobile: true,
      });
      await new Promise((r) => setTimeout(r, 120));

      const part2 = await evalExpr(`(async () => {
        const tick = (ms = 80) => new Promise((r) => setTimeout(r, ms));
        const headerH = Math.round(document.querySelector(".topbar").getBoundingClientRect().height);
        const desktopSeatsHidden =
          getComputedStyle(document.querySelector(".tb-seats-desktop")).display === "none";
        // Unified ☰ Menu hides desktop S/M/L Size selector on mobile
        document.querySelector("[data-ref='menuBtn']").click();
        await tick();
        const sizeHiddenMobile =
          getComputedStyle(document.querySelector("[data-ref='deckSizeSec']")).display === "none";
        // Deal 5-CTA scenario via collapsed Scenarios <details> inside ☰ Menu
        document.querySelector("[data-ref='scenariosBtn']").click();
        await tick();
        document.querySelector("[data-scenario-id='reno_double_block']").click();
        await tick(180);
        const mobBtns = [...document.querySelectorAll("[data-ref='playActions'] .play-act-btn")];
        const mobTops = mobBtns.map((b) => b.getBoundingClientRect().top);
        const mobileSingleRowCta =
          mobBtns.length === 5 && mobTops.every((t) => Math.abs(t - mobTops[0]) <= 2);

        // Switch back to 3-Seat from mobile menu seat row
        document.querySelector("[data-ref='menuBtn']").click();
        await tick();
        document.querySelector("[data-menu-seats='three']").click();
        await tick(120);
        const noHorizontalOverflow = document.documentElement.scrollWidth <= window.innerWidth + 1;
        const mobDealerW = document.querySelector("[data-ref='playDealer']").getBoundingClientRect().width;
        const youRect = document.querySelector(".seat-pod.is-you").getBoundingClientRect();
        const adaRect = document.querySelector("[data-seat-id='ai_ada']").getBoundingClientRect();
        const youBelowAiOnMobile = youRect.top >= adaRect.bottom - 4 && youRect.width > adaRect.width + 40;

        // Engine mobile tabs + fail-closed E_OVERLAY_KIND
        document.querySelector("[data-ref='modeEngineBtn']").click();
        await tick(100);
        document.querySelector("[data-mob-tab='inspector']").click();
        await tick(100);
        document.querySelector("[data-overlay-id='bad-kind-override']").click();
        await tick(120);
        document.querySelector("[data-mob-tab='deal']").click();
        await tick(80);
        const badBanner = document.querySelector("[data-ref='loadErrorBanner']")?.textContent ?? "";

        return { headerH, desktopSeatsHidden, sizeHiddenMobile, mobileSingleRowCta, noHorizontalOverflow, mobDealerW,
          youBelowAiOnMobile, badBanner };
      })()`);

      assert.ok(
        part2.headerH <= 56,
        `Mobile header must stay single-row compact (got ${part2.headerH}px)`,
      );
      assert.equal(
        part2.desktopSeatsHidden,
        true,
        "Desktop seat switcher must hide into ☰ Menu on 390px mobile",
      );
      assert.equal(
        part2.sizeHiddenMobile,
        true,
        "Desktop S/M/L card size selector must be hidden on mobile",
      );
      assert.equal(part2.mobileSingleRowCta, true, "All 5 mobile CTAs must sit on 1 single row");
      assert.equal(part2.noHorizontalOverflow, true);
      assert.ok(
        part2.mobDealerW >= 200,
        `Mobile Dealer pod must not collapse (got ${part2.mobDealerW}px)`,
      );
      assert.equal(part2.youBelowAiOnMobile, true);
      assert.match(part2.badBanner, /E_OVERLAY_KIND/);
      assert.deepEqual(errors, [], `Unexpected browser errors: ${errors.join("; ")}`);
    } finally {
      ws?.close();
      chrome?.kill("SIGKILL");
      server.close();
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });
});
