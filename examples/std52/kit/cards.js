// @ts-check
import { lmn } from "lmnop/lmn";

export const CARD_SIZES = /** @type {const} */ ([
  { id: "s", label: "S", title: "Compact (Bold Rank + Suit)" },
  { id: "m", label: "M", title: "Standard Table Size (Pip Grids)" },
  { id: "l", label: "L", title: "Large Table Presence" },
]);

export const CARD_VERSOS = /** @type {const} */ ([
  { id: "navy", label: "Royal Navy" },
  { id: "crimson", label: "Crimson" },
  { id: "emerald", label: "Emerald" },
  { id: "obsidian", label: "Obsidian" },
]);

export const SUIT_SYMBOL = /** @type {Record<string, string>} */ ({
  S: "♠",
  H: "♥",
  D: "♦",
  C: "♣",
});

/**
 * Authentic symmetric playing-card pip coordinates [x%, y%, inverted?] for ranks 2..10.
 * Placed inside .pip-field (clear of stacked vertical corner indices).
 * @type {Record<string, ReadonlyArray<readonly [number, number, boolean?]>>}
 */
const PIP_COORDS = {
  2: [
    [50, 14],
    [50, 86, true],
  ],
  3: [
    [50, 14],
    [50, 50],
    [50, 86, true],
  ],
  4: [
    [22, 14],
    [78, 14],
    [22, 86, true],
    [78, 86, true],
  ],
  5: [
    [22, 14],
    [78, 14],
    [50, 50],
    [22, 86, true],
    [78, 86, true],
  ],
  6: [
    [22, 14],
    [78, 14],
    [22, 50],
    [78, 50],
    [22, 86, true],
    [78, 86, true],
  ],
  7: [
    [22, 14],
    [78, 14],
    [50, 32],
    [22, 50],
    [78, 50],
    [22, 86, true],
    [78, 86, true],
  ],
  8: [
    [22, 14],
    [78, 14],
    [50, 32],
    [22, 50],
    [78, 50],
    [50, 68, true],
    [22, 86, true],
    [78, 86, true],
  ],
  9: [
    [22, 12],
    [78, 12],
    [22, 37],
    [78, 37],
    [50, 50],
    [22, 63, true],
    [78, 63, true],
    [22, 88, true],
    [78, 88, true],
  ],
  T: [
    [22, 12],
    [78, 12],
    [50, 25],
    [22, 37],
    [78, 37],
    [22, 63, true],
    [78, 63, true],
    [50, 75, true],
    [22, 88, true],
    [78, 88, true],
  ],
};

/** Multi-motif SVG emblem switched cleanly via :root[data-card-verso] or [data-verso-preview]. */
export function versoMotifSvg() {
  return lmn(
    "svg",
    { viewBox: "0 0 32 32", class: "verso-motif-svg", fill: "none", "aria-hidden": "true" },
    [
      // 1. Royal Navy: 8-point compass star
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
      // 2. Crimson: Double-diamond gold crest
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
      // 3. Emerald: Ivory compass rosette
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
      // 4. Obsidian: Geometric octagon medallion
      lmn("g", { class: "vm vm-obsidian" }, [
        lmn("polygon", {
          points: "11,4 21,4 28,11 28,21 21,28 11,28 4,21 4,11",
          stroke: "#e5c165",
          "stroke-width": 1.3,
          fill: "rgba(229, 193, 101, 0.1)",
        }),
        lmn("polygon", {
          points: "16,8 24,16 16,24 8,16",
          stroke: "#e5c165",
          "stroke-width": 1.2,
        }),
        lmn("circle", { cx: 16, cy: 16, r: 2.4, fill: "#e5c165" }),
      ]),
    ],
  );
}

/** Crisp heraldic inline SVG for Court Cards (J = Shield, Q = Coronet, K = Royal Crown). @param {string} rank */
function courtEmblemSvg(rank) {
  const props = { viewBox: "0 0 28 28", class: "court-svg", fill: "none", "aria-hidden": "true" };
  if (rank === "K") {
    return lmn("svg", props, [
      lmn("path", {
        d: "M4 20L6 9l5 5 3-7 3 7 5-5 2 11H4z",
        fill: "currentColor",
        stroke: "#b8891e",
        "stroke-width": 1.3,
        "stroke-linejoin": "round",
      }),
      lmn("rect", { x: 4.5, y: 21, width: 19, height: 2.6, rx: 1, fill: "#b8891e" }),
      lmn("circle", { cx: 14, cy: 5.5, r: 1.5, fill: "#b8891e" }),
    ]);
  }
  if (rank === "Q") {
    return lmn("svg", props, [
      lmn("path", {
        d: "M14 4.5c2.3 3.2 2.3 6.8 0 10-2.3-3.2-2.3-6.8 0-10z",
        fill: "currentColor",
      }),
      lmn("path", {
        d: "M14 14.5c-3.5-4.5-8.5-3.5-8.5.5 0 2.5 2.4 4 5.5 3.5M14 14.5c3.5-4.5 8.5-3.5 8.5.5 0 2.5-2.4 4-5.5 3.5",
        stroke: "currentColor",
        "stroke-width": 2,
        "stroke-linecap": "round",
      }),
      lmn("rect", { x: 7, y: 19, width: 14, height: 2.6, rx: 1.2, fill: "#b8891e" }),
      lmn("path", {
        d: "M14 21.5v3",
        stroke: "#b8891e",
        "stroke-width": 2,
        "stroke-linecap": "round",
      }),
    ]);
  }
  return lmn("svg", props, [
    lmn("path", {
      d: "M14 4l8 3v6.5c0 4.6-3.2 8.2-8 10-4.8-1.8-8-5.4-8-10V7l8-3z",
      fill: "rgba(184, 137, 30, 0.16)",
      stroke: "currentColor",
      "stroke-width": 1.7,
      "stroke-linejoin": "round",
    }),
    lmn("path", { d: "M14 6.5v14M8.5 12h11", stroke: "#b8891e", "stroke-width": 1.5 }),
  ]);
}

/**
 * Populate front-face content on a 3D flippable playing card:
 * - Vertical stacked corner indices (rank above suit).
 * - Authentic symmetric pip grids for 2..10, oversized Ace pip, two-tone framed Court Cards (J/Q/K).
 * - Compact Rank+Suit face shown automatically on Mobile, Split, Mini cards, and Desktop Size S.
 * @param {HTMLElement} frontEl
 * @param {string} code
 */
export function paintCardFront(frontEl, code) {
  const rawRank = code[0] ?? "A";
  const rank = rawRank === "T" ? "10" : rawRank;
  const suitKey = code[1] ?? "S";
  const sym = SUIT_SYMBOL[suitKey] ?? suitKey;
  const isRed = suitKey === "H" || suitKey === "D";
  const isCourt = rawRank === "J" || rawRank === "Q" || rawRank === "K";
  const isAce = rawRank === "A";

  frontEl.className = [
    "card-face card-front",
    isRed ? "is-red" : "is-blk",
    isCourt ? "is-court" : "",
    isAce ? "is-ace" : "",
  ]
    .filter(Boolean)
    .join(" ");

  const corner = (/** @type {boolean} */ br) =>
    lmn("span", { class: `card-corner ${br ? "is-br" : ""}` }, [
      lmn("span", { class: "cc-r" }, rank),
      lmn("span", { class: "cc-s" }, sym),
    ]);

  let centerArt;
  if (isCourt) {
    centerArt = lmn("div", { class: "court-frame" }, [
      courtEmblemSvg(rawRank),
      lmn("span", { class: "court-pip" }, sym),
    ]);
  } else if (isAce) {
    centerArt = lmn("span", { class: "card-center-suit is-ace-pip" }, sym);
  } else {
    const coords = PIP_COORDS[rawRank];
    if (coords) {
      const isDense = rawRank === "9" || rawRank === "T";
      centerArt = lmn(
        "div",
        { class: `pip-field ${isDense ? "is-dense" : ""}`, "data-pips": String(coords.length) },
        coords.map(([x, y, inv]) =>
          lmn(
            "span",
            {
              class: `pip ${inv ? "is-inv" : ""}`,
              style: `left:${x}%;top:${y}%`,
            },
            sym,
          ),
        ),
      );
    } else {
      centerArt = lmn("span", { class: "card-center-suit" }, sym);
    }
  }

  frontEl.replaceChildren(
    corner(false),
    centerArt,
    corner(true),
    lmn("span", { class: `card-compact ${isCourt ? "is-court-compact" : ""}` }, [
      lmn("span", { class: "cc-rank" }, rank),
      lmn("span", { class: "cc-suit" }, sym),
    ]),
  );
}

/**
 * Render refined card-back (verso).
 * @param {boolean} showFowTag
 */
export function createVersoFace(showFowTag) {
  return lmn("div", { class: "card-face card-back" }, [
    lmn("div", { class: "verso-frame" }, [
      lmn("div", { class: "verso-motif" }, [versoMotifSvg()]),
      showFowTag ? lmn("span", { class: "verso-fow" }, "FoW") : "",
    ]),
  ]);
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
      title: isHidden ? "Sealed inside dealer.worker.js (Fog of War)" : code,
    },
    [lmn("div", { class: "card-inner" }, [createVersoFace(isHidden), frontEl])],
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
 * Starts synchronously before first paint (never flashes at landing slot),
 * auto-cleans on finish (never replays on DOM updates), and flips strictly in `anim.onfinish`.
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
 * Render the Deck Appearance popover body (Desktop S/M/L + 4 Verso swatches).
 * @param {{
 *   cardSize: "s" | "m" | "l",
 *   cardVerso: "navy" | "crimson" | "emerald" | "obsidian",
 *   onSize: (sz: "s" | "m" | "l") => void,
 *   onVerso: (v: "navy" | "crimson" | "emerald" | "obsidian") => void,
 *   onClose: () => void,
 * }} cfg
 */
export function renderDeckPopoverBody(cfg) {
  return [
    lmn("div", { class: "pop-head" }, [
      lmn("strong", {}, "Deck Appearance"),
      lmn(
        "button",
        {
          type: "button",
          class: "pop-close",
          "aria-label": "Close deck menu",
          do: ({ on }) => on("click", cfg.onClose),
        },
        "×",
      ),
    ]),
    lmn("div", { class: "deck-size-sec", "data-ref": "deckSizeSec" }, [
      lmn("div", { class: "sec-label" }, "Card Size (Desktop)"),
      lmn(
        "div",
        { class: "seg-group deck-size-group" },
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
    lmn("div", { class: "deck-verso-sec" }, [
      lmn("div", { class: "sec-label" }, "Card Back (Verso)"),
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
  ];
}
