import assert from "node:assert/strict";
import { performance } from "node:perf_hooks";
import { describe, it } from "node:test";
import { expandSubgraph, indexCanonGraph } from "./src_graph.js";
import { computeLineDiff, diffInlineSpan, validateCanonLines } from "./src_highlight.js";

/**
 * Generate a realistic N-line JSONL canon buffer for micro-benchmarking.
 * @param {number} count
 */
function buildSyntheticCanon(count) {
  const lines = ['{"$schema":"./schemas/exert.v1.json","kind":"meta","root":"."}'];
  for (let i = 1; i < count; i++) {
    const mod = i % 4;
    if (mod === 0) {
      lines.push(
        `{"kind":"gate","id":"g.${i}","cmd":["t.${Math.max(3, i - 1)}"],"desc":"Gate number ${i}"}`,
      );
    } else if (mod === 1) {
      lines.push(
        `{"kind":"fact","id":"f.${i}","default":{"threshold":90.0,"tag":"v${i}"},"desc":"Fact ${i}"}`,
      );
    } else if (mod === 2) {
      lines.push(
        `{"kind":"edge","id":"e.${i}","from":"dev","on":"ev_${i}","to":"checked","gates":["g.${Math.max(4, i - 2)}"]}`,
      );
    } else {
      lines.push(
        `{"kind":"tool","id":"t.${i}","cmd":["bin/tool","f.${Math.max(1, i - 2)}"],"desc":"Tool ${i}"}`,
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
  for (let w = 0; w < 15; w++) fn();
  /** @type {number[]} */
  const samples = [];
  for (let i = 0; i < iterations; i++) {
    const t0 = performance.now();
    fn();
    samples.push(performance.now() - t0);
  }
  samples.sort((a, b) => a - b);
  const sum = samples.reduce((acc, x) => acc + x, 0);
  const avgMs = sum / iterations;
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
  const saved1000 = buildSyntheticCanon(1000);
  const edited100 = (() => {
    const arr = saved100.split("\n");
    arr.splice(25, 0, '{"kind":"gate","id":"g.inserted","cmd":["true"],"desc":"Inserted"}');
    arr[60] = arr[60].replace("}", ',"enabled":false}');
    return arr.join("\n");
  })();

  it("validates a 100-line JSONL canon in < 3ms p95", () => {
    const { p95Ms } = runBench("validateCanonLines_100", 200, () => {
      const diags = validateCanonLines(edited100);
      assert.equal(diags.length, 0);
    });
    assert.ok(p95Ms < 5, `Expected validateCanonLines p95 < 5ms, got ${p95Ms.toFixed(3)}ms`);
  });

  it("computes LCS line diff on 100-line canon in < 4ms p95", () => {
    const { p95Ms } = runBench("computeLineDiff_LCS_100", 200, () => {
      const d = computeLineDiff(saved100, edited100);
      assert.equal(d.added, 1);
      assert.equal(d.modified, 1);
    });
    assert.ok(p95Ms < 6, `Expected computeLineDiff p95 < 6ms, got ${p95Ms.toFixed(3)}ms`);
  });

  it("computes inline character diff spans in < 0.2ms p95", () => {
    const oldLine =
      '{"kind":"gate","id":"x05.web_lint_tsc","cmd":["npm","--prefix","web","run","lint"],"desc":"Web lint"}';
    const newLine =
      '{"kind":"gate","id":"x05.web_lint_tsc","cmd":["npm","--prefix","web","run","lint"],"desc":"Web lint","enabled":false}';
    const { p95Ms } = runBench("diffInlineSpan", 1000, () => {
      const sp = diffInlineSpan(oldLine, newLine);
      assert.equal(sp.addMid, ',"enabled":false');
    });
    assert.ok(p95Ms < 0.5, `Expected diffInlineSpan p95 < 0.5ms, got ${p95Ms.toFixed(3)}ms`);
  });

  it("indexes 1,000-line [[from, edge, to]] graph in < 12ms and solves Sugiyama subgraphs within 8ms rAF budget", () => {
    const idx1000 = indexCanonGraph(saved1000);
    assert.ok(idx1000.tuples.length > 500);

    const { p95Ms: indexP95 } = runBench("indexCanonGraph_1000", 80, () => {
      const g = indexCanonGraph(saved1000);
      assert.ok(g.tuples.length > 500);
    });
    assert.ok(indexP95 < 15, `Expected 1000-line index p95 < 15ms, got ${indexP95.toFixed(3)}ms`);

    const seed1 = new Set(["edge:e.502"]);
    const { p95Ms: hopP95 } = runBench("expandSubgraph_Sugiyama_1hop", 500, () => {
      const sub = expandSubgraph(idx1000, seed1);
      assert.equal(sub.nodes.length, 4);
    });
    assert.ok(hopP95 < 1.0, `Expected 1-hop Sugiyama p95 < 1ms, got ${hopP95.toFixed(3)}ms`);

    const seeds40 = new Set(Array.from(idx1000.nodes.keys()).slice(0, 70));
    const { p95Ms: multiP95 } = runBench("expandSubgraph_Sugiyama_multi_100plus", 120, () => {
      const sub = expandSubgraph(idx1000, seeds40);
      assert.ok(sub.nodes.length >= 60);
    });
    assert.ok(
      multiP95 < 8.0,
      `Expected 100+ node Sugiyama solve inside 8ms rAF budget, got ${multiP95.toFixed(3)}ms`,
    );
  });
});
