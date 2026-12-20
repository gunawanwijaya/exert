// @ts-check
import { topology } from "lmnop/davis/da/topology";

/**
 * @typedef {{
 *   key: string,
 *   id: string,
 *   kind: string,
 *   enabled: boolean,
 *   onDisabled: "reject" | "pass",
 *   lineIndex: number,
 *   tags: Record<string, string | string[]>,
 *   layer: "fsa" | "dag" | "rbac" | "meta",
 * }} GraphNodeMeta
 *
 * @typedef {{
 *   id: string,
 *   from: string,
 *   to: string,
 *   rel: string,
 *   layer: "fsa" | "dag" | "rbac",
 *   fault: boolean,
 *   needs: boolean,
 * }} GraphEdgeMeta
 *
 * @typedef {{
 *   nodes: Map<string, GraphNodeMeta>,
 *   edges: GraphEdgeMeta[],
 *   adj: Map<string, Set<string>>,
 *   inAdj: Map<string, Set<string>>,
 *   outAdj: Map<string, Set<string>>,
 *   byLine: Map<number, string>,
 *   tagAxes: Map<string, { mode: "mutex" | "set", values: Set<string> }>,
 * }} CanonGraphIndex
 */

const REF_RE = /^(?:\.\.\.)?\$([a-zA-Z0-9_.-]+)/;

/**
 * Extract $id root references from a cmd array, args value, stdin, or env map.
 * @param {Record<string, unknown>} rec
 * @returns {Set<string>}
 */
function extractDataRefs(rec) {
  /** @type {Set<string>} */
  const out = new Set();
  /** @param {unknown} v */
  const visit = (v) => {
    if (typeof v === "string") {
      const m = REF_RE.exec(v);
      if (m) {
        const root = m[1].split(".")[0];
        if (root && root !== "root") out.add(root);
      }
      return;
    }
    if (Array.isArray(v)) {
      for (const item of v) visit(item);
      return;
    }
    if (v && typeof v === "object") {
      for (const val of Object.values(v)) visit(val);
    }
  };
  visit(rec.cmd);
  visit(rec.args);
  visit(rec.stdin);
  visit(rec.env);
  return out;
}

/**
 * Normalize a record's tags object into clean string | string[] map and accumulate axes.
 * @param {unknown} rawTags
 * @param {Map<string, { mode: "mutex" | "set", values: Set<string> }>} tagAxes
 * @returns {Record<string, string | string[]>}
 */
function collectTags(rawTags, tagAxes) {
  /** @type {Record<string, string | string[]>} */
  const tags = {};
  if (!rawTags || typeof rawTags !== "object" || Array.isArray(rawTags)) return tags;
  for (const [k, v] of Object.entries(rawTags)) {
    if (typeof v === "string") {
      tags[k] = v;
      let axis = tagAxes.get(k);
      if (!axis) {
        axis = { mode: "mutex", values: new Set() };
        tagAxes.set(k, axis);
      }
      axis.values.add(v);
    } else if (Array.isArray(v)) {
      const vals = v.filter((x) => typeof x === "string");
      if (vals.length > 0) {
        tags[k] = vals;
        let axis = tagAxes.get(k);
        if (!axis) {
          axis = { mode: "set", values: new Set() };
          tagAxes.set(k, axis);
        }
        for (const item of vals) axis.values.add(item);
      }
    }
  }
  return tags;
}

/**
 * Parse raw JSONL into an indexed canon graph with tags, needs, data refs, FSA edges, and RBAC links.
 * @param {string} raw
 * @returns {CanonGraphIndex}
 */
export function indexCanonGraph(raw) {
  /** @type {Map<string, GraphNodeMeta>} */
  const nodes = new Map();
  /** @type {GraphEdgeMeta[]} */
  const edges = [];
  /** @type {Map<string, Set<string>>} */
  const adj = new Map();
  /** @type {Map<string, Set<string>>} */
  const inAdj = new Map();
  /** @type {Map<string, Set<string>>} */
  const outAdj = new Map();
  /** @type {Map<number, string>} */
  const byLine = new Map();
  /** @type {Map<string, { mode: "mutex" | "set", values: Set<string> }>} */
  const tagAxes = new Map();
  /** @type {Array<{ lineIndex: number, rec: Record<string, unknown> }>} */
  const parsed = [];
  /** @type {Map<string, string>} */
  const idToKey = new Map();

  const lines = raw.split("\n");
  for (let i = 0; i < lines.length; i++) {
    const trimmed = lines[i].trim();
    if (!trimmed) continue;
    try {
      const rec = JSON.parse(trimmed);
      if (!rec || typeof rec !== "object" || Array.isArray(rec)) continue;
      parsed.push({ lineIndex: i, rec });
    } catch {
      // skip invalid rows while editing
    }
  }

  /** @param {GraphNodeMeta} meta */
  const upsertNode = (meta) => {
    nodes.set(meta.key, meta);
    if (!adj.has(meta.key)) adj.set(meta.key, new Set());
    if (!inAdj.has(meta.key)) inAdj.set(meta.key, new Set());
    if (!outAdj.has(meta.key)) outAdj.set(meta.key, new Set());
    if (meta.lineIndex >= 0) byLine.set(meta.lineIndex, meta.key);
    idToKey.set(meta.id, meta.key);
  };

  /** @param {string} stateId @param {number} [lineIndex] */
  const ensureState = (stateId, lineIndex = -1) => {
    const key = `state:${stateId}`;
    if (!nodes.has(key)) {
      upsertNode({
        key,
        id: stateId,
        kind: "state",
        enabled: true,
        onDisabled: "reject",
        lineIndex,
        tags: {},
        layer: "fsa",
      });
    }
    return key;
  };

  /** @type {Set<string>} */
  const edgeDedup = new Set();
  /**
   * @param {string} from
   * @param {string} to
   * @param {string} rel
   * @param {"fsa" | "dag" | "rbac"} layer
   * @param {{ fault?: boolean, needs?: boolean }} [flags]
   */
  const addEdge = (from, to, rel, layer, flags = {}) => {
    if (!nodes.has(from) || !nodes.has(to)) return;
    const id = `${from}|${rel}|${to}`;
    if (edgeDedup.has(id)) return;
    edgeDedup.add(id);
    edges.push({
      id,
      from,
      to,
      rel,
      layer,
      fault: Boolean(flags.fault),
      needs: Boolean(flags.needs),
    });
    adj.get(from)?.add(to);
    adj.get(to)?.add(from);
    outAdj.get(from)?.add(to);
    inAdj.get(to)?.add(from);
  };

  for (const { lineIndex, rec } of parsed) {
    const kind = typeof rec.kind === "string" ? rec.kind : "";
    const id = typeof rec.id === "string" ? rec.id : "";
    if (!kind || kind === "meta" || !id) continue;
    const enabled = rec.enabled !== false;
    const onDisabled = rec.on_disabled === "pass" ? "pass" : "reject";
    const tags = collectTags(rec.tags, tagAxes);
    /** @type {"fsa" | "dag" | "rbac" | "meta"} */
    const layer =
      kind === "state" || kind === "edge"
        ? "fsa"
        : kind === "acl" || kind === "actor"
          ? "rbac"
          : kind === "decision"
            ? "meta"
            : "dag";
    upsertNode({ key: `${kind}:${id}`, id, kind, enabled, onDisabled, lineIndex, tags, layer });
  }

  for (const { rec } of parsed) {
    const kind = typeof rec.kind === "string" ? rec.kind : "";
    const id = typeof rec.id === "string" ? rec.id : "";
    if (!kind || !id) continue;
    const srcKey = `${kind}:${id}`;

    if (kind === "edge") {
      if (typeof rec.from === "string" && rec.from) {
        addEdge(ensureState(rec.from), srcKey, "from", "fsa");
      }
      if (typeof rec.to === "string" && rec.to) {
        addEdge(srcKey, ensureState(rec.to), "to", "fsa");
      }
      if (typeof rec.fault_to === "string" && rec.fault_to) {
        addEdge(srcKey, ensureState(rec.fault_to), "fault_to", "fsa", { fault: true });
      }
      if (Array.isArray(rec.gates)) {
        for (const g of rec.gates) {
          if (typeof g === "string" && idToKey.has(g)) {
            addEdge(srcKey, /** @type {string} */ (idToKey.get(g)), "gate", "fsa");
          }
        }
      }
      if (Array.isArray(rec.effects)) {
        for (const eff of rec.effects) {
          if (typeof eff === "string" && idToKey.has(eff)) {
            addEdge(srcKey, /** @type {string} */ (idToKey.get(eff)), "effect", "fsa");
          }
        }
      }
    } else if (kind === "tool" || kind === "gate") {
      for (const ref of extractDataRefs(rec)) {
        const depKey = idToKey.get(ref);
        if (depKey) addEdge(depKey, srcKey, "reads", "dag");
      }
      if (Array.isArray(rec.needs)) {
        for (const req of rec.needs) {
          if (typeof req === "string") {
            const depKey = idToKey.get(req);
            if (depKey) addEdge(depKey, srcKey, "needs", "dag", { needs: true });
          }
        }
      }
    } else if (kind === "actor" && Array.isArray(rec.roles)) {
      for (const role of rec.roles) {
        if (typeof role === "string" && idToKey.has(role)) {
          addEdge(srcKey, /** @type {string} */ (idToKey.get(role)), "role", "rbac");
        }
      }
    }
  }

  return { nodes, edges, adj, inAdj, outAdj, byLine, tagAxes };
}

/**
 * Check whether a node matches active tag spotlight filters.
 * @param {GraphNodeMeta} node
 * @param {Map<string, Set<string>>} activeTags
 * @returns {boolean}
 */
export function nodeMatchesTagFilter(node, activeTags) {
  if (activeTags.size === 0) return true;
  for (const [axis, wanted] of activeTags) {
    if (wanted.size === 0) continue;
    const raw = node.tags[axis];
    if (raw === undefined) return false;
    if (typeof raw === "string") {
      if (!wanted.has(raw)) return false;
    } else if (!raw.some((v) => wanted.has(v))) {
      return false;
    }
  }
  return true;
}

/**
 * Drop redundant direct edge->gate arrows when the target gate is already reachable from another
 * gate on the same edge via DAG needs/reads chains.
 * @param {GraphEdgeMeta[]} edges
 * @returns {GraphEdgeMeta[]}
 */
function reduceTransitiveGateEdges(edges) {
  /** @type {Map<string, string[]>} */
  const dagOut = new Map();
  /** @type {Map<string, Set<string>>} */
  const edgeGates = new Map();

  for (const e of edges) {
    if (e.layer === "dag") {
      let list = dagOut.get(e.from);
      if (!list) {
        list = [];
        dagOut.set(e.from, list);
      }
      list.push(e.to);
    } else if (e.rel === "gate") {
      let set = edgeGates.get(e.from);
      if (!set) {
        set = new Set();
        edgeGates.set(e.from, set);
      }
      set.add(e.to);
    }
  }

  if (dagOut.size === 0 || edgeGates.size === 0) return edges;

  /** @type {Map<string, Set<string>>} */
  const reachCache = new Map();
  /** @param {string} start */
  const reachableFrom = (start) => {
    const cached = reachCache.get(start);
    if (cached) return cached;
    /** @type {Set<string>} */
    const visited = new Set();
    const stack = [...(dagOut.get(start) ?? [])];
    while (stack.length > 0) {
      const cur = /** @type {string} */ (stack.pop());
      if (visited.has(cur)) continue;
      visited.add(cur);
      const nexts = dagOut.get(cur);
      if (nexts) {
        for (const n of nexts) {
          if (!visited.has(n)) stack.push(n);
        }
      }
    }
    reachCache.set(start, visited);
    return visited;
  };

  return edges.filter((e) => {
    if (e.rel !== "gate") return true;
    const peers = edgeGates.get(e.from);
    if (!peers || peers.size <= 1) return true;
    for (const peer of peers) {
      if (peer !== e.to && reachableFrom(peer).has(e.to)) {
        return false;
      }
    }
    return true;
  });
}

/**
 * Solve a doubled-scale LR layout via lmnop/davis/da/topology with progressive (n)/(m) side
 * collapsing, optional transitive reduction, orphan hiding, tag spotlight, and live status badges.
 * @param {CanonGraphIndex} index
 * @param {{
 *   layer?: "all" | "fsa" | "dag" | "rbac",
 *   activeTags?: Map<string, Set<string>>,
 *   gateStatus?: Map<string, "pass" | "fail" | "waived" | "running">,
 *   selectedKey?: string | null,
 *   includeOrphans?: boolean,
 *   transitiveReduce?: boolean,
 *   collapsedIn?: Set<string>,
 *   collapsedOut?: Set<string>,
 * }} [opts]
 */
export function buildGraphLayout(index, opts = {}) {
  const layer = opts.layer ?? "all";
  const activeTags = opts.activeTags ?? new Map();
  const gateStatus = opts.gateStatus ?? new Map();
  const selectedKey = opts.selectedKey ?? null;
  const includeOrphans = opts.includeOrphans ?? true;
  const transitiveReduce = opts.transitiveReduce ?? true;
  const collapsedIn = opts.collapsedIn ?? new Set();
  const collapsedOut = opts.collapsedOut ?? new Set();

  const rawLayerEdges = index.edges.filter((e) => layer === "all" || e.layer === layer);
  const layerEdges =
    layer === "all" && transitiveReduce ? reduceTransitiveGateEdges(rawLayerEdges) : rawLayerEdges;

  /** @type {Map<string, Set<string>>} */
  const lIn = new Map();
  /** @type {Map<string, Set<string>>} */
  const lOut = new Map();
  /** @type {Set<string>} */
  const connectedKeys = new Set();

  for (const e of layerEdges) {
    connectedKeys.add(e.from);
    connectedKeys.add(e.to);
    let outSet = lOut.get(e.from);
    if (!outSet) {
      outSet = new Set();
      lOut.set(e.from, outSet);
    }
    outSet.add(e.to);
    let inSet = lIn.get(e.to);
    if (!inSet) {
      inSet = new Set();
      lIn.set(e.to, inSet);
    }
    inSet.add(e.from);
  }

  /** @type {Set<string>} */
  const baseKeys = new Set(connectedKeys);
  for (const node of index.nodes.values()) {
    if (layer === "all") {
      if (node.kind === "decision") continue;
      if (includeOrphans || connectedKeys.has(node.key)) baseKeys.add(node.key);
    } else if (node.layer === layer) {
      if (includeOrphans || connectedKeys.has(node.key)) baseKeys.add(node.key);
    }
  }

  /** @type {GraphEdgeMeta[]} */
  const activeEdges = layerEdges.filter(
    (e) =>
      baseKeys.has(e.from) &&
      baseKeys.has(e.to) &&
      !collapsedOut.has(e.from) &&
      !collapsedIn.has(e.to),
  );

  /** @type {Set<string>} */
  const hasActiveEdge = new Set();
  for (const e of activeEdges) {
    hasActiveEdge.add(e.from);
    hasActiveEdge.add(e.to);
  }
  /** @type {Set<string>} */
  const visibleKeys = new Set();
  for (const k of baseKeys) {
    if (
      !connectedKeys.has(k) ||
      hasActiveEdge.has(k) ||
      collapsedIn.has(k) ||
      collapsedOut.has(k) ||
      selectedKey === k
    ) {
      visibleKeys.add(k);
    }
  }

  /** @type {Set<string>} */
  const matchedKeys = new Set();
  /** @type {import("lmnop/davis/da/topology").TopologyNodeInput[]} */
  const topoNodes = [];
  for (const key of visibleKeys) {
    const meta = index.nodes.get(key);
    if (!meta) continue;
    const matched = nodeMatchesTagFilter(meta, activeTags);
    if (matched) matchedKeys.add(key);
    const status = gateStatus.get(meta.id);
    const inDeg = lIn.get(key)?.size ?? 0;
    const outDeg = lOut.get(key)?.size ?? 0;
    const isInCollapsed = collapsedIn.has(key);
    const isOutCollapsed = collapsedOut.has(key);
    const classes = [
      "exert-gnode",
      `kind-${meta.kind}`,
      meta.enabled ? "" : "is-disabled",
      matched ? "" : "is-dimmed",
      status ? `is-${status}` : "",
      selectedKey === key ? "is-selected" : "",
    ]
      .filter(Boolean)
      .join(" ");
    const tagSummary = Object.entries(meta.tags)
      .map(([k, v]) => `${k}=${Array.isArray(v) ? v.join(",") : v}`)
      .join(" ");
    const portExtra = (inDeg > 0 ? 28 : 0) + (outDeg > 0 ? 28 : 0);
    const width = Math.min(320, Math.max(108, Math.round(meta.id.length * 8.4 + 42 + portExtra)));
    topoNodes.push({
      id: key,
      label: meta.id,
      width,
      class: classes,
      attrs: {
        "data-key": key,
        "data-kind": meta.kind,
        "data-line": meta.lineIndex,
        "data-tags": tagSummary,
        "data-status": status ?? "",
        "data-enabled": meta.enabled ? "1" : "0",
        "data-in": inDeg,
        "data-out": outDeg,
        "data-in-collapsed": isInCollapsed ? "1" : "0",
        "data-out-collapsed": isOutCollapsed ? "1" : "0",
      },
    });
  }

  /** @type {import("lmnop/davis/da/topology").TopologyEdgeInput[]} */
  const topoEdges = [];
  for (const e of activeEdges) {
    if (!visibleKeys.has(e.from) || !visibleKeys.has(e.to)) continue;
    const edgeDimmed = activeTags.size > 0 && !matchedKeys.has(e.from) && !matchedKeys.has(e.to);
    const roleCls =
      e.rel === "from" || e.rel === "to"
        ? "is-fsa"
        : e.rel === "gate" || e.rel === "effect"
          ? "is-gate"
          : e.rel === "reads"
            ? "is-reads"
            : e.rel === "role"
              ? "is-rbac"
              : "";
    const classes = [
      "exert-gedge",
      roleCls,
      e.fault ? "is-fault" : "",
      e.needs ? "is-needs" : "",
      edgeDimmed ? "is-dimmed" : "",
    ]
      .filter(Boolean)
      .join(" ");
    const showLabel =
      e.rel === "from" ||
      e.rel === "to" ||
      e.rel === "fault_to" ||
      e.rel === "role" ||
      !transitiveReduce ||
      selectedKey === e.from ||
      selectedKey === e.to;
    topoEdges.push({
      id: e.id,
      from: e.from,
      to: e.to,
      label: showLabel ? e.rel : undefined,
      arrow: "forward",
      class: classes,
    });
  }

  const layout = topology(
    { nodes: topoNodes, edges: topoEdges },
    { direction: "LR", nodeWidth: 180, nodeHeight: 48, rankGap: 136, nodeGap: 34 },
  );

  return {
    layout,
    totalNodes: index.nodes.size,
    visibleNodes: topoNodes.length,
    matchedNodes: matchedKeys.size,
    orphanCount: Math.max(0, index.nodes.size - connectedKeys.size),
  };
}
