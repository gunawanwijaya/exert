// @ts-check
import { lmn } from "lmnop/lmn";

/** @type {Record<string, string>} */
export const ICON_PATHS = {
  play: "M4 3.2v9.6L12.5 8 4 3.2z",
  save: "M3 2h8l2 2v10H3V2zm2 1v4h5V3H5zm0 7v3h6v-3H5z",
  refresh: "M13 8a5 5 0 1 1-1.5-3.5L13 3v4H9l1.6-1.6A3.5 3.5 0 1 0 11.5 8H13z",
  undo: "M6.5 2.5 2.5 6.5l4 4V8h3.2a2.5 2.5 0 0 1 0 5H8v1.5h1.7a4 4 0 0 0 0-8H6.5v-4z",
  check: "M6.5 11.2 3.3 8l1.1-1.1 2.1 2.1 5.1-5.1L12.7 5 6.5 11.2z",
  alert: "M8 2 1.5 13.5h13L8 2zm-.8 4.2h1.6v3.6H7.2V6.2zm0 4.6h1.6v1.5H7.2v-1.5z",
  diamond: "M8 2.5 13.5 8 8 13.5 2.5 8 8 2.5z",
  graph:
    "M3.5 5.8a2.2 2.2 0 1 1 0 4.4 2.2 2.2 0 1 1 0-4.4zM12.5 1.8a2.2 2.2 0 1 1 0 4.4 2.2 2.2 0 1 1 0-4.4zM12.5 9.8a2.2 2.2 0 1 1 0 4.4 2.2 2.2 0 1 1 0-4.4zM3.2 7.35L12.2 3.35L12.8 4.65L3.8 8.65zM3.8 7.35L12.8 11.35L12.2 12.65L3.2 8.65z",
  state:
    "M8 2.2a5.8 5.8 0 1 0 0 11.6A5.8 5.8 0 0 0 8 2.2zm0 1.6a4.2 4.2 0 1 1 0 8.4 4.2 4.2 0 0 1 0-8.4zm0 2a2.2 2.2 0 1 0 0 4.4 2.2 2.2 0 0 0 0-4.4z",
  code: "M5.8 4.2 2 8l3.8 3.8 1-1L4 8l2.8-2.8-1-1zm4.4 0-1 1L12 8l-2.8 2.8 1 1L14 8l-3.8-3.8z",
  wrap: "M2.5 3.5h11V5h-11V3.5zm0 3.75h8.2a2.5 2.5 0 0 1 0 5H9.2v1.5L6.5 11.5l2.7-2.25v1.5h1.5a1 1 0 0 0 0-2H2.5v-1.5zm0 3.75h3v1.5h-3V11z",
  diff: "M7.2 3h1.6v2.2H11v1.6H8.8V9H7.2V6.8H5V5.2h2.2V3zM5 11h6v1.6H5V11z",
  file: "M4 2h5.5L12 4.5V14H4V2zm5 1.5V5h1.5L9 3.5z",
  folder: "M2 3.5h4.2l1.4 1.5H14v8H2v-9.5z",
  lock: "M5 7V5a3 3 0 1 1 6 0v2h1.5v6.5h-9V7H5zm1.5 0h3V5a1.5 1.5 0 0 0-3 0v2z",
  search:
    "M7 2.5a4.5 4.5 0 1 0 2.8 8l3 3 1.1-1.1-3-3A4.5 4.5 0 0 0 7 2.5zm0 1.5a3 3 0 1 1 0 6 3 3 0 0 1 0-6z",
  list: "M3 4h10v1.5H3V4zm0 3.25h10v1.5H3v-1.5zm0 3.25h10V12H3v-1.5z",
  layers: "M8 2 2 5.2 8 8.4l6-3.2L8 2zm-6 5.8L8 11l6-3.2v1.6L8 12.6 2 9.4V7.8z",
  terminal: "M2.5 3.5 7 8l-4.5 4.5 1.1 1.1L9.2 8 3.6 2.4 2.5 3.5zM8.5 11.5H14V13H8.5v-1.5z",
  pulse: "M2 9.5h2.2V14H2V9.5zm3.6-4.5h2.2V14H5.6V5zm3.6-3h2.2V14H9.2V2zm3.6 5.5H15V14h-2.2V7.5z",
  clock:
    "M8 2a6 6 0 1 0 0 12A6 6 0 0 0 8 2zm0 1.6a4.4 4.4 0 1 1 0 8.8 4.4 4.4 0 0 1 0-8.8zm-.7 1.6h1.4v3l2.2 1.3-.7 1.2-2.9-1.8V5.2z",
  waived:
    "M8 2a6 6 0 1 0 0 12A6 6 0 0 0 8 2zm0 1.6a4.4 4.4 0 0 1 3.6 6.9L5.5 4.4A4.3 4.3 0 0 1 8 3.6zm-3.6 1.9 6.1 6.1A4.4 4.4 0 0 1 4.4 5.5z",
  sun: "M8 5a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM7.3 1h1.4v2.2H7.3V1zm0 11.8h1.4V15H7.3v-2.2zM1 7.3h2.2v1.4H1V7.3zm11.8 0H15v1.4h-2.2V7.3zM2.6 3.6l1-1 1.6 1.6-1 1-1.6-1.6zm8.2 8.2 1-1 1.6 1.6-1 1-1.6-1.6zm1.6-9.2 1 1-1.6 1.6-1-1 1.6-1.6zm-8.2 8.2 1 1-1.6 1.6-1-1 1.6-1.6z",
  monitor: "M2 3h12v7.5H2V3zm1.5 1.5v4.5h9V4.5h-9zM6 12h4v1.5H6V12z",
  moon: "M10.8 10.6A4.8 4.8 0 0 1 5.4 5.2c0-.9.2-1.7.7-2.4A5.5 5.5 0 1 0 13.2 10c-.7.4-1.5.6-2.4.6z",
  meta: "M8 1.8 13.4 5v6L8 14.2 2.6 11V5L8 1.8z",
  fact: "M3 3h10v10H3V3z",
  tool: "M2.5 11.5 5 4.5h6l2.5 7H2.5z",
  gate: "M8 1.8 2.8 4v4c0 3.3 2.2 5.8 5.2 6.5 3-.7 5.2-3.2 5.2-6.5V4L8 1.8z",
  edge: "M3 2.6 13.5 8 3 13.4V2.6z",
  upstream: "M2.5 4h11v2h-11V4zm2 3.2h7v2h-7v-2zm2 3.2h3v2h-3v-2z",
  acl: "M8 2 13.7 6.2 11.5 13H4.5L2.3 6.2 8 2z",
  actor: "M8 2.5a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11z",
  decision: "M8 1.8 14.2 8 8 14.2 1.8 8 8 1.8z",
  unknown:
    "M8 2a6 6 0 1 0 0 12A6 6 0 0 0 8 2zm0 1.6a4.4 4.4 0 1 1 0 8.8 4.4 4.4 0 0 1 0-8.8zm-.7 2.2h1.4v2.8H7.3V5.8zm0 3.6h1.4v1.4H7.3V9.4z",
  error: "M8 2 1.5 13.5h13L8 2zm-.8 4.2h1.6v3.6H7.2V6.2zm0 4.6h1.6v1.5H7.2v-1.5z",
};

/** @type {Map<string, SVGSVGElement>} */
const iconCache = new Map();

/**
 * Return a cloned 14x14 SVG icon element from ICON_PATHS.
 * @param {string} name
 * @returns {SVGSVGElement}
 */
export function icon(name) {
  const key = name in ICON_PATHS ? name : "unknown";
  let tpl = iconCache.get(key);
  if (!tpl) {
    const d = ICON_PATHS[key] ?? ICON_PATHS.unknown;
    tpl = lmn(
      "svg",
      {
        viewBox: "0 0 16 16",
        width: 14,
        height: 14,
        fill: "currentColor",
        "aria-hidden": "true",
      },
      [lmn("path", { d })],
    );
    iconCache.set(key, tpl);
  }
  return /** @type {SVGSVGElement} */ (tpl.cloneNode(true));
}

/**
 * Return a larger 18x18 icon clone for 2.5rem controls.
 * @param {string} name
 * @returns {SVGSVGElement}
 */
export function iconLg(name) {
  const el = icon(name);
  el.setAttribute("width", "18");
  el.setAttribute("height", "18");
  return el;
}

/**
 * Return the universal CVD-safe joined-capsule E brand mark (transparent interior adapts to dark & light).
 * @param {number} [size]
 * @returns {SVGSVGElement}
 */
export function brandMark(size = 20) {
  return lmn(
    "svg",
    {
      viewBox: "0 0 64 64",
      width: size,
      height: size,
      fill: "none",
      class: "brand-mark",
      "aria-hidden": "true",
    },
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
