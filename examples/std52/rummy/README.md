# `examples/std52/rummy/` — Classic Rummy & *Remi Indonesia* (Web Worker `exert.wasm`)

Zero-dependency 52-card (`std52`) Rummy & Indonesian *Remi* showcase powered by `exert.wasm` inside an isolated Web Worker (`dealer.worker.js`) and `lmnop@0.6.1`.

## Highlights

* **Strictly `std52` (4 suits x 13 ranks):** Reuses the shared 17-symbol screen-first SVG sprite, `Corner` / `Split` faces, `Auto | Ivory | Obsidian` stock, `2-Color | 4-Color` Okabe-Ito CVD-friendly palette, and 4 theme-neutral RGBY versos (`Navy`, `Crimson`, `Emerald`, `Amber`) from `examples/std52/kit/`.
* **2P / 3P / 4P Edge-Hugging Compass Felt + Discrete Virtual-Ghost Fans + Full WAAPI FX:** 4P hugs West/North/East edges, 3P hugs Top-Left/Top-Right, 2P hugs Top-Center with live-verso `×N` hand badges; Stock + Discard (discrete integer `3..7`-slot window with tucked `z-index: 0` dashed ghost anchors for `±1` click/wheel/swipe stepping, arrows / `1-9` / `Enter`, and right-click confirm) hold dead center while Open Melds attach to each seat; persistent `.fx-layer` animations, watchable `1×` / `Fast` Auto playback, capability-gated `<kbd>` hints, and a responsive **Race to 500** leaderboard.
* **3-Way Fog of War + Per-Round SHA-256 Proof:** Stock, opponent hands, and buried discards (when Dig=Off) remain sealed in `dealer.worker.js`; AI seats receive strictly scoped views; rounds settle on close or stock exhaustion and reveal `seed:deck` for independent `SHA-256 VERIFIED`.
* **Composable JSONL Overlays (`OP_LOAD`):**
  * **Presets:** `Classic` (`base.jsonl` only) vs `Remi Indonesia` (`indo-scoring` + `ace-high-only` + `no-cross-band` + `wajib-turun` + `dasar-seri` + `no-middle-pick` + `no-rediscard` + `stack-dig`).
  * **Series First, 4 Aces = Series & Ace Discard Lock (`dasar-seri.jsonl`):** Open with a suited run or 4 Aces (60 pts; 3 Aces = Set only) before melding Sets, laying off (`E_NEED_PURE_SERI`), or discarding Aces (`E_NO_ACE_DISCARD_BEFORE_SERI`).
  * **No Cross-Band (`no-cross-band.jsonl`):** Number runs (`2..10`) and Court runs (`J-Q-K-A`) cannot cross (`9-10-J` -> `E_RUN_CROSS_BAND`).
  * **No Middle Pick (`no-middle-pick.jsonl`):** Targeted card from Discard must sit at a run edge or in a Set — direct middle melds like `J-[Q]-K` or `J-Q-[K]-A` fail with `E_NO_MIDDLE_PICK` (meld edge `J-Q-K` then lay off `A`). Enforces Wajib Turun (`E_MUST_MELD_EATEN`). Scooped cards above a buried target are unrestricted once the target melds.
  * **Strict Stack Digging (*Makan Tengah*, `Off | Strict`):** Digging `depth > 1` requires >= 2 cards already in hand to form a fresh meld with the buried target (`E_TARGET_UNMELDABLE`, `E_NEED_TWO_IN_HAND`, `E_DIG_MUST_MELD_HAND`).

## Run & Verify

```bash
make size
node examples/std52/rummy/run.mjs
node --test examples/std52/rummy/cdp.test.mjs
```

For public static hosting (`gunawan.wijaya.cc/exert/rummy/`), `exert-demos.tar.gz` stages `rummy/` (`index.html`, `dealer.worker.js`, `rules/*.jsonl`) sharing `/exert/exert.wasm`.
