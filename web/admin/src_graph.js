// @ts-check

/**
 * @typedef {"all" | "fsa" | "dag" | "rbac"} GraphLayer
 */

/**
 * Canonical 3-tuple `[fromKey, edgeRel, toKey]` portable to `lmnop/davis`.
 * @typedef {readonly [string, string, string]} GraphTuple
 */

/**
 * @typedef {{
 *   key: string,
 *   kind: string,
 *   id: string,
 *   detail: string,
 *   layer: "fsa" | "dag" | "rbac",
 *   lineIndex: number,
 *   enabled: boolean,
 *   inDeg: number,
 *   outDeg: number
 * }} IndexedNode
 */

/**
 * @typedef {{
 *   id: string,
 *   fromKey: string,
 *   toKey: string,
 *   rel: string,
 *   layer: "fsa" | "dag" | "rbac",
 *   ownerKey: string,
 *   ownerLine: number,
 *   label: string
 * }} GraphLink
 */

/**
 * @typedef {IndexedNode & {
 *   x: number,
 *   y: number,
 *   w: number,
 *   h: number,
 *   rank: number,
 *   expanded: boolean,
 *   hiddenDeg: number,
 *   visIn: number,
 *   visOut: number,
 *   summary: string
 * }} LayoutNode
 */

/**
 * @typedef {{
 *   tuples: GraphTuple[],
 *   nodes: Map<string, IndexedNode>,
 *   links: GraphLink[],
 *   inMap: Map<string, GraphLink[]>,
 *   outMap: Map<string, GraphLink[]>
 * }} GraphIndex
 */

export const PILL_H = 28;
export const RANK_GAP = 74;
export const ROW_GAP = 16;
export const BAND_GAP = 28;
export const MAX_HOP_FANOUT = 24;

const IDENT_RE = /[A-Za-z0-9_]+(?:\.[A-Za-z0-9_-]+)*/g;

/**
 * Deterministically estimate 1-line monospace capsule width without DOM reflow.
 * @param {string} id
 * @param {boolean} hasHopBadge
 * @returns {number}
 */
export function estimatePillWidth(id, hasHopBadge = false) {
  const chars = Math.min(24, id.length);
  const raw = 42 + chars * 7.45 + (hasHopBadge ? 32 : 0);
  return Math.round(Math.max(90, Math.min(244, raw)));
}

/**
 * Extract canonical `[from, edge, to]` 3-tuples and node metadata from JSONL in O(N) time.
 * Global invariant gates remain root-level ambient nodes (no synthetic `*global*` hub).
 *
 * @param {string} rawText
 * @returns {GraphIndex}
 */
export function indexCanonGraph(rawText) {
  /** @type {Array<{ lineIndex: number, raw: string, rec: Record<string, unknown> }>} */
  const parsed = [];
  const lines = rawText.split("\n");
  for (let i = 0; i < lines.length; i++) {
    const t = lines[i].trim();
    if (!t) continue;
    try {
      const rec = JSON.parse(t);
      if (rec && typeof rec === "object" && !Array.isArray(rec)) {
        parsed.push({ lineIndex: i, raw: t, rec });
      }
    } catch {
      // skip incomplete JSONL lines while typing
    }
  }

  /** @type {Map<string, IndexedNode>} */
  const nodes = new Map();
  /** @type {GraphLink[]} */
  const links = [];
  /** @type {GraphTuple[]} */
  const tuples = [];
  /** @type {Set<string>} */
  const seenLinkIds = new Set();

  /**
   * @param {string} key
   * @param {Omit<IndexedNode, "key" | "inDeg" | "outDeg">} seed
   */
  const ensureNode = (key, seed) => {
    let n = nodes.get(key);
    if (!n) {
      n = { key, ...seed, inDeg: 0, outDeg: 0 };
      nodes.set(key, n);
    } else if (n.lineIndex < 0 && seed.lineIndex >= 0) {
      n.lineIndex = seed.lineIndex;
      n.detail = seed.detail;
      n.enabled = seed.enabled;
    }
    return n;
  };

  /**
   * @param {Omit<GraphLink, "id">} spec
   */
  const addLink = (spec) => {
    const id = `${spec.fromKey}|${spec.rel}|${spec.toKey}`;
    if (seenLinkIds.has(id)) return;
    seenLinkIds.add(id);
    links.push({ id, ...spec });
    tuples.push([spec.fromKey, spec.rel, spec.toKey]);
  };

  /** @type {Map<string, number>} */
  const toolLines = new Map();
  /** @type {Map<string, string[]>} */
  const toolsByTag = new Map();
  /** @type {Map<string, number>} */
  const factLines = new Map();

  // Pass 1: Register all declared nodes and lookup maps
  for (const { lineIndex, rec } of parsed) {
    const kind = typeof rec.kind === "string" ? rec.kind : "";
    const id = typeof rec.id === "string" ? rec.id : "";
    const enabled = rec.enabled !== false;
    if (!id) continue;

    if (kind === "tool") {
      toolLines.set(id, lineIndex);
      const shortTag = id.split(".")[0];
      if (shortTag.length >= 3) {
        const list = toolsByTag.get(shortTag) ?? [];
        list.push(id);
        toolsByTag.set(shortTag, list);
      }
      ensureNode(`tool:${id}`, {
        kind: "tool",
        id,
        detail: `:${lineIndex + 1} · tool`,
        layer: "dag",
        lineIndex,
        enabled,
      });
    } else if (kind === "fact") {
      factLines.set(id, lineIndex);
      ensureNode(`fact:${id}`, {
        kind: "fact",
        id,
        detail: `:${lineIndex + 1} · fact`,
        layer: "dag",
        lineIndex,
        enabled,
      });
    } else if (kind === "gate") {
      ensureNode(`gate:${id}`, {
        kind: "gate",
        id,
        detail: `:${lineIndex + 1} · gate`,
        layer: "dag",
        lineIndex,
        enabled,
      });
    } else if (kind === "acl") {
      const allow = Array.isArray(rec.allow) ? rec.allow.map(String).join(", ") : "acl";
      ensureNode(`acl:${id}`, {
        kind: "acl",
        id,
        detail: `:${lineIndex + 1} · ${allow}`,
        layer: "rbac",
        lineIndex,
        enabled,
      });
    } else if (kind === "actor") {
      const envKey = String(rec.kdf_env ?? rec.token_env ?? "auth");
      ensureNode(`actor:${id}`, {
        kind: "actor",
        id,
        detail: `:${lineIndex + 1} · ${envKey}`,
        layer: "rbac",
        lineIndex,
        enabled,
      });
    } else if (kind === "edge") {
      const onEv = typeof rec.on === "string" && rec.on ? rec.on : id;
      ensureNode(`edge:${id}`, {
        kind: "edge",
        id,
        detail: `:${lineIndex + 1} · on:${onEv}`,
        layer: "fsa",
        lineIndex,
        enabled,
      });
    }
  }

  // Pass 2: Extract directed relations in O(N) via token hash lookups
  for (const { lineIndex, raw, rec } of parsed) {
    const kind = typeof rec.kind === "string" ? rec.kind : "";
    const id = typeof rec.id === "string" ? rec.id : "";
    if (!id) continue;

    if (kind === "actor" && Array.isArray(rec.roles)) {
      for (const role of rec.roles) {
        if (typeof role !== "string" || !role) continue;
        ensureNode(`acl:${role}`, {
          kind: "acl",
          id: role,
          detail: "referenced role",
          layer: "rbac",
          lineIndex: -1,
          enabled: true,
        });
        addLink({
          fromKey: `actor:${id}`,
          toKey: `acl:${role}`,
          rel: "role",
          layer: "rbac",
          ownerKey: `actor:${id}`,
          ownerLine: lineIndex,
          label: `:${lineIndex + 1} · actor ${id} → acl ${role}`,
        });
      }
    } else if (kind === "edge") {
      const fromSt = typeof rec.from === "string" ? rec.from : "";
      const toSt = typeof rec.to === "string" ? rec.to : "";
      const faultSt = typeof rec.fault_to === "string" ? rec.fault_to : "";
      const onEv = typeof rec.on === "string" ? rec.on : id;

      if (fromSt) {
        ensureNode(`state:${fromSt}`, {
          kind: "state",
          id: fromSt,
          detail: "FSA state",
          layer: "fsa",
          lineIndex: -1,
          enabled: true,
        });
        addLink({
          fromKey: `state:${fromSt}`,
          toKey: `edge:${id}`,
          rel: `on:${onEv}`,
          layer: "fsa",
          ownerKey: `edge:${id}`,
          ownerLine: lineIndex,
          label: `:${lineIndex + 1} · ${fromSt} --[${onEv}]--> ${id}`,
        });
      }
      if (toSt) {
        ensureNode(`state:${toSt}`, {
          kind: "state",
          id: toSt,
          detail: "FSA state",
          layer: "fsa",
          lineIndex: -1,
          enabled: true,
        });
        addLink({
          fromKey: `edge:${id}`,
          toKey: `state:${toSt}`,
          rel: "to",
          layer: "fsa",
          ownerKey: `edge:${id}`,
          ownerLine: lineIndex,
          label: `:${lineIndex + 1} · ${id} → state ${toSt}`,
        });
      }
      if (faultSt) {
        ensureNode(`state:${faultSt}`, {
          kind: "state",
          id: faultSt,
          detail: "fault state",
          layer: "fsa",
          lineIndex: -1,
          enabled: true,
        });
        addLink({
          fromKey: `edge:${id}`,
          toKey: `state:${faultSt}`,
          rel: "fault_to",
          layer: "fsa",
          ownerKey: `edge:${id}`,
          ownerLine: lineIndex,
          label: `:${lineIndex + 1} · ${id} !→ fault ${faultSt}`,
        });
      }
      if (Array.isArray(rec.gates)) {
        for (const g of rec.gates) {
          if (typeof g !== "string" || !g) continue;
          ensureNode(`gate:${g}`, {
            kind: "gate",
            id: g,
            detail: "edge gate",
            layer: "dag",
            lineIndex: -1,
            enabled: true,
          });
          addLink({
            fromKey: `edge:${id}`,
            toKey: `gate:${g}`,
            rel: "requires",
            layer: "dag",
            ownerKey: `edge:${id}`,
            ownerLine: lineIndex,
            label: `:${lineIndex + 1} · ${id} requires gate ${g}`,
          });
        }
      }
      if (Array.isArray(rec.effects)) {
        for (const ef of rec.effects) {
          if (typeof ef === "string" && toolLines.has(ef)) {
            addLink({
              fromKey: `edge:${id}`,
              toKey: `tool:${ef}`,
              rel: "effect",
              layer: "dag",
              ownerKey: `edge:${id}`,
              ownerLine: lineIndex,
              label: `:${lineIndex + 1} · ${id} triggers effect ${ef}`,
            });
          }
        }
      }
    } else if (kind === "gate") {
      if (raw.includes("bin/tool")) {
        const prefix = id.split(".")[0];
        for (const toolId of toolsByTag.get(prefix) ?? []) {
          addLink({
            fromKey: `gate:${id}`,
            toKey: `tool:${toolId}`,
            rel: "uses_tool",
            layer: "dag",
            ownerKey: `gate:${id}`,
            ownerLine: lineIndex,
            label: `:${lineIndex + 1} · gate ${id} → tool ${toolId}`,
          });
        }
      }
      for (const m of raw.matchAll(IDENT_RE)) {
        const tok = m[0];
        if (tok === id) continue;
        if (toolLines.has(tok)) {
          addLink({
            fromKey: `gate:${id}`,
            toKey: `tool:${tok}`,
            rel: "uses_tool",
            layer: "dag",
            ownerKey: `gate:${id}`,
            ownerLine: lineIndex,
            label: `:${lineIndex + 1} · gate ${id} → tool ${tok}`,
          });
        }
        const dotIdx = tok.indexOf(".");
        const factHit = factLines.has(tok)
          ? tok
          : dotIdx > 0 && factLines.has(tok.slice(0, dotIdx))
            ? tok.slice(0, dotIdx)
            : "";
        if (factHit) {
          addLink({
            fromKey: `gate:${id}`,
            toKey: `fact:${factHit}`,
            rel: "reads_fact",
            layer: "dag",
            ownerKey: `gate:${id}`,
            ownerLine: lineIndex,
            label: `:${lineIndex + 1} · gate ${id} → fact ${factHit}`,
          });
        }
      }
    } else if (kind === "tool") {
      for (const m of raw.matchAll(IDENT_RE)) {
        const tok = m[0];
        if (tok === id) continue;
        const dotIdx = tok.indexOf(".");
        const factHit = factLines.has(tok)
          ? tok
          : dotIdx > 0 && factLines.has(tok.slice(0, dotIdx))
            ? tok.slice(0, dotIdx)
            : "";
        if (factHit) {
          addLink({
            fromKey: `tool:${id}`,
            toKey: `fact:${factHit}`,
            rel: "reads_fact",
            layer: "dag",
            ownerKey: `tool:${id}`,
            ownerLine: lineIndex,
            label: `:${lineIndex + 1} · tool ${id} → fact ${factHit}`,
          });
        }
      }
    }
  }

  /** @type {Map<string, GraphLink[]>} */
  const inMap = new Map();
  /** @type {Map<string, GraphLink[]>} */
  const outMap = new Map();
  for (const l of links) {
    const a = nodes.get(l.fromKey);
    const b = nodes.get(l.toKey);
    if (!a || !b) continue;
    a.outDeg += 1;
    b.inDeg += 1;
    const outs = outMap.get(l.fromKey) ?? [];
    outs.push(l);
    outMap.set(l.fromKey, outs);
    const ins = inMap.get(l.toKey) ?? [];
    ins.push(l);
    inMap.set(l.toKey, ins);
  }

  return { tuples, nodes, links, inMap, outMap };
}

/**
 * Pick up to `limit` high-signal starter seed pills for the zero-paint cold start prompt.
 * @param {GraphIndex} index
 * @param {GraphLayer} [layerFilter]
 * @param {number} [limit]
 * @returns {IndexedNode[]}
 */
export function pickSeedNodes(index, layerFilter = "all", limit = 8) {
  const priority = /** @type {Record<string, number>} */ ({
    edge: 1,
    actor: 2,
    state: 3,
    gate: 4,
    tool: 5,
    acl: 6,
    fact: 7,
  });
  const candidates = Array.from(index.nodes.values()).filter(
    (n) => layerFilter === "all" || n.layer === layerFilter,
  );
  candidates.sort((a, b) => {
    const degA = a.inDeg + a.outDeg;
    const degB = b.inDeg + b.outDeg;
    const connectedDiff = (degB > 0 ? 1 : 0) - (degA > 0 ? 1 : 0);
    if (connectedDiff !== 0) return connectedDiff;
    return (priority[a.kind] ?? 9) - (priority[b.kind] ?? 9) || degB - degA;
  });
  return candidates.slice(0, limit);
}

/**
 * Pure-JS Sugiyama layered DAG solver (cycle-breaking DFS, longest-path topological ranks,
 * weakly connected component banding, 4-pass barycenter crossing reduction, and vertical centering).
 *
 * @param {LayoutNode[]} nodes
 * @param {GraphLink[]} links
 * @param {ReadonlyMap<string, { x: number, y: number }>} [pinnedPos]
 * @returns {{ width: number, height: number }}
 */
export function layoutSugiyama(nodes, links, pinnedPos = new Map()) {
  if (nodes.length === 0) return { width: 640, height: 320 };

  /** @type {Map<string, LayoutNode>} */
  const byKey = new Map(nodes.map((n) => [n.key, n]));
  /** @type {Map<string, string[]>} */
  const undirected = new Map();
  /** @type {Map<string, string[]>} */
  const fwd = new Map();
  for (const n of nodes) {
    undirected.set(n.key, []);
    fwd.set(n.key, []);
  }
  for (const l of links) {
    if (!byKey.has(l.fromKey) || !byKey.has(l.toKey) || l.fromKey === l.toKey) continue;
    undirected.get(l.fromKey)?.push(l.toKey);
    undirected.get(l.toKey)?.push(l.fromKey);
    fwd.get(l.fromKey)?.push(l.toKey);
  }

  /** @type {Set<string>} */
  const seenComp = new Set();
  /** @type {LayoutNode[][]} */
  const components = [];
  const orderedSeeds = [...nodes].sort(
    (a, b) =>
      a.layer.localeCompare(b.layer) || a.lineIndex - b.lineIndex || a.key.localeCompare(b.key),
  );
  for (const seed of orderedSeeds) {
    if (seenComp.has(seed.key)) continue;
    /** @type {LayoutNode[]} */
    const comp = [];
    const q = [seed.key];
    seenComp.add(seed.key);
    while (q.length > 0) {
      const cur = /** @type {string} */ (q.shift());
      const node = byKey.get(cur);
      if (node) comp.push(node);
      for (const nb of undirected.get(cur) ?? []) {
        if (!seenComp.has(nb)) {
          seenComp.add(nb);
          q.push(nb);
        }
      }
    }
    components.push(comp);
  }
  components.sort((a, b) => (b.length > 1 ? 1 : 0) - (a.length > 1 ? 1 : 0) || b.length - a.length);

  let maxRight = 480;
  let bandTopY = 24;
  /** @type {LayoutNode[]} */
  const singletons = [];

  for (const comp of components) {
    if (comp.length === 1) {
      singletons.push(comp[0]);
      continue;
    }

    const compKeys = new Set(comp.map((n) => n.key));
    /** @type {Set<string>} */
    const backEdges = new Set();
    /** @type {Map<string, 0 | 1 | 2>} */
    const color = new Map();
    const roots = [...comp].sort(
      (a, b) => a.visIn - b.visIn || a.lineIndex - b.lineIndex || a.key.localeCompare(b.key),
    );

    /** @param {string} u */
    const dfs = (u) => {
      color.set(u, 1);
      for (const v of fwd.get(u) ?? []) {
        if (!compKeys.has(v)) continue;
        const st = color.get(v) ?? 0;
        if (st === 1) {
          backEdges.add(`${u}->${v}`);
        } else if (st === 0) {
          dfs(v);
        }
      }
      color.set(u, 2);
    };
    for (const r of roots) {
      if ((color.get(r.key) ?? 0) === 0) dfs(r.key);
    }

    /** @type {Map<string, string[]>} */
    const dagOut = new Map();
    /** @type {Map<string, string[]>} */
    const dagIn = new Map();
    for (const n of comp) {
      dagOut.set(n.key, []);
      dagIn.set(n.key, []);
      n.rank = 0;
    }
    for (const l of links) {
      if (!compKeys.has(l.fromKey) || !compKeys.has(l.toKey) || l.fromKey === l.toKey) continue;
      if (backEdges.has(`${l.fromKey}->${l.toKey}`)) {
        dagOut.get(l.toKey)?.push(l.fromKey);
        dagIn.get(l.fromKey)?.push(l.toKey);
      } else {
        dagOut.get(l.fromKey)?.push(l.toKey);
        dagIn.get(l.toKey)?.push(l.fromKey);
      }
    }

    for (let iter = 0; iter < comp.length; iter++) {
      let changed = false;
      for (const n of comp) {
        const nextR = n.rank + 1;
        for (const v of dagOut.get(n.key) ?? []) {
          const dst = byKey.get(v);
          if (dst && dst.rank < nextR) {
            dst.rank = nextR;
            changed = true;
          }
        }
      }
      if (!changed) break;
    }

    for (const n of comp) {
      if ((dagIn.get(n.key)?.length ?? 0) === 0) {
        const outs = dagOut.get(n.key) ?? [];
        if (outs.length > 0) {
          let minChild = Number.POSITIVE_INFINITY;
          for (const v of outs) {
            const c = byKey.get(v);
            if (c) minChild = Math.min(minChild, c.rank);
          }
          if (Number.isFinite(minChild) && minChild > 1) {
            n.rank = minChild - 1;
          }
        }
      }
    }

    const minRank = Math.min(...comp.map((n) => n.rank));
    let maxRank = 0;
    for (const n of comp) {
      n.rank -= minRank;
      if (n.rank > maxRank) maxRank = n.rank;
    }

    /** @type {LayoutNode[][]} */
    const layers = Array.from({ length: maxRank + 1 }, () => []);
    for (const n of comp) layers[n.rank].push(n);
    for (const lay of layers) {
      lay.sort((a, b) => a.lineIndex - b.lineIndex || a.key.localeCompare(b.key));
    }

    /** @type {Map<string, number>} */
    const orderPos = new Map();
    const syncOrder = () => {
      for (const lay of layers) {
        for (let i = 0; i < lay.length; i++) orderPos.set(lay[i].key, i);
      }
    };
    syncOrder();

    for (let pass = 0; pass < 4; pass++) {
      for (let r = 1; r <= maxRank; r++) {
        layers[r].sort((a, b) => {
          const pa = dagIn.get(a.key) ?? [];
          const pb = dagIn.get(b.key) ?? [];
          const ba =
            pa.length > 0
              ? pa.reduce((s, k) => s + (orderPos.get(k) ?? 0), 0) / pa.length
              : (orderPos.get(a.key) ?? 0);
          const bb =
            pb.length > 0
              ? pb.reduce((s, k) => s + (orderPos.get(k) ?? 0), 0) / pb.length
              : (orderPos.get(b.key) ?? 0);
          return ba - bb || a.lineIndex - b.lineIndex;
        });
        syncOrder();
      }
      for (let r = maxRank - 1; r >= 0; r--) {
        layers[r].sort((a, b) => {
          const ca = dagOut.get(a.key) ?? [];
          const cb = dagOut.get(b.key) ?? [];
          const ba =
            ca.length > 0
              ? ca.reduce((s, k) => s + (orderPos.get(k) ?? 0), 0) / ca.length
              : (orderPos.get(a.key) ?? 0);
          const bb =
            cb.length > 0
              ? cb.reduce((s, k) => s + (orderPos.get(k) ?? 0), 0) / cb.length
              : (orderPos.get(b.key) ?? 0);
          return ba - bb || a.lineIndex - b.lineIndex;
        });
        syncOrder();
      }
    }

    const stepY = PILL_H + ROW_GAP;
    const tallestCount = Math.max(...layers.map((l) => l.length));
    const bandHeight = tallestCount * stepY - ROW_GAP;

    let cursorX = 28;
    for (let r = 0; r <= maxRank; r++) {
      const lay = layers[r];
      const rankW = lay.reduce((m, n) => Math.max(m, n.w), 96);
      const colHeight = lay.length * stepY - ROW_GAP;
      const startY = bandTopY + Math.round((bandHeight - colHeight) / 2);
      for (let i = 0; i < lay.length; i++) {
        lay[i].x = cursorX;
        lay[i].y = startY + i * stepY;
      }
      cursorX += rankW + RANK_GAP;
    }

    for (let relax = 0; relax < 2; relax++) {
      for (let r = 1; r <= maxRank; r++) {
        const lay = layers[r];
        if (lay.length >= tallestCount) continue;
        for (const n of lay) {
          const parents = dagIn.get(n.key) ?? [];
          if (parents.length > 0) {
            const avgY = parents.reduce((s, k) => s + (byKey.get(k)?.y ?? n.y), 0) / parents.length;
            n.y = Math.round(n.y * 0.3 + avgY * 0.7);
          }
        }
        for (let i = 1; i < lay.length; i++) {
          if (lay[i].y < lay[i - 1].y + stepY) lay[i].y = lay[i - 1].y + stepY;
        }
      }
    }

    let compMinY = Number.POSITIVE_INFINITY;
    let compMaxY = 0;
    for (const n of comp) {
      const pin = pinnedPos.get(n.key);
      if (pin) {
        n.x = pin.x;
        n.y = pin.y;
      }
      compMinY = Math.min(compMinY, n.y);
      compMaxY = Math.max(compMaxY, n.y + n.h);
      maxRight = Math.max(maxRight, n.x + n.w + 36);
    }
    if (compMinY < bandTopY) {
      const shift = bandTopY - compMinY;
      for (const n of comp) {
        if (!pinnedPos.has(n.key)) n.y += shift;
      }
      compMaxY += shift;
    }
    bandTopY = compMaxY + BAND_GAP;
  }

  if (singletons.length > 0) {
    let sx = 28;
    let sy = bandTopY;
    const shelfLimit = Math.max(680, maxRight - 36);
    for (const n of singletons) {
      n.rank = 0;
      const pin = pinnedPos.get(n.key);
      if (pin) {
        n.x = pin.x;
        n.y = pin.y;
      } else {
        if (sx > 28 && sx + n.w > shelfLimit) {
          sx = 28;
          sy += PILL_H + ROW_GAP;
        }
        n.x = sx;
        n.y = sy;
        sx += n.w + 18;
      }
      maxRight = Math.max(maxRight, n.x + n.w + 36);
    }
    bandTopY = sy + PILL_H + 24;
  }

  return {
    width: Math.max(640, Math.round(maxRight)),
    height: Math.max(280, Math.round(bandTopY)),
  };
}

/**
 * Compute progressive neighborhood layout for `expandedKeys` and their 1-hop neighbors.
 * Returns 0 nodes and 0 links when `expandedKeys` is empty (zero-paint cold start).
 *
 * @param {GraphIndex} index
 * @param {ReadonlySet<string>} expandedKeys
 * @param {GraphLayer} [layerFilter]
 * @param {ReadonlyMap<string, { x: number, y: number }>} [pinnedPos]
 * @param {number} [maxHopFanout]
 */
export function expandSubgraph(
  index,
  expandedKeys,
  layerFilter = "all",
  pinnedPos = new Map(),
  maxHopFanout = MAX_HOP_FANOUT,
) {
  if (expandedKeys.size === 0) {
    return {
      nodes: /** @type {LayoutNode[]} */ ([]),
      links: /** @type {GraphLink[]} */ ([]),
      cappedHops: 0,
      width: 640,
      height: 320,
    };
  }

  /** @type {Set<string>} */
  const visibleKeys = new Set();
  let cappedHops = 0;

  for (const seedKey of expandedKeys) {
    if (!index.nodes.has(seedKey)) continue;
    visibleKeys.add(seedKey);

    const outs = (index.outMap.get(seedKey) ?? []).filter(
      (l) => layerFilter === "all" || l.layer === layerFilter,
    );
    const ins = (index.inMap.get(seedKey) ?? []).filter(
      (l) => layerFilter === "all" || l.layer === layerFilter,
    );
    const combined = [...outs, ...ins];
    const slice = combined.slice(0, maxHopFanout);
    if (combined.length > maxHopFanout) cappedHops += combined.length - maxHopFanout;

    for (const l of slice) {
      visibleKeys.add(l.fromKey);
      visibleKeys.add(l.toKey);
    }
  }

  const visLinks = index.links.filter(
    (l) =>
      visibleKeys.has(l.fromKey) &&
      visibleKeys.has(l.toKey) &&
      (layerFilter === "all" || l.layer === layerFilter),
  );

  /** @type {Map<string, { in: number, out: number, targets: string[] }>} */
  const visStats = new Map();
  for (const k of visibleKeys) visStats.set(k, { in: 0, out: 0, targets: [] });
  for (const l of visLinks) {
    const a = visStats.get(l.fromKey);
    const b = visStats.get(l.toKey);
    const dstNode = index.nodes.get(l.toKey);
    if (a) {
      a.out += 1;
      if (dstNode) a.targets.push(dstNode.id);
    }
    if (b) b.in += 1;
  }

  /** @type {LayoutNode[]} */
  const nodes = [];
  for (const k of visibleKeys) {
    const base = index.nodes.get(k);
    if (!base) continue;
    const st = visStats.get(k) ?? { in: 0, out: 0, targets: [] };
    const totalLayerLinks =
      (index.outMap.get(k) ?? []).filter((l) => layerFilter === "all" || l.layer === layerFilter)
        .length +
      (index.inMap.get(k) ?? []).filter((l) => layerFilter === "all" || l.layer === layerFilter)
        .length;
    const hiddenDeg = Math.max(0, totalLayerLinks - (st.in + st.out));
    const isExpanded = expandedKeys.has(k);
    const hasBadge = !isExpanded && hiddenDeg > 0;
    const summary =
      st.targets.length > 0
        ? `${base.detail} · ${base.id} → ${st.targets.join(", ")}${hiddenDeg > 0 ? ` (+${hiddenDeg} more)` : ""}`
        : `${base.detail} · ${base.id} (in:${st.in}${hiddenDeg > 0 ? `, +${hiddenDeg} more` : ""})`;

    nodes.push({
      ...base,
      x: 0,
      y: 0,
      w: estimatePillWidth(base.id, hasBadge),
      h: PILL_H,
      rank: 0,
      expanded: isExpanded,
      hiddenDeg,
      visIn: st.in,
      visOut: st.out,
      summary,
    });
  }

  const bounds = layoutSugiyama(nodes, visLinks, pinnedPos);
  return {
    nodes,
    links: visLinks,
    cappedHops,
    width: bounds.width,
    height: bounds.height,
  };
}

/**
 * Intersect a ray from a stadium (capsule) pill's center `(cx, cy)` along unit vector `(ux, uy)`
 * with its rounded border, returning the exact perimeter point and outward normal.
 *
 * @param {{ x: number, y: number, w?: number, h?: number }} box
 * @param {number} ux
 * @param {number} uy
 * @param {number} [pad]
 */
export function stadiumRayAnchor(box, ux, uy, pad = 0) {
  const w = (box.w ?? 136) + pad * 2;
  const h = (box.h ?? PILL_H) + pad * 2;
  const cx = box.x - pad + w / 2;
  const cy = box.y - pad + h / 2;
  const r = h / 2;
  const halfFlat = Math.max(0, w / 2 - r);

  if (Math.abs(uy) > 1e-6) {
    const tFlat = r / Math.abs(uy);
    const xHit = ux * tFlat;
    if (Math.abs(xHit) <= halfFlat + 1e-4) {
      return {
        x: cx + xHit,
        y: cy + Math.sign(uy) * r,
        nx: ux * 0.35,
        ny: Math.sign(uy),
      };
    }
  }

  const capX = ux >= 0 ? halfFlat : -halfFlat;
  const bHalf = ux * capX;
  const disc = Math.max(0, bHalf * bHalf - (capX * capX - r * r));
  const tCap = bHalf + Math.sqrt(disc);
  const px = ux * tCap;
  const py = uy * tCap;
  const nLen = Math.hypot(px - capX, py) || 1;
  return {
    x: cx + px,
    y: cy + py,
    nx: (px - capX) / nLen,
    ny: py / nLen,
  };
}

/**
 * Compute smooth 360-degree cubic Bezier SVG path `d` between two 1-line stadium pills.
 * @param {{ x: number, y: number, w?: number, h?: number }} src
 * @param {{ x: number, y: number, w?: number, h?: number }} dst
 * @returns {string}
 */
export function pillEdgePath(src, dst) {
  const sw = src.w ?? 136;
  const sh = src.h ?? PILL_H;
  const dw = dst.w ?? 136;
  const dh = dst.h ?? PILL_H;
  const scx = src.x + sw / 2;
  const scy = src.y + sh / 2;
  const dcx = dst.x + dw / 2;
  const dcy = dst.y + dh / 2;

  const dx = dcx - scx;
  const dy = dcy - scy;
  const centerDist = Math.hypot(dx, dy) || 1;
  const ux = dx / centerDist;
  const uy = dy / centerDist;

  const p0 = stadiumRayAnchor(src, ux, uy, 0.5);
  const p1 = stadiumRayAnchor(dst, -ux, -uy, 2.0);
  const span = Math.hypot(p1.x - p0.x, p1.y - p0.y);
  const lead = Math.max(24, Math.min(108, span * 0.4));

  const c1x = p0.x + (p0.nx * 0.65 + ux * 0.35) * lead;
  const c1y = p0.y + (p0.ny * 0.65 + uy * 0.35) * lead;
  const c2x = p1.x + (p1.nx * 0.65 - ux * 0.35) * lead;
  const c2y = p1.y + (p1.ny * 0.65 - uy * 0.35) * lead;

  return `M${p0.x.toFixed(1)},${p0.y.toFixed(1)} C${c1x.toFixed(1)},${c1y.toFixed(1)} ${c2x.toFixed(1)},${c2y.toFixed(1)} ${p1.x.toFixed(1)},${p1.y.toFixed(1)}`;
}
