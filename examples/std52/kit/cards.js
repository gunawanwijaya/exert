// @ts-check
import { lmn } from "lmnop/lmn";

export const CARD_SIZES = /** @type {const} */ ([
  { id: "s", label: "S", title: "Small (4.25rem)" },
  { id: "m", label: "M", title: "Medium (5.25rem)" },
  { id: "l", label: "L", title: "Large (6.5rem)" },
]);

export const CARD_VERSOS = /** @type {const} */ ([
  { id: "navy", label: "Navy" },
  { id: "crimson", label: "Crimson" },
  { id: "emerald", label: "Emerald" },
  { id: "amber", label: "Amber" },
]);

export const CARD_FACES = /** @type {const} */ ([
  {
    id: "corner",
    label: "Corner",
    title: "Dual TL+TR corners + lower squircle hero (overlap-safe)",
  },
  { id: "split", label: "Split", title: "Pure 5x4.5 Rank + 5x2.5 Suit split (safe gap)" },
]);

export const CARD_STOCKS = /** @type {const} */ ([
  { id: "auto", label: "Auto", title: "Follow Light (Ivory) / Dark (Obsidian) theme" },
  { id: "ivory", label: "Ivory", title: "Classic warm white stock" },
  { id: "obsidian", label: "Obsidian", title: "Dark obsidian stock for OLED / night play" },
]);

export const DECK_COLOR_MODES = /** @type {const} */ ([
  { id: "2", label: "2-Color", title: "Classic Red & Black/White" },
  { id: "4", label: "4-Color", title: "Distinct color per suit" },
]);

export const THEME_MODES = /** @type {const} */ ([
  { id: "light", label: "Light" },
  { id: "system", label: "System" },
  { id: "dark", label: "Dark" },
]);

export const SUIT_SYMBOL = /** @type {Record<string, string>} */ ({
  S: "♠",
  H: "♥",
  D: "♦",
  C: "♣",
});

const SVG_NS = "http://www.w3.org/2000/svg";
const SPRITE_ID = "std52-sprite";

/**
 * 17-symbol screen-first geometric vector sprite (100x100 viewBox).
 * All ranks share uniform visual weight & bounding box (condensed "10", zero system fonts).
 * All 4 suits are single closed silhouettes so knockout strokes render cleanly without inner seams.
 * @type {ReadonlyArray<readonly [string, string, string?]>}
 */
const SPRITE_PATHS = [
  ["std52-r-A", "M41 12 H59 L86 88 H68 L62 70 H38 L32 88 H14 Z M42 56 H58 L50 28 Z", "evenodd"],
  ["std52-r-K", "M20 12 H37 V43 L64 12 H85 L55 47 L87 88 H65 L43 58 L37 65 V88 H20 Z"],
  [
    "std52-r-Q",
    "M50 12 C72 12 85 26 85 48 C85 60 80 70 72 76 L85 88 L73 96 L59 83 C56 84 53 84 50 84 C28 84 15 70 15 48 C15 26 28 12 50 12 Z M50 27 C37 27 32 36 32 48 C32 60 37 69 50 69 C63 69 68 60 68 48 C68 36 63 27 50 27 Z",
    "evenodd",
  ],
  [
    "std52-r-J",
    "M55 12 H73 V59 C73 79 61 89 43 89 C27 89 17 80 15 65 L31 61 C32 69 36 74 44 74 C51 74 55 69 55 59 Z",
  ],
  [
    "std52-r-T",
    "M10 26 L23 12 H36 V88 H20 V31 L10 38 Z M69 12 C86 12 94 25 94 50 C94 75 86 88 69 88 C52 88 44 75 44 50 C44 25 52 12 69 12 Z M69 26 C61 26 58 34 58 50 C58 66 61 74 69 74 C77 74 80 66 80 50 C80 34 77 26 69 26 Z",
    "evenodd",
  ],
  [
    "std52-r-2",
    "M18 35 C18 19 31 12 50 12 C69 12 81 21 81 36 C81 48 74 56 59 65 L40 74 H82 V88 H18 V74 L48 56 C59 49 64 43 64 36 C64 29 58 25 49 25 C40 25 35 30 34 38 Z",
  ],
  [
    "std52-r-3",
    "M19 31 C21 18 33 12 50 12 C68 12 80 20 80 33 C80 42 74 47 64 49 C76 51 83 58 83 68 C83 81 70 89 49 89 C31 89 19 82 17 69 L34 66 C35 72 41 75 50 75 C59 75 65 71 65 65 C65 59 59 55 48 55 H40 V43 H48 C58 43 63 39 63 34 C63 28 58 25 49 25 C41 25 36 28 35 34 Z",
  ],
  [
    "std52-r-4",
    "M55 12 H73 V59 H85 V73 H73 V88 H56 V73 H14 V59 L55 12 Z M56 32 L33 59 H56 Z",
    "evenodd",
  ],
  [
    "std52-r-5",
    "M23 12 H79 V26 H39 L37 42 C41 39 47 37 54 37 C72 37 83 47 83 62 C83 78 70 89 49 89 C32 89 20 82 17 69 L34 65 C36 72 41 75 49 75 C59 75 66 70 66 62 C66 54 59 49 49 49 C42 49 38 51 34 55 L20 51 Z",
  ],
  [
    "std52-r-6",
    "M66 28 C64 25 59 24 53 24 C40 24 35 34 34 45 C39 40 46 38 54 38 C72 38 83 48 83 63 C83 78 70 89 51 89 C29 89 17 75 17 52 C17 26 30 12 53 12 C68 12 78 18 81 26 Z M51 50 C42 50 36 55 36 63 C36 71 42 76 51 76 C60 76 66 71 66 63 C66 55 60 50 51 50 Z",
    "evenodd",
  ],
  ["std52-r-7", "M18 12 H83 V25 L49 88 H30 L63 27 H18 Z"],
  [
    "std52-r-8",
    "M50 12 C69 12 80 20 80 32 C80 41 74 46 66 49 C76 52 83 58 83 68 C83 81 70 89 50 89 C30 89 17 81 17 68 C17 58 24 52 34 49 C26 46 20 41 20 32 C20 20 31 12 50 12 Z M50 24 C41 24 36 28 36 33 C36 39 41 43 50 43 C59 43 64 39 64 33 C64 28 59 24 50 24 Z M50 55 C40 55 34 60 34 66 C34 72 40 76 50 76 C60 76 66 72 66 66 C66 60 60 55 50 55 Z",
    "evenodd",
  ],
  [
    "std52-r-9",
    "M34 72 C36 75 41 76 47 76 C60 76 65 66 66 55 C61 60 54 62 46 62 C28 62 17 52 17 37 C17 22 30 12 49 12 C71 12 83 25 83 48 C83 74 70 89 47 89 C32 89 22 83 19 74 Z M49 24 C40 24 34 29 34 37 C34 45 40 50 49 50 C58 50 64 45 64 37 C64 29 58 24 49 24 Z",
    "evenodd",
  ],
  [
    "std52-s-S",
    "M50 8 C50 8 14 42 14 62 C14 75 24 82 35 82 C42 82 47 78 49 74 C48 82 44 88 34 92 H66 C56 88 52 82 51 74 C53 78 58 82 65 82 C76 82 86 75 86 62 C86 42 50 8 50 8 Z",
  ],
  [
    "std52-s-H",
    "M50 90 C50 90 12 63 12 37 C12 21 24 11 37 11 C44 11 48 15 50 20 C52 15 56 11 63 11 C76 11 88 21 88 37 C88 63 50 90 50 90 Z",
  ],
  ["std52-s-D", "M50 8 L86 50 L50 92 L14 50 Z"],
  [
    "std52-s-C",
    "M50 11 C61 11 69 20 69 30 C69 35 67 39 64 42 C66 41 69 40 72 40 C82 40 90 48 90 58 C90 68 82 76 72 76 C64 76 58 72 55 66 C54 77 58 86 67 92 H33 C42 86 46 77 45 66 C42 72 36 76 28 76 C18 76 10 68 10 58 C10 48 18 40 28 40 C31 40 34 41 36 42 C33 39 31 35 31 30 C31 20 39 11 50 11 Z",
  ],
];

/** Lazily inject the shared 17-symbol SVG sprite once into document.body. */
export function ensureCardSprite() {
  if (typeof document === "undefined" || !document.body) return;
  if (document.getElementById(SPRITE_ID)) return;

  const svg = document.createElementNS(SVG_NS, "svg");
  svg.id = SPRITE_ID;
  svg.setAttribute("aria-hidden", "true");
  svg.style.cssText = "position:absolute;width:0;height:0;overflow:hidden;pointer-events:none;";

  for (const [id, d, fillRule] of SPRITE_PATHS) {
    const sym = document.createElementNS(SVG_NS, "symbol");
    sym.id = id;
    sym.setAttribute("viewBox", "0 0 100 100");
    const path = document.createElementNS(SVG_NS, "path");
    path.setAttribute("d", d);
    if (fillRule) path.setAttribute("fill-rule", fillRule);
    sym.appendChild(path);
    svg.appendChild(sym);
  }
  document.body.prepend(svg);
}

/**
 * Create a namespaced SVG <use> glyph referencing the shared sprite.
 * @param {string} symbolId
 * @param {string} cls
 */
function svgGlyph(symbolId, cls) {
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 100 100");
  svg.setAttribute("class", cls);
  svg.setAttribute("aria-hidden", "true");
  const use = document.createElementNS(SVG_NS, "use");
  use.setAttribute("href", `#${symbolId}`);
  svg.appendChild(use);
  return svg;
}

/**
 * Resolve & apply theme, card stock, card face, verso, and deck color attributes on :root.
 * @param {{
 *   themeMode?: "light" | "system" | "dark",
 *   cardStock?: "auto" | "ivory" | "obsidian",
 *   cardFace?: "corner" | "split",
 *   cardVerso?: "navy" | "crimson" | "emerald" | "amber",
 *   deckColors?: "2" | "4",
 * }} opts
 * @returns {{ resolvedTheme: "light" | "dark", resolvedStock: "ivory" | "obsidian" }}
 */
export function applyDeckAttrs(opts) {
  const prefersDark =
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-color-scheme: dark)").matches;

  const themeMode = opts.themeMode ?? "dark";
  /** @type {"light" | "dark"} */
  const resolvedTheme = themeMode === "system" ? (prefersDark ? "dark" : "light") : themeMode;

  const stockMode = opts.cardStock ?? "auto";
  /** @type {"ivory" | "obsidian"} */
  const resolvedStock =
    stockMode === "auto" ? (resolvedTheme === "dark" ? "obsidian" : "ivory") : stockMode;

  if (typeof document !== "undefined") {
    const el = document.documentElement;
    el.setAttribute("data-theme", resolvedTheme);
    el.setAttribute("data-card-stock", resolvedStock);
    if (opts.cardFace) el.setAttribute("data-card-face", opts.cardFace);
    if (opts.cardVerso) el.setAttribute("data-card-verso", opts.cardVerso);
    if (opts.deckColors) el.setAttribute("data-deck-colors", opts.deckColors);
  }

  return { resolvedTheme, resolvedStock };
}

/**
 * @param {string} [storageKey]
 * @returns {{
 *   themeMode?: "light" | "system" | "dark",
 *   cardStock?: "auto" | "ivory" | "obsidian",
 *   cardFace?: "corner" | "split",
 *   deckColors?: "2" | "4",
 * } | null}
 */
export function loadDeckPrefs(storageKey = "std52_deck_prefs_v1") {
  try {
    const raw = window.localStorage.getItem(storageKey);
    if (!raw) return null;
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" ? parsed : null;
  } catch {
    return null;
  }
}

/**
 * @param {{
 *   themeMode: "light" | "system" | "dark",
 *   cardStock: "auto" | "ivory" | "obsidian",
 *   cardFace: "corner" | "split",
 *   deckColors: "2" | "4",
 * }} prefs
 * @param {string} [storageKey]
 */
export function saveDeckPrefs(prefs, storageKey = "std52_deck_prefs_v1") {
  try {
    window.localStorage.setItem(storageKey, JSON.stringify(prefs));
  } catch {
    // ignore storage quota / private mode
  }
}

/** @param {string} [storageKey] */
export function clearDeckPrefs(storageKey = "std52_deck_prefs_v1") {
  try {
    window.localStorage.removeItem(storageKey);
  } catch {
    // ignore
  }
}

/** Multi-motif SVG emblem switched cleanly via :root[data-card-verso] or [data-verso-preview]. */
export function versoMotifSvg() {
  return lmn(
    "svg",
    { viewBox: "0 0 32 32", class: "verso-motif-svg", fill: "none", "aria-hidden": "true" },
    [
      lmn("g", { class: "vm vm-navy" }, [
        lmn("polygon", {
          points: "23.4,8.6 18.4,16 23.4,23.4 16,18.4 8.6,23.4 13.6,16 8.6,8.6 16,13.6",
          fill: "rgba(229, 193, 101, 0.34)",
          stroke: "#e5c165",
          "stroke-width": 0.9,
          "stroke-linejoin": "round",
        }),
        lmn("polygon", {
          points: "16,2.5 18.2,13.8 29.5,16 18.2,18.2 16,29.5 13.8,18.2 2.5,16 13.8,13.8",
          fill: "#e5c165",
        }),
        lmn("circle", { cx: 16, cy: 16, r: 2.1, fill: "#132647" }),
      ]),
      lmn("g", { class: "vm vm-crimson" }, [
        lmn("polygon", {
          points: "16,3 28,16 16,29 4,16",
          stroke: "#f6d57a",
          "stroke-width": 1.4,
          fill: "rgba(246, 213, 122, 0.16)",
        }),
        lmn("polygon", {
          points: "16,8 23,16 16,24 9,16",
          stroke: "#f6d57a",
          "stroke-width": 1.1,
          fill: "#f6d57a",
        }),
        lmn("polygon", { points: "16,12 19.5,16 16,20 12.5,16", fill: "#5c111e" }),
      ]),
      lmn("g", { class: "vm vm-emerald" }, [
        lmn("circle", {
          cx: 16,
          cy: 16,
          r: 11,
          stroke: "#e2f1e8",
          "stroke-width": 1.2,
          "stroke-dasharray": "2 2",
        }),
        lmn("circle", { cx: 16, cy: 16, r: 6.5, stroke: "#e5c165", "stroke-width": 1.2 }),
        lmn("path", { d: "M16 4v24M4 16h24", stroke: "#e2f1e8", "stroke-width": 1.1 }),
        lmn("circle", { cx: 16, cy: 16, r: 2.6, fill: "#e5c165" }),
      ]),
      lmn("g", { class: "vm vm-amber" }, [
        lmn("polygon", {
          points: "11,4 21,4 28,11 28,21 21,28 11,28 4,21 4,11",
          stroke: "#fff4d2",
          "stroke-width": 1.35,
          fill: "rgba(255, 244, 210, 0.14)",
        }),
        lmn("polygon", {
          points: "16,8 24,16 16,24 8,16",
          stroke: "#fff4d2",
          "stroke-width": 1.25,
          fill: "rgba(255, 244, 210, 0.22)",
        }),
        lmn("circle", { cx: 16, cy: 16, r: 2.5, fill: "#fff4d2" }),
      ]),
    ],
  );
}

/**
 * Populate unified screen-first SVG card front (both Corner+Hero and Split faces).
 * Switched live via :root[data-card-face="corner"|"split"] with zero DOM rebuild.
 * @param {HTMLElement} frontEl
 * @param {string} code
 */
export function paintCardFront(frontEl, code) {
  ensureCardSprite();

  const rawRank = code[0] ?? "A";
  const suitKey = code[1] ?? "S";
  const rankId = `std52-r-${rawRank}`;
  const suitId = `std52-s-${suitKey}`;
  const isRed = suitKey === "H" || suitKey === "D";
  const isCourt = rawRank === "J" || rawRank === "Q" || rawRank === "K";
  const isAce = rawRank === "A";
  const tier = isAce ? "ace" : isCourt ? "court" : "num";

  frontEl.dataset.suit = suitKey;
  frontEl.dataset.rank = rawRank;
  frontEl.dataset.tier = tier;
  frontEl.className = [
    "card-face card-front",
    isRed ? "is-red" : "is-blk",
    isCourt ? "is-court" : "",
    isAce ? "is-ace" : "",
  ]
    .filter(Boolean)
    .join(" ");

  const cornerIdx = (/** @type {string} */ sideCls) =>
    lmn("span", { class: `cf-idx ${sideCls}` }, [
      svgGlyph(rankId, "cf-r-svg"),
      svgGlyph(suitId, "cf-s-svg"),
    ]);

  const cornerHeroFace = lmn("div", { class: "cf-corner-face" }, [
    lmn("div", { class: "cf-top-row" }, [cornerIdx("is-tl"), cornerIdx("is-tr")]),
    lmn("div", { class: "cf-hero-box" }, [
      svgGlyph(suitId, "cf-hero-suit"),
      svgGlyph(rankId, "cf-hero-rank"),
    ]),
  ]);

  const splitFace = lmn("div", { class: "cf-split-face" }, [
    lmn("div", { class: "cf-split-frame" }, [
      lmn("div", { class: "cf-split-top" }, [svgGlyph(rankId, "cf-split-rank")]),
      lmn("div", { class: "cf-split-bot" }, [svgGlyph(suitId, "cf-split-suit")]),
    ]),
  ]);

  frontEl.replaceChildren(cornerHeroFace, splitFace);
}

/**
 * Render stock-aware card-back (verso). Unpeekable state is implicit in the sealed verso.
 * @param {boolean} [_sealed]
 */
export function createVersoFace(_sealed = false) {
  return lmn("div", { class: "card-face card-back" }, [
    lmn("div", { class: "verso-frame" }, [lmn("div", { class: "verso-motif" }, [versoMotifSvg()])]),
  ]);
}

/**
 * Render a 1:1 card-sized sealed verso stack with a live ×N card-count pill.
 * Scales automatically with `--card-w` (Size: S | M | L).
 * @param {number} count
 * @param {string} [extraClass]
 * @param {string} [title]
 */
export function createVersoCountCard(
  count,
  extraClass = "",
  title = "Cards in hand (sealed in dealer.worker.js)",
) {
  return lmn(
    "div",
    {
      class: `verso-count-card ${extraClass}`.trim(),
      title,
    },
    [createVersoFace(), lmn("span", { class: "verso-count-badge opp-card-num" }, `×${count}`)],
  );
}

const MINI_SUIT_GLYPH = /** @type {Record<string, string>} */ ({
  S: "♠",
  H: "♥",
  D: "♦",
  C: "♣",
});

/**
 * Format a 2-char std52 wire code (e.g. "TC") into human text ("10♣").
 * @param {string} code
 */
export function formatCardLabel(code) {
  const c = String(code ?? "").trim();
  if (c.length < 2) return c;
  const r = c[0] === "T" ? "10" : c[0];
  return `${r}${MINI_SUIT_GLYPH[c[1]] ?? c[1]}`;
}

/**
 * Render an inline colored mini card badge ([10♣], [Q♥]).
 * @param {string} code
 */
export function renderCardBadge(code) {
  const c = String(code ?? "").trim();
  if (c.length < 2) return lmn("span", { class: "card-mini is-blk" }, c);
  const r = c[0] === "T" ? "10" : c[0];
  const suit = c[1];
  const sym = MINI_SUIT_GLYPH[suit] ?? suit;
  const isRed = suit === "H" || suit === "D";
  return lmn(
    "span",
    {
      class: `card-mini ${isRed ? "is-red" : "is-blk"}`,
      "data-card-badge": c,
      "data-suit": suit,
    },
    [r, lmn("span", { class: "cm-suit" }, sym)],
  );
}

/**
 * Convert plain text containing std52 wire codes (e.g. "Hit TC · Bust") into inline nodes with colored badges.
 * @param {string} text
 * @returns {Array<string | HTMLElement>}
 */
export function renderCardText(text) {
  const raw = String(text ?? "");
  const parts = raw.split(/\b([A2-9TJQK][SHDC])\b/g);
  /** @type {Array<string | HTMLElement>} */
  const out = [];
  for (let i = 0; i < parts.length; i += 1) {
    const part = parts[i];
    if (!part) continue;
    if (i % 2 === 1) out.push(renderCardBadge(part));
    else out.push(part);
  }
  return out;
}

/**
 * Create a 2-sided 3D flippable playing card.
 * @param {string} code
 * @param {"lg" | "sm"} size
 * @param {number} handCounter
 * @param {boolean} startFaceDown
 */
export function createCardEl(code, size, handCounter, startFaceDown) {
  const isHidden = code === "??";
  const frontEl = lmn("div", { class: "card-face card-front" });
  if (!isHidden) paintCardFront(frontEl, code);

  const revealedNow = !isHidden && !startFaceDown;
  return lmn(
    "div",
    {
      class: `bj-card is-${size} ${revealedNow ? "is-revealed" : ""}`,
      "data-card": isHidden ? "hidden" : code,
      "data-hand": String(handCounter),
      title: isHidden ? "Face-down card (sealed in dealer.worker.js)" : formatCardLabel(code),
    },
    [lmn("div", { class: "card-inner" }, [createVersoFace(), frontEl])],
  );
}

/**
 * Render stitched dashed placeholder slots so hands keep exact height before deal.
 * @param {"lg" | "sm"} size
 * @param {number} [count]
 */
export function renderEmptyPlaceholders(size, count = 2) {
  return Array.from({ length: count }, (_, idx) =>
    lmn("div", { class: `card-slot is-${size}`, "data-slot": String(idx), "aria-hidden": "true" }, [
      lmn("span", { class: "slot-mark" }, "◇"),
    ]),
  );
}

/**
 * Zero-flash synchronous FLIP Deck -> Land -> Flip via Web Animations API.
 * @param {HTMLElement} cardEl
 * @param {HTMLElement} originEl
 * @param {{ delayMs: number, revealOnLand: boolean, reducedMotion: boolean }} opts
 */
export function flyCardFromOrigin(cardEl, originEl, opts) {
  const { delayMs, revealOnLand, reducedMotion } = opts;
  const onLand = () => {
    if (!cardEl.isConnected) return;
    if (revealOnLand) cardEl.classList.add("is-revealed");
  };

  if (typeof cardEl.animate !== "function") {
    onLand();
    return;
  }

  if (reducedMotion) {
    const anim = cardEl.animate([{ opacity: 0 }, { opacity: 1 }], {
      duration: 180,
      delay: delayMs,
      easing: "ease-out",
      fill: "backwards",
    });
    anim.onfinish = onLand;
    return;
  }

  const targetRect = cardEl.getBoundingClientRect();
  const originRect = originEl.getBoundingClientRect();
  const hasOrigin = originRect.width > 4 && originRect.height > 4 && targetRect.width > 4;
  const dx = hasOrigin
    ? Math.round(originRect.left + originRect.width / 2 - (targetRect.left + targetRect.width / 2))
    : 140;
  const dy = hasOrigin
    ? Math.round(originRect.top + originRect.height / 2 - (targetRect.top + targetRect.height / 2))
    : -120;

  cardEl.style.zIndex = "8";
  const anim = cardEl.animate(
    [
      { opacity: 0, transform: `translate3d(${dx}px, ${dy}px, 0) scale(0.84) rotate(-8deg)` },
      {
        opacity: 1,
        offset: 0.12,
        transform: `translate3d(${Math.round(dx * 0.88)}px, ${Math.round(dy * 0.88)}px, 0) scale(0.88) rotate(-6deg)`,
      },
      { opacity: 1, transform: "translate3d(0, 0, 0) scale(1) rotate(0deg)" },
    ],
    {
      duration: 340,
      delay: delayMs,
      easing: "cubic-bezier(0.22, 0.9, 0.28, 1)",
      fill: "backwards",
    },
  );

  setTimeout(() => {
    if (!originEl.isConnected) return;
    originEl.animate(
      [
        { transform: "translate(0, 0) scale(1)" },
        { transform: "translate(-2px, 2px) scale(0.96)", offset: 0.45 },
        { transform: "translate(0, 0) scale(1)" },
      ],
      { duration: 190, easing: "ease-out" },
    );
  }, delayMs);

  anim.onfinish = () => {
    cardEl.style.zIndex = "";
    onLand();
  };
}

/**
 * Keyed card-row synchronizer with stitched placeholders, synchronous WAAPI flight, and zero flicker.
 * @param {HTMLElement} rowEl
 * @param {string[]} cards
 * @param {{
 *   size: "lg" | "sm",
 *   handCounter: number,
 *   baseStaggerIdx: number,
 *   staggerStepMs: number,
 *   stride: number,
 *   shoeEl: HTMLElement,
 *   reducedMotion: boolean,
 *   placeholderCount?: number,
 * }} opts
 */
export function syncCardRow(rowEl, cards, opts) {
  const {
    size,
    handCounter,
    baseStaggerIdx,
    staggerStepMs,
    stride,
    shoeEl,
    reducedMotion,
    placeholderCount = 2,
  } = opts;

  rowEl.classList.toggle("has-many", cards.length >= 3);

  if (cards.length === 0) {
    if (!rowEl.querySelector(".card-slot")) {
      rowEl.replaceChildren(...renderEmptyPlaceholders(size, placeholderCount));
    }
    return;
  }

  const firstEl = /** @type {HTMLElement | null} */ (rowEl.firstElementChild);
  if (
    !firstEl ||
    firstEl.classList.contains("card-slot") ||
    firstEl.dataset.hand !== String(handCounter)
  ) {
    rowEl.replaceChildren();
  }

  for (let i = 0; i < cards.length; i += 1) {
    const code = cards[i];
    const isHidden = code === "??";
    const existing = /** @type {HTMLElement | null} */ (rowEl.children[i] ?? null);

    if (existing && existing.dataset.hand === String(handCounter)) {
      const prevCode = existing.dataset.card ?? "";
      if ((isHidden && prevCode === "hidden") || (!isHidden && prevCode === code)) {
        existing.classList.toggle("is-lg", size === "lg");
        existing.classList.toggle("is-sm", size === "sm");
        continue;
      }
      if (!isHidden && prevCode === "hidden") {
        const frontEl = /** @type {HTMLElement | null} */ (existing.querySelector(".card-front"));
        if (frontEl) paintCardFront(frontEl, code);
        existing.dataset.card = code;
        existing.title = code;
        existing.classList.add("is-revealed");
        continue;
      }
    }

    const dealSlot = i < 2 ? baseStaggerIdx + i * stride : 0;
    const delayMs = i < 2 && staggerStepMs > 0 ? dealSlot * staggerStepMs : 0;
    const fresh = createCardEl(code, size, handCounter, true);
    if (existing) rowEl.replaceChild(fresh, existing);
    else rowEl.appendChild(fresh);
    flyCardFromOrigin(fresh, shoeEl, { delayMs, revealOnLand: !isHidden, reducedMotion });
  }

  while (rowEl.children.length > cards.length) {
    rowEl.lastElementChild?.remove();
  }
}

/** @param {string} code */
export function renderStaticMiniCard(code) {
  return createCardEl(code, "sm", 0, false);
}

/**
 * Render inline titled Deck Appearance controls (Size, Stock, Face, Colors, Back).
 * Shared by Rummy's expanded ☰ Menu and Blackjack's Deck Popover.
 * @param {{
 *   cardSize: "s" | "m" | "l",
 *   cardVerso: "navy" | "crimson" | "emerald" | "amber",
 *   cardStock?: "auto" | "ivory" | "obsidian",
 *   cardFace?: "corner" | "split",
 *   deckColors?: "2" | "4",
 *   onSize: (sz: "s" | "m" | "l") => void,
 *   onVerso: (v: "navy" | "crimson" | "emerald" | "amber") => void,
 *   onStock?: (s: "auto" | "ivory" | "obsidian") => void,
 *   onFace?: (f: "corner" | "split") => void,
 *   onColors?: (c: "2" | "4") => void,
 * }} cfg
 */
export function renderDeckControls(cfg) {
  /** @type {HTMLElement[]} */
  const rows = [];

  if (cfg.onStock) {
    const onStock = cfg.onStock;
    rows.push(
      lmn("div", { class: "deck-ctrl-row" }, [
        lmn("span", { class: "deck-ctrl-lbl" }, "Card"),
        lmn(
          "div",
          { class: "seg-group deck-seg-ctrl" },
          CARD_STOCKS.map((st) =>
            lmn(
              "button",
              {
                type: "button",
                class: `seg-btn ${(cfg.cardStock ?? "auto") === st.id ? "is-active" : ""}`,
                "data-set-stock": st.id,
                title: st.title,
                do: ({ on }) => on("click", () => onStock(st.id)),
              },
              st.label,
            ),
          ),
        ),
      ]),
    );
  }

  if (cfg.onFace) {
    const onFace = cfg.onFace;
    rows.push(
      lmn("div", { class: "deck-ctrl-row" }, [
        lmn("span", { class: "deck-ctrl-lbl" }, "Face"),
        lmn(
          "div",
          { class: "seg-group deck-seg-ctrl" },
          CARD_FACES.map((fc) =>
            lmn(
              "button",
              {
                type: "button",
                class: `seg-btn ${(cfg.cardFace ?? "corner") === fc.id ? "is-active" : ""}`,
                "data-set-face": fc.id,
                title: fc.title,
                do: ({ on }) => on("click", () => onFace(fc.id)),
              },
              fc.label,
            ),
          ),
        ),
      ]),
    );
  }

  if (cfg.onColors) {
    const onColors = cfg.onColors;
    rows.push(
      lmn("div", { class: "deck-ctrl-row" }, [
        lmn("span", { class: "deck-ctrl-lbl" }, "Colors"),
        lmn(
          "div",
          { class: "seg-group deck-seg-ctrl" },
          DECK_COLOR_MODES.map((cm) =>
            lmn(
              "button",
              {
                type: "button",
                class: `seg-btn ${(cfg.deckColors ?? "2") === cm.id ? "is-active" : ""}`,
                "data-set-colors": cm.id,
                title: cm.title,
                do: ({ on }) => on("click", () => onColors(cm.id)),
              },
              cm.label,
            ),
          ),
        ),
      ]),
    );
  }

  rows.push(
    lmn("div", { class: "deck-ctrl-row deck-size-sec", "data-ref": "deckSizeSec" }, [
      lmn("span", { class: "deck-ctrl-lbl" }, "Size"),
      lmn(
        "div",
        { class: "seg-group deck-seg-ctrl deck-size-group" },
        CARD_SIZES.map((sz) =>
          lmn(
            "button",
            {
              type: "button",
              class: `seg-btn ${cfg.cardSize === sz.id ? "is-active" : ""}`,
              "data-set-size": sz.id,
              title: sz.title,
              do: ({ on }) => on("click", () => cfg.onSize(sz.id)),
            },
            sz.label,
          ),
        ),
      ),
    ]),
  );

  rows.push(
    lmn("div", { class: "deck-verso-sec" }, [
      lmn("div", { class: "deck-ctrl-lbl" }, "Back"),
      lmn(
        "div",
        { class: "verso-grid" },
        CARD_VERSOS.map((v) =>
          lmn(
            "button",
            {
              type: "button",
              class: `verso-opt ${cfg.cardVerso === v.id ? "is-active" : ""}`,
              "data-set-verso": v.id,
              "data-verso-preview": v.id,
              do: ({ on }) => on("click", () => cfg.onVerso(v.id)),
            },
            [
              lmn("span", { class: "verso-swatch" }, [createVersoFace(false)]),
              lmn("span", { class: "verso-opt-lbl" }, v.label),
            ],
          ),
        ),
      ),
    ]),
  );

  return rows;
}
