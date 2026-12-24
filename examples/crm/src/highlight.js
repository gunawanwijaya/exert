// @ts-check
import { lmn } from "lmnop/lmn";

const JSON_TOKEN_RE =
  /("(?:\\u[0-9a-fA-F]{4}|\\[^u]|[^\\"])*"(\s*:)?|\b(?:true|false|null)\b|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?|[{}[\]]|[:,])/g;

/**
 * Tokenize JSON / JSONL text into Okabe-Ito syntax-highlighted DOM spans matching web/admin.
 * @param {string} raw
 * @returns {Array<Node | string>}
 */
export function highlightJson(raw) {
  /** @type {Array<Node | string>} */
  const out = [];
  let last = 0;

  for (const m of raw.matchAll(JSON_TOKEN_RE)) {
    const idx = m.index ?? 0;
    if (idx > last) out.push(raw.slice(last, idx));
    const tok = m[0];
    const colon = m[2];

    if (tok.startsWith('"')) {
      if (colon) {
        const keyPart = tok.slice(0, tok.length - colon.length);
        out.push(lmn("span", { class: "syn-key" }, keyPart));
        out.push(lmn("span", { class: "syn-punct" }, colon));
      } else {
        const isRef = tok.startsWith('"$') || tok.startsWith('"...$');
        out.push(lmn("span", { class: isRef ? "syn-ref" : "syn-str" }, tok));
      }
    } else if (tok === "{" || tok === "}" || tok === "[" || tok === "]") {
      out.push(lmn("span", { class: "syn-brace" }, tok));
    } else if (tok === ":" || tok === ",") {
      out.push(lmn("span", { class: "syn-punct" }, tok));
    } else if (tok === "true" || tok === "false" || tok === "null") {
      out.push(lmn("span", { class: "syn-bool" }, tok));
    } else {
      out.push(lmn("span", { class: "syn-num" }, tok));
    }
    last = idx + tok.length;
  }

  if (last < raw.length) out.push(raw.slice(last));
  return out;
}
