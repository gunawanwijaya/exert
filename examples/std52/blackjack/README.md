# `examples/std52/blackjack` — Provably-Fair Casino Blackjack (Web Worker `exert.wasm`)

Interactive static web application powered by the unmodified **`exert v0.8.0` `exert.wasm`** running inside an isolated **`dealer.worker.js`** Web Worker and **`lmnop@0.6.1`** (`lmn`, `op`, `layar`, `davis/vis/graph`).

## What It Demonstrates

- **True Information-Set Fog of War (`dealer.worker.js`):** The shuffled 52-card deck, dealer hole card, and `exert.wasm` instance never leave the Web Worker until settlement. The UI thread and Basic-Strategy Bot only receive public cards, `commit_sha256`, and `OP_PROBE` action masks.
- **Per-Hand Web Crypto `SHA-256` Commit-Reveal:** Before cards are dealt, the Worker commits `SHA-256(seed:deck)` as a public `exert` fact. When the hand settles, `seed` and the ordered deck are revealed so the main browser thread independently re-hashes and displays **`SHA-256 VERIFIED ✓`**.
- **Integer-Cent Accounting:** Bankroll, chips (`$10`–`$100`), 2:1 Insurance, and 3:2 Blackjack payouts use exact integer cents with zero float drift.
- **5 Live House-Rule Overlays (`OP_LOAD`):** Swap between **Vegas Strip S17** (`base.jsonl`), **+ Downtown H17**, **+ Reno 9–11 Double**, **+ Euro No-Hole**, **+ No Surrender**, and negative **+ Bad Kind Clash** (`E_OVERLAY_KIND`) with live Canon SHA tracking.
- **Shared `examples/std52/kit/` UI & Cards:** Uses the unified 17-symbol SVG card sprite, `Corner` / `Split` faces, `Auto | Ivory | Obsidian` stock, Okabe-Ito `2-Color | 4-Color` palette, theme-neutral RGBY versos (`Navy`, `Crimson`, `Emerald`, `Amber`), consolidated `☰ Menu` (`kit/chrome.js`), and pointer-capability-gated `<kbd>` hints.

## Build, Verify & Preview

```sh
# 1. Bundle examples/std52/blackjack (index.html + dealer.worker.js + rules/*.jsonl)
make ui

# 2. Run Node WASM parity & 200-hand conservation + SHA-256 fuzzer
node examples/std52/blackjack/run.mjs

# 3. Run fail-closed headless Chromium CDP test (real Web Worker)
node --test examples/std52/blackjack/cdp.test.mjs

# 4. Serve locally (mirrors gunawan.wijaya.cc/exert/examples/std52/blackjack/)
python3 -m http.server 8080 --directory target/.cache/exert/bundle
# Open [http://127.0.0.1:8080/examples/std52/blackjack/](http://127.0.0.1:8080/examples/std52/blackjack/)
```
