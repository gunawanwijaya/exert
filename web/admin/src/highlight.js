// @ts-check
import { lmn } from "lmnop/lmn";

const JSON_TOKEN_RE =
  /("(?:\\u[0-9a-fA-F]{4}|\\[^u]|[^\\"])*"(?:\s*:)?|\b(?:true|false|null)\b|-?\d+(?:\.\d*)?(?:[eE][+-]?\d+)?|[{}[\]]|[:,])/g;

export const KNOWN_KINDS = new Set([
  "meta",
  "state",
  "fact",
  "tool",
  "gate",
  "edge",
  "upstream",
  "acl",
  "actor",
  "decision",
]);

const ENV_KEY_RE = /^[A-Z_][A-Z0-9_]*$/;
const TAG_SLUG_RE = /^[a-z][a-z0-9_-]*$/;
const RECORD_ID_RE = /^[a-zA-Z][a-zA-Z0-9_-]{0,31}$/;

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

  /** @param {number} from @param {number} to */
  const pushGap = (from, to) => {
    if (to <= from) return;
    const sq = findSquiggle(from, to);
    if (!sq) {
      frag.appendChild(document.createTextNode(text.slice(from, to)));
      return;
    }
    const s = Math.max(from, sq.start);
    const e = Math.min(to, sq.end);
    if (s > from) frag.appendChild(document.createTextNode(text.slice(from, s)));
    pushSegment(s, e, null);
    if (e < to) frag.appendChild(document.createTextNode(text.slice(e, to)));
  };

  let last = 0;
  let expectKindVal = false;
  for (const m of text.matchAll(JSON_TOKEN_RE)) {
    const idx = m.index ?? 0;
    pushGap(last, idx);
    const tok = m[0];
    if (tok.startsWith('"') && tok.endsWith(":")) {
      const colonPos = tok.lastIndexOf(":");
      const keyEnd = idx + colonPos;
      const keyRaw = tok.slice(0, colonPos).trim();
      pushSegment(idx, keyEnd, "j-key");
      pushSegment(keyEnd, idx + tok.length, "j-punct");
      expectKindVal = keyRaw === '"kind"';
    } else if (tok.startsWith('"')) {
      let cls = "j-str";
      if (expectKindVal) {
        const unquoted = tok.slice(1, -1);
        if (KNOWN_KINDS.has(unquoted)) {
          cls = `j-kind kind-${unquoted}`;
        }
        expectKindVal = false;
      }
      pushSegment(idx, idx + tok.length, cls);
    } else if (tok === "{" || tok === "}" || tok === "[" || tok === "]") {
      expectKindVal = false;
      pushSegment(idx, idx + tok.length, "j-brace");
    } else if (tok === ":" || tok === ",") {
      if (tok === ",") expectKindVal = false;
      pushSegment(idx, idx + tok.length, "j-punct");
    } else {
      expectKindVal = false;
      let cls = "j-num";
      if (tok === "true" || tok === "false") {
        cls = "j-bool";
      } else if (tok === "null") {
        cls = "j-null";
      }
      pushSegment(idx, idx + tok.length, cls);
    }
    last = idx + tok.length;
  }
  pushGap(last, text.length);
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
 * Validate row-level `tags` map for lowercase slugs and canon-wide mutex vs set consistency.
 * @param {string} line
 * @param {number} lineIndex
 * @param {unknown} tagsVal
 * @param {Map<string, { mode: "mutex" | "set", line: number }>} axisModes
 * @param {Array<{ lineIndex: number, start: number, end: number, message: string }>} diags
 */
function validateTagsField(line, lineIndex, tagsVal, axisModes, diags) {
  if (tagsVal === undefined) return;
  if (typeof tagsVal !== "object" || tagsVal === null || Array.isArray(tagsVal)) {
    const sp = findFieldSpan(line, "tags", "value");
    diags.push({
      lineIndex,
      ...sp,
      message: "'tags' must be a JSON object of slug -> string|string[]",
    });
    return;
  }
  for (const [key, val] of Object.entries(tagsVal)) {
    if (!TAG_SLUG_RE.test(key)) {
      const sp = findFieldSpan(line, key, "key");
      diags.push({
        lineIndex,
        ...sp,
        message: `tag key '${key}' must match ^[a-z][a-z0-9_-]*$`,
      });
      continue;
    }
    const mode = typeof val === "string" ? "mutex" : Array.isArray(val) ? "set" : null;
    if (!mode) {
      const sp = findFieldSpan(line, key, "value");
      diags.push({
        lineIndex,
        ...sp,
        message: `tag '${key}' value must be a lowercase string or non-empty string[]`,
      });
      continue;
    }
    const prev = axisModes.get(key);
    if (prev && prev.mode !== mode) {
      const sp = findFieldSpan(line, key, "value");
      diags.push({
        lineIndex,
        ...sp,
        message: `tag '${key}' uses ${mode} here but was declared as ${prev.mode} on line ${prev.line}`,
      });
      continue;
    }
    if (!prev) axisModes.set(key, { mode, line: lineIndex + 1 });

    if (mode === "mutex") {
      if (!TAG_SLUG_RE.test(/** @type {string} */ (val))) {
        const sp = findFieldSpan(line, key, "value");
        diags.push({
          lineIndex,
          ...sp,
          message: `tag '${key}' value '${val}' must match ^[a-z][a-z0-9_-]*$`,
        });
      }
    } else {
      const arr = /** @type {unknown[]} */ (val);
      if (arr.length === 0) {
        const sp = findFieldSpan(line, key, "value");
        diags.push({ lineIndex, ...sp, message: `tag set '${key}' must be non-empty` });
      }
      const seen = new Set();
      for (const item of arr) {
        if (typeof item !== "string" || !TAG_SLUG_RE.test(item)) {
          const sp = findFieldSpan(line, key, "value");
          diags.push({
            lineIndex,
            ...sp,
            message: `tag set '${key}' entry '${String(item)}' must match ^[a-z][a-z0-9_-]*$`,
          });
        } else if (seen.has(item)) {
          const sp = findFieldSpan(line, key, "value");
          diags.push({
            lineIndex,
            ...sp,
            message: `duplicate value '${item}' in tag set '${key}'`,
          });
        } else {
          seen.add(item);
        }
      }
    }
  }
}

/**
 * Validate raw v0.6.0 JSONL and return precise token-level squiggle spans.
 * @param {string} raw
 * @returns {Array<{ lineIndex: number, start: number, end: number, message: string }>}
 */
export function validateCanonLines(raw) {
  /** @type {Array<{ lineIndex: number, start: number, end: number, message: string }>} */
  const diags = [];
  /** @type {Map<string, { mode: "mutex" | "set", line: number }>} */
  const axisModes = new Map();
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
        } else if (typeof rec.id !== "string" || !RECORD_ID_RE.test(rec.id)) {
          const sp = findFieldSpan(line, "id", "value");
          diags.push({
            lineIndex: i,
            ...sp,
            message: `${kind} 'id' must match ^[a-zA-Z][a-zA-Z0-9_-]{0,31}$`,
          });
        }
        validateTagsField(line, i, rec.tags, axisModes, diags);
      }
      if (kind === "gate" || kind === "tool") {
        if ("global" in rec) {
          const sp = findFieldSpan(line, "global", "key");
          diags.push({
            lineIndex: i,
            ...sp,
            message: "'global' was removed in v0.6.0; use 'tags' and '-F' filters instead",
          });
        }
        if ("on_disabled" in rec && rec.on_disabled !== "reject" && rec.on_disabled !== "pass") {
          const sp = findFieldSpan(line, "on_disabled", "value");
          diags.push({
            lineIndex: i,
            ...sp,
            message: "on_disabled must be 'reject' or 'pass'",
          });
        }
        if (
          "needs" in rec &&
          (!Array.isArray(rec.needs) || rec.needs.some((x) => typeof x !== "string" || !x))
        ) {
          const sp = findFieldSpan(line, "needs", "value");
          diags.push({
            lineIndex: i,
            ...sp,
            message: "needs must be an array of non-empty node IDs",
          });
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
 * Render full JSONL editor buffer as block `.code-line` rows.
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
 * Compute an LCS-based line diff so inserting/deleting a line never shift-marks lines below it.
 * @param {string} saved
 * @param {string} current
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
