// @ts-check
import { lmn } from "lmnop/dom";

/**
 * Composable `do` helper for `lmn(target, { do: on("click", fn, { signal }) })`
 * or multi-event maps `on({ input: fnA, blur: fnB }, { signal })`.
 * @param {string | Record<string, (ev: any) => void>} typeOrMap
 * @param {((ev: any) => void) | AddEventListenerOptions} [handlerOrOpts]
 * @param {AddEventListenerOptions} [opts]
 * @returns {(el: any) => void}
 */
export function on(typeOrMap, handlerOrOpts, opts) {
  return (el) => {
    if (typeof typeOrMap === "string") {
      if (typeof handlerOrOpts === "function") {
        el.addEventListener(typeOrMap, handlerOrOpts, opts);
      }
      return;
    }
    const mapOpts = typeof handlerOrOpts === "object" ? handlerOrOpts : undefined;
    for (const [ev, fn] of Object.entries(typeOrMap)) {
      el.addEventListener(ev, fn, mapOpts);
    }
  };
}

const JSON_TOKEN_RE =
  /("(?:\\u[0-9a-fA-F]{4}|\\[^u]|[^\\"])*"(?:\s*:)?|\b(?:true|false|null)\b|-?\d+(?:\.\d*)?(?:[eE][+-]?\d+)?)/g;

const KNOWN_KINDS = new Set(["meta", "fact", "tool", "gate", "edge", "acl", "actor", "decision"]);

const ENV_KEY_RE = /^[A-Z_][A-Z0-9_]*$/;

/**
 * Format 1-based line number dynamically padded to totalLines width.
 * @param {number} lineNumber1Based
 * @param {number} totalLines
 * @returns {string}
 */
export function formatLineNo(lineNumber1Based, totalLines) {
  const width = Math.max(1, String(Math.max(1, totalLines)).length);
  return `:${String(Math.max(1, lineNumber1Based)).padStart(width, "0")}`;
}

/**
 * Render syntax-highlighted JSON into a DocumentFragment with optional token-level squiggle ranges.
 * @param {string} text
 * @param {Array<{ start: number, end: number, message: string }>} [squiggles]
 * @returns {DocumentFragment}
 */
export function highlightJson(text, squiggles = []) {
  const frag = document.createDocumentFragment();
  /** @param {number} s @param {number} e */
  const findSquiggle = (s, e) => squiggles.find((q) => s < q.end && e > q.start);

  /**
   * @param {number} start
   * @param {number} end
   * @param {string | null} tokenCls
   */
  const pushSegment = (start, end, tokenCls) => {
    if (end <= start) return;
    const raw = text.slice(start, end);
    const sq = findSquiggle(start, end);
    if (!sq && !tokenCls) {
      frag.appendChild(document.createTextNode(raw));
      return;
    }
    const cls = [tokenCls, sq ? "squiggle" : ""].filter(Boolean).join(" ");
    frag.appendChild(
      lmn(
        "span",
        {
          class: cls,
          title: sq ? sq.message : undefined,
        },
        raw,
      ),
    );
  };

  let last = 0;
  for (const m of text.matchAll(JSON_TOKEN_RE)) {
    const idx = m.index ?? 0;
    if (idx > last) {
      const gapSq = findSquiggle(last, idx);
      if (gapSq) {
        const s = Math.max(last, gapSq.start);
        const e = Math.min(idx, gapSq.end);
        if (s > last) frag.appendChild(document.createTextNode(text.slice(last, s)));
        pushSegment(s, e, null);
        if (e < idx) frag.appendChild(document.createTextNode(text.slice(e, idx)));
      } else {
        frag.appendChild(document.createTextNode(text.slice(last, idx)));
      }
    }
    const tok = m[0];
    let cls = "j-num";
    if (tok.startsWith('"')) {
      cls = tok.endsWith(":") ? "j-key" : "j-str";
    } else if (tok === "true" || tok === "false") {
      cls = "j-bool";
    } else if (tok === "null") {
      cls = "j-null";
    }
    pushSegment(idx, idx + tok.length, cls);
    last = idx + tok.length;
  }
  if (last < text.length) {
    const tailSq = findSquiggle(last, text.length);
    if (tailSq) {
      const s = Math.max(last, tailSq.start);
      const e = Math.min(text.length, tailSq.end);
      if (s > last) frag.appendChild(document.createTextNode(text.slice(last, s)));
      pushSegment(s, e, null);
      if (e < text.length) frag.appendChild(document.createTextNode(text.slice(e)));
    } else {
      frag.appendChild(document.createTextNode(text.slice(last)));
    }
  }
  return frag;
}

/**
 * @param {string} line
 * @param {string} field
 * @param {"value" | "key"} [target]
 * @returns {{ start: number, end: number }}
 */
function findFieldSpan(line, field, target = "value") {
  const escaped = field.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const keyRe = new RegExp(`"${escaped}"\\s*:`);
  const km = keyRe.exec(line);
  if (!km || km.index === undefined) {
    const firstNonWs = Math.max(0, line.search(/\S/));
    return { start: firstNonWs, end: Math.min(line.length, firstNonWs + 1) };
  }
  const keyStart = km.index;
  const keyEnd = km.index + field.length + 2;
  if (target === "key") {
    return { start: keyStart, end: keyEnd };
  }
  let pos = km.index + km[0].length;
  while (pos < line.length && /\s/.test(line[pos])) pos++;
  if (pos >= line.length) return { start: keyStart, end: keyEnd };
  const rest = line.slice(pos);
  const tm =
    /^("(?:\\.|[^\\"])*"|\b(?:true|false|null)\b|-?\d+(?:\.\d*)?(?:[eE][+-]?\d+)?|\[[^\]]*\]|\{[^}]*\})/.exec(
      rest,
    );
  if (tm) {
    return { start: pos, end: pos + tm[0].length };
  }
  return { start: pos, end: Math.min(line.length, pos + 6) };
}

/**
 * @param {string} line
 * @param {unknown} err
 * @returns {{ start: number, end: number, message: string }}
 */
function syntaxErrorSpan(line, err) {
  const message = err instanceof Error ? err.message : "Invalid JSON";
  const posMatch = /position\s+(\d+)/i.exec(message);
  if (posMatch) {
    const p = Math.min(Math.max(0, Number(posMatch[1])), Math.max(0, line.length - 1));
    let end = p + 1;
    while (end < line.length && !/[\s,}\]]/.test(line[end])) end++;
    return { start: p, end: Math.max(p + 1, end), message };
  }
  const first = Math.max(0, line.search(/\S/));
  return { start: first, end: Math.min(line.length, first + 8), message };
}

/**
 * Validate raw JSONL and return precise token-level squiggle spans.
 * Forbids empty lines anywhere except a single trailing EOF newline.
 * @param {string} raw
 * @returns {Array<{ lineIndex: number, start: number, end: number, message: string }>}
 */
export function validateCanonLines(raw) {
  /** @type {Array<{ lineIndex: number, start: number, end: number, message: string }>} */
  const diags = [];
  const lines = raw.split("\n");
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const trimmed = line.trim();
    if (!trimmed) {
      const isSingleTrailingEof =
        i === lines.length - 1 && (i === 0 || lines[i - 1].trim().length > 0);
      if (isSingleTrailingEof) continue;
      diags.push({
        lineIndex: i,
        start: 0,
        end: Math.max(1, line.length),
        message: "Empty lines are not allowed in JSONL (only a single trailing EOF newline)",
      });
      continue;
    }
    try {
      /** @type {Record<string, unknown>} */
      const rec = JSON.parse(line);
      if (typeof rec !== "object" || rec === null || Array.isArray(rec)) {
        const s = Math.max(0, line.search(/\S/));
        diags.push({
          lineIndex: i,
          start: s,
          end: Math.min(line.length, s + 6),
          message: "Record must be a JSON object",
        });
        continue;
      }
      const kind = rec.kind;
      if (typeof kind !== "string") {
        const sp = findFieldSpan(line, "kind", "key");
        diags.push({ lineIndex: i, ...sp, message: "Missing required string 'kind'" });
        continue;
      }
      if (!KNOWN_KINDS.has(kind)) {
        const sp = findFieldSpan(line, "kind", "value");
        diags.push({ lineIndex: i, ...sp, message: `Unknown kind '${kind}'` });
        continue;
      }
      if (kind !== "meta") {
        if (!("id" in rec)) {
          const sp = findFieldSpan(line, "kind", "value");
          diags.push({ lineIndex: i, ...sp, message: `${kind} requires an 'id' field` });
        } else if (typeof rec.id !== "string" || rec.id.length === 0) {
          const sp = findFieldSpan(line, "id", "value");
          diags.push({ lineIndex: i, ...sp, message: `${kind} 'id' must be a non-empty string` });
        }
      }
      if (kind === "actor") {
        const hasKdf = typeof rec.kdf_env === "string" && rec.kdf_env.length > 0;
        const hasTok = typeof rec.token_env === "string" && rec.token_env.length > 0;
        if (hasKdf && hasTok) {
          const sp1 = findFieldSpan(line, "kdf_env", "key");
          const sp2 = findFieldSpan(line, "token_env", "key");
          diags.push({
            lineIndex: i,
            ...sp1,
            message: "actor cannot declare both 'kdf_env' and 'token_env' (strict XOR)",
          });
          diags.push({
            lineIndex: i,
            ...sp2,
            message: "actor cannot declare both 'kdf_env' and 'token_env' (strict XOR)",
          });
        } else if (!hasKdf && !hasTok) {
          const sp = findFieldSpan(line, "kind", "value");
          diags.push({
            lineIndex: i,
            ...sp,
            message: "actor requires either 'kdf_env' or 'token_env'",
          });
        }
        if (typeof rec.kdf_env === "string" && !ENV_KEY_RE.test(rec.kdf_env)) {
          const sp = findFieldSpan(line, "kdf_env", "value");
          diags.push({ lineIndex: i, ...sp, message: "kdf_env must match ^[A-Z_][A-Z0-9_]*$" });
        }
        if (typeof rec.token_env === "string" && !ENV_KEY_RE.test(rec.token_env)) {
          const sp = findFieldSpan(line, "token_env", "value");
          diags.push({ lineIndex: i, ...sp, message: "token_env must match ^[A-Z_][A-Z0-9_]*$" });
        }
      }
      if (
        kind === "meta" &&
        typeof rec.session_env === "string" &&
        !ENV_KEY_RE.test(rec.session_env)
      ) {
        const sp = findFieldSpan(line, "session_env", "value");
        diags.push({ lineIndex: i, ...sp, message: "session_env must match ^[A-Z_][A-Z0-9_]*$" });
      }
      if (kind === "edge") {
        for (const f of ["from", "on", "to"]) {
          if (!(f in rec)) {
            const sp = findFieldSpan(line, "kind", "value");
            diags.push({ lineIndex: i, ...sp, message: `edge missing '${f}'` });
          } else if (typeof rec[f] !== "string" || !rec[f]) {
            const sp = findFieldSpan(line, f, "value");
            diags.push({ lineIndex: i, ...sp, message: `edge '${f}' must be a non-empty string` });
          }
        }
      }
    } catch (err) {
      const sp = syntaxErrorSpan(line, err);
      diags.push({ lineIndex: i, ...sp });
    }
  }
  return diags;
}

/**
 * Render full JSONL editor buffer as block `.code-line` rows so both unwrapped and `is-wrap`
 * modes preserve exact `N * line-height` row geometry without inline ascent/descent drift.
 * @param {string} raw
 * @param {number} [activeLine]
 * @returns {DocumentFragment}
 */
export function highlightCanonBuffer(raw, activeLine = -1) {
  const frag = document.createDocumentFragment();
  const diags = validateCanonLines(raw);
  /** @type {Map<number, Array<{ start: number, end: number, message: string }>>} */
  const byLine = new Map();
  for (const d of diags) {
    const list = byLine.get(d.lineIndex) ?? [];
    list.push(d);
    byLine.set(d.lineIndex, list);
  }

  const lines = raw.split("\n");
  for (let i = 0; i < lines.length; i++) {
    const content =
      lines[i].length > 0 ? [highlightJson(lines[i], byLine.get(i) ?? [])] : ["\u200b"];
    frag.appendChild(
      lmn("div", { class: i === activeLine ? "code-line active-line" : "code-line" }, content),
    );
  }
  return frag;
}

/**
 * Compute inline character-level diff between two versions of a single line.
 * @param {string} oldLine
 * @param {string} newLine
 * @returns {{ prefix: string, delMid: string, addMid: string, suffix: string }}
 */
export function diffInlineSpan(oldLine, newLine) {
  let start = 0;
  const minLen = Math.min(oldLine.length, newLine.length);
  while (start < minLen && oldLine[start] === newLine[start]) start++;

  let endOld = oldLine.length;
  let endNew = newLine.length;
  while (endOld > start && endNew > start && oldLine[endOld - 1] === newLine[endNew - 1]) {
    endOld--;
    endNew--;
  }
  return {
    prefix: oldLine.slice(0, start),
    delMid: oldLine.slice(start, endOld),
    addMid: newLine.slice(start, endNew),
    suffix: oldLine.slice(endOld),
  };
}

/**
 * Compute an LCS-based line diff so inserting/deleting a line never shifts-marks lines below it.
 * @param {string} saved
 * @param {string} current
 * @returns {{
 *   added: number,
 *   removed: number,
 *   modified: number,
 *   editedIndices: Set<number>,
 *   addedIndices: Set<number>,
 *   oldByNewIdx: Map<number, string>,
 *   lines: Array<{ kind: "ctx" | "add" | "del" | "mod", lineNo: number, text: string, oldText?: string }>
 * }}
 */
export function computeLineDiff(saved, current) {
  const a = saved.split("\n");
  const b = current.split("\n");
  const n = a.length;
  const m = b.length;

  /** @type {Int32Array[]} */
  const dp = Array.from({ length: n + 1 }, () => new Int32Array(m + 1));
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) {
      dp[i][j] = a[i] === b[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1]);
    }
  }

  /** @type {Array<{ op: "eq" | "del" | "add", aIdx: number, bIdx: number }>} */
  const rawOps = [];
  let i = 0;
  let j = 0;
  while (i < n && j < m) {
    if (a[i] === b[j]) {
      rawOps.push({ op: "eq", aIdx: i, bIdx: j });
      i++;
      j++;
    } else if (dp[i + 1][j] >= dp[i][j + 1]) {
      rawOps.push({ op: "del", aIdx: i, bIdx: j });
      i++;
    } else {
      rawOps.push({ op: "add", aIdx: i, bIdx: j });
      j++;
    }
  }
  while (i < n) {
    rawOps.push({ op: "del", aIdx: i, bIdx: j });
    i++;
  }
  while (j < m) {
    rawOps.push({ op: "add", aIdx: i, bIdx: j });
    j++;
  }

  /** @type {Array<{ kind: "ctx" | "add" | "del" | "mod", lineNo: number, text: string, oldText?: string }>} */
  const lines = [];
  /** @type {Set<number>} */
  const editedIndices = new Set();
  /** @type {Set<number>} */
  const addedIndices = new Set();
  /** @type {Map<number, string>} */
  const oldByNewIdx = new Map();
  let added = 0;
  let removed = 0;
  let modified = 0;

  let k = 0;
  while (k < rawOps.length) {
    if (rawOps[k].op === "eq") {
      lines.push({ kind: "ctx", lineNo: rawOps[k].bIdx + 1, text: b[rawOps[k].bIdx] });
      k++;
      continue;
    }
    /** @type {number[]} */
    const dels = [];
    /** @type {number[]} */
    const adds = [];
    while (k < rawOps.length && rawOps[k].op !== "eq") {
      if (rawOps[k].op === "del") dels.push(rawOps[k].aIdx);
      else adds.push(rawOps[k].bIdx);
      k++;
    }
    const pairs = Math.min(dels.length, adds.length);
    for (let p = 0; p < pairs; p++) {
      const aIdx = dels[p];
      const bIdx = adds[p];
      modified += 1;
      editedIndices.add(bIdx);
      oldByNewIdx.set(bIdx, a[aIdx]);
      lines.push({ kind: "mod", lineNo: bIdx + 1, oldText: a[aIdx], text: b[bIdx] });
    }
    for (let p = pairs; p < dels.length; p++) {
      const aIdx = dels[p];
      removed += 1;
      lines.push({ kind: "del", lineNo: aIdx + 1, text: a[aIdx] });
    }
    for (let p = pairs; p < adds.length; p++) {
      const bIdx = adds[p];
      added += 1;
      editedIndices.add(bIdx);
      addedIndices.add(bIdx);
      lines.push({ kind: "add", lineNo: bIdx + 1, text: b[bIdx] });
    }
  }

  return { added, removed, modified, editedIndices, addedIndices, oldByNewIdx, lines };
}
