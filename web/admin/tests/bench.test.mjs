import assert from "node:assert/strict";
import { performance } from "node:perf_hooks";
import { describe, it } from "node:test";
import { buildGraphLayout, indexCanonGraph } from "../src/graph.js";
import { computeLineDiff, diffInlineSpan, validateCanonLines } from "../src/highlight.js";

/** @param {number} count */
function buildSyntheticCanon(count) {
  const lines = ['{"$schema":"./schemas/exert.v1.json","kind":"meta","root":"."}'];
  for (let i = 1; i < count; i++) {
    const mod = i % 4;
    const speed = i % 2 === 0 ? "fast" : "slow";
    if (mod === 0) {
      lines.push(
        `{"kind":"gate","id":"g_${i}","needs":["t_${Math.max(3, i - 1)}"],"tags":{"speed":"${speed}","stack":["rust"]},"cmd":["true"]}`,
      );
    } else if (mod === 1) {
      lines.push(`{"kind":"fact","id":"f_${i}","default":{"threshold":90,"tag":"v${i}"}}`);
    } else if (mod === 2) {
      lines.push(
        `{"kind":"edge","id":"e_${i}","from":"dev","on":"ev_${i}","to":"checked","gates":["g_${Math.max(4, i - 2)}"]}`,
      );
    } else {
      lines.push(
        `{"kind":"tool","id":"t_${i}","tags":{"speed":"${speed}"},"cmd":["bin/tool","$f_${Math.max(1, i - 2)}"]}`,
      );
    }
  }
  return `${lines.join("\n")}\n`;
}

/**
 * @param {string} name
 * @param {number} iterations
 * @param {() => void} fn
 */
function runBench(name, iterations, fn) {
  for (let w = 0; w < 10; w++) fn();
  /** @type {number[]} */
  const samples = [];
  for (let i = 0; i < iterations; i++) {
    const t0 = performance.now();
    fn();
    samples.push(performance.now() - t0);
  }
  samples.sort((a, b) => a - b);
  const avgMs = samples.reduce((acc, x) => acc + x, 0) / iterations;
  const p95Ms = samples[Math.floor(iterations * 0.95)] ?? avgMs;
  console.log(
    JSON.stringify({
      bench: name,
      iterations,
      avg_ms: Number(avgMs.toFixed(4)),
      p95_ms: Number(p95Ms.toFixed(4)),
    }),
  );
  return { avgMs, p95Ms };
}

describe("admin/src_highlight & src_graph performance benchmarks", () => {
  const saved100 = buildSyntheticCanon(100);
  const saved500 = buildSyntheticCanon(500);
  const edited100 = (() => {
    const arr = saved100.split("\n");
    arr.splice(25, 0, '{"kind":"gate","id":"g_inserted","tags":{"speed":"fast"},"cmd":["true"]}');
    const modRec = JSON.parse(arr[60]);
    modRec.enabled = false;
    arr[60] = JSON.stringify(modRec);
    return arr.join("\n");
  })();

  it("validates a 100-line v0.6.0 JSONL canon in < 6ms p95", () => {
    const { p95Ms } = runBench("validateCanonLines_100", 150, () => {
      assert.equal(validateCanonLines(edited100).length, 0);
    });
    assert.ok(p95Ms < 6, `Expected validateCanonLines p95 < 6ms, got ${p95Ms.toFixed(3)}ms`);
  });

  it("computes LCS line diff on 100-line canon in < 6ms p95", () => {
    const { p95Ms } = runBench("computeLineDiff_LCS_100", 150, () => {
      const d = computeLineDiff(saved100, edited100);
      assert.equal(d.added, 1);
      assert.equal(d.modified, 1);
    });
    assert.ok(p95Ms < 6, `Expected computeLineDiff p95 < 6ms, got ${p95Ms.toFixed(3)}ms`);
  });

  it("computes inline character diff spans in < 0.5ms p95", () => {
    const oldLine = '{"kind":"gate","id":"x05","cmd":["lint"]}';
    const newLine = '{"kind":"gate","id":"x05","cmd":["lint"],"enabled":false}';
    const { p95Ms } = runBench("diffInlineSpan", 1000, () => {
      assert.equal(diffInlineSpan(oldLine, newLine).addMid, ',"enabled":false');
    });
    assert.ok(p95Ms < 0.5, `Expected diffInlineSpan p95 < 0.5ms, got ${p95Ms.toFixed(3)}ms`);
  });

  it("indexes 500-line canon and solves lmnop/davis/da/topology layout inside 16ms frame budget", () => {
    const { p95Ms: idxP95 } = runBench("indexCanonGraph_500", 60, () => {
      const g = indexCanonGraph(saved500);
      assert.ok(g.edges.length > 200);
    });
    assert.ok(idxP95 < 16, `Expected 500-line index p95 < 16ms, got ${idxP95.toFixed(3)}ms`);

    const idx100 = indexCanonGraph(saved100);
    const activeTags = new Map([["speed", new Set(["fast"])]]);
    const { p95Ms: layP95 } = runBench("buildGraphLayout_100_topology", 60, () => {
      const res = buildGraphLayout(idx100, { layer: "all", activeTags });
      assert.ok(res.layout.nodes.length >= 90);
    });
    assert.ok(layP95 < 16, `Expected 100-node topology p95 < 16ms, got ${layP95.toFixed(3)}ms`);
  });
});
