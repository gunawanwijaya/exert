// @ts-check
import { lmn } from "lmnop/lmn";
import { renderDeckControls, THEME_MODES } from "./cards.js";

/**
 * Shared exert 3-bar status brand mark.
 * @param {number} [size]
 */
export function brandMark(size = 20) {
  return lmn(
    "svg",
    { viewBox: "0 0 64 64", width: size, height: size, fill: "none", "aria-hidden": "true" },
    [
      lmn("rect", {
        x: 7.8,
        y: 7.8,
        width: 48.4,
        height: 10.4,
        rx: 5.2,
        stroke: "#2274E0",
        "stroke-width": 3.6,
      }),
      lmn("circle", { cx: 13, cy: 13, r: 7, fill: "#2274E0" }),
      lmn("rect", {
        x: 7.8,
        y: 26.8,
        width: 34.4,
        height: 10.4,
        rx: 5.2,
        stroke: "#E86A17",
        "stroke-width": 3.6,
      }),
      lmn("circle", { cx: 13, cy: 32, r: 7, fill: "#E86A17" }),
      lmn("rect", {
        x: 7.8,
        y: 45.8,
        width: 48.4,
        height: 10.4,
        rx: 5.2,
        stroke: "#009E73",
        "stroke-width": 3.6,
      }),
      lmn("circle", { cx: 13, cy: 51, r: 7, fill: "#009E73" }),
    ],
  );
}

/**
 * @typedef {{
 *   label: string,
 *   active: boolean,
 *   dataAttr?: [string, string],
 *   onClick: () => void,
 * }} MenuSeatOption
 *
 * @typedef {{
 *   id: string,
 *   title: string,
 *   summary: string,
 *   active?: boolean,
 *   dataAttr?: [string, string],
 *   onClick: () => void,
 * }} MenuScenarioOption
 */

/**
 * Render the unified ☰ Menu body shared by all std52 showcases:
 * Mobile Seats row, Hints switch, Theme segmented control, full Deck customizer,
 * collapsible House Rules <details>, collapsible Scenarios <details>, Reset, and version/SHA footer.
 * @param {{
 *   seats?: { label?: string, options: MenuSeatOption[] },
 *   showHints: boolean,
 *   onToggleHints: () => void,
 *   theme: "light" | "system" | "dark",
 *   onTheme: (t: "light" | "system" | "dark") => void,
 *   cardSize: "s" | "m" | "l",
 *   cardVerso: "navy" | "crimson" | "emerald" | "amber",
 *   cardStock: "auto" | "ivory" | "obsidian",
 *   cardFace: "corner" | "split",
 *   deckColors: "2" | "4",
 *   onSize: (sz: "s" | "m" | "l") => void,
 *   onVerso: (v: "navy" | "crimson" | "emerald" | "amber") => void,
 *   onStock: (s: "auto" | "ivory" | "obsidian") => void,
 *   onFace: (f: "corner" | "split") => void,
 *   onColors: (c: "2" | "4") => void,
 *   rules?: {
 *     open: boolean,
 *     summary: string,
 *     hasError?: boolean,
 *     onToggle: () => void,
 *     content: (HTMLElement | string)[],
 *   },
 *   scenariosOpen: boolean,
 *   onToggleScenarios: () => void,
 *   scenarios: MenuScenarioOption[],
 *   onReset: () => void,
 *   metaRef?: string,
 *   metaText: string,
 *   metaTitle?: string,
 *   onMetaClick?: () => void,
 * }} cfg
 */
export function renderHeaderMenuBody(cfg) {
  /** @type {(HTMLElement | string)[]} */
  const children = [];

  if (cfg.seats && cfg.seats.options.length > 0) {
    children.push(
      lmn("div", { class: "menu-seats-row" }, [
        lmn("span", { class: "menu-sec-lbl" }, cfg.seats.label ?? "Seats"),
        lmn(
          "div",
          { class: "seg-group" },
          cfg.seats.options.map((opt) =>
            lmn(
              "button",
              {
                type: "button",
                class: `seg-btn ${opt.active ? "is-active" : ""}`,
                ...(opt.dataAttr ? { [opt.dataAttr[0]]: opt.dataAttr[1] } : {}),
                do: ({ on }) => on("click", opt.onClick),
              },
              opt.label,
            ),
          ),
        ),
      ]),
    );
  }

  children.push(
    lmn("div", { class: "menu-items-col" }, [
      lmn(
        "button",
        {
          type: "button",
          role: "switch",
          "aria-checked": cfg.showHints ? "true" : "false",
          class: `menu-item is-switch ${cfg.showHints ? "is-on" : ""}`,
          "data-ref": "hintsBtn",
          do: ({ on }) => on("click", cfg.onToggleHints),
        },
        [
          lmn("span", { class: "mi-lbl" }, "Hints"),
          lmn("span", { class: "mi-right" }, [
            lmn("span", { class: "mi-state" }, cfg.showHints ? "On" : "Off"),
            lmn(
              "span",
              {
                class: `mi-switch ${cfg.showHints ? "is-on" : ""}`,
                "aria-hidden": "true",
              },
              [lmn("span", { class: "mi-knob" })],
            ),
          ]),
        ],
      ),
      lmn("div", { class: "deck-ctrl-row", "data-ref": "themeGroup" }, [
        lmn("span", { class: "deck-ctrl-lbl" }, "Theme"),
        lmn(
          "div",
          { class: "seg-group deck-seg-ctrl" },
          THEME_MODES.map((tm) =>
            lmn(
              "button",
              {
                type: "button",
                class: `seg-btn ${cfg.theme === tm.id ? "is-active" : ""}`,
                "data-set-theme": tm.id,
                do: ({ on }) => on("click", () => cfg.onTheme(tm.id)),
              },
              tm.label,
            ),
          ),
        ),
      ]),
      ...renderDeckControls({
        cardSize: cfg.cardSize,
        cardVerso: cfg.cardVerso,
        cardStock: cfg.cardStock,
        cardFace: cfg.cardFace,
        deckColors: cfg.deckColors,
        onSize: cfg.onSize,
        onVerso: cfg.onVerso,
        onStock: cfg.onStock,
        onFace: cfg.onFace,
        onColors: cfg.onColors,
      }),
      lmn("div", { class: "menu-divider", role: "separator" }),
      cfg.rules
        ? lmn(
            "details",
            {
              class: "menu-details",
              "data-ref": "rulesDetails",
              open: cfg.rules.open,
            },
            [
              lmn(
                "summary",
                {
                  class: "menu-item is-details-sum",
                  "data-ref": "rulesBtn",
                  do: ({ on }) =>
                    on("click", (ev) => {
                      ev.preventDefault();
                      cfg.rules?.onToggle();
                    }),
                },
                [
                  lmn("span", { class: "mi-lbl" }, "House Rules"),
                  lmn(
                    "span",
                    { class: `mi-state ${cfg.rules.hasError ? "is-err" : ""}` },
                    cfg.rules.summary,
                  ),
                ],
              ),
              lmn("div", { class: "menu-rules-body" }, cfg.rules.content),
            ],
          )
        : "",
      lmn(
        "details",
        {
          class: "menu-details",
          "data-ref": "scenariosDetails",
          open: cfg.scenariosOpen,
        },
        [
          lmn(
            "summary",
            {
              class: "menu-item is-details-sum",
              "data-ref": "scenariosBtn",
              do: ({ on }) =>
                on("click", (ev) => {
                  ev.preventDefault();
                  cfg.onToggleScenarios();
                }),
            },
            [
              lmn("span", { class: "mi-lbl" }, "Scenarios"),
              lmn("span", { class: "mi-state" }, String(cfg.scenarios.length)),
            ],
          ),
          lmn(
            "div",
            { class: "scen-list menu-scen-list" },
            cfg.scenarios.map((sc) =>
              lmn(
                "button",
                {
                  type: "button",
                  class: `scen-btn ${sc.active ? "is-active" : ""}`,
                  ...(sc.dataAttr ? { [sc.dataAttr[0]]: sc.dataAttr[1] } : {}),
                  title: sc.summary,
                  do: ({ on }) => on("click", sc.onClick),
                },
                [lmn("strong", {}, sc.title), lmn("span", {}, sc.summary)],
              ),
            ),
          ),
        ],
      ),
      lmn("div", { class: "menu-divider", role: "separator" }),
      lmn(
        "button",
        {
          type: "button",
          class: "menu-item is-danger",
          "data-ref": "resetBtn",
          do: ({ on }) => on("click", cfg.onReset),
        },
        "Reset",
      ),
      lmn(
        "button",
        {
          type: "button",
          class: "menu-meta-plain",
          "data-ref": cfg.metaRef ?? "metaChip",
          title: cfg.metaTitle ?? "Inspect compiled House Canon SHA",
          do: ({ on }) =>
            on("click", () => {
              cfg.onMetaClick?.();
            }),
        },
        cfg.metaText,
      ),
    ]),
  );

  return children;
}
