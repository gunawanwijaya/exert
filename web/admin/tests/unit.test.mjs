import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { createClient, ExertClientError } from "../src/client.js";
import { buildGraphLayout, indexCanonGraph, nodeMatchesTagFilter } from "../src/graph.js";
import {
  computeLineDiff,
  diffInlineSpan,
  formatLineNo,
  validateCanonLines,
} from "../src/highlight.js";

describe("admin/src_highlight v0.6.0 unit & negative guards", () => {
  it("pads 1-based line numbers to totalLines width", () => {
    assert.equal(formatLineNo(1, 9), ":1");
    assert.equal(formatLineNo(3, 18), ":03");
    assert.equal(formatLineNo(7, 120), ":007");
  });

  it("forbids internal and duplicate trailing blank lines while allowing one trailing EOF newline", () => {
    const valid = [
      '{"kind":"meta","root":"."}',
      '{"kind":"state","id":"dev","tags":{"stage":"open"}}',
      '{"kind":"fact","id":"f1","default":"ok"}',
      "",
    ].join("\n");
    assert.equal(validateCanonLines(valid).length, 0);

    const internalBlank = [
      '{"kind":"meta","root":"."}',
      "",
      '{"kind":"fact","id":"f1","default":"ok"}',
    ].join("\n");
    const diags = validateCanonLines(internalBlank);
    assert.equal(diags.length, 1);
    assert.equal(diags[0].lineIndex, 1);
  });

  it("enforces v0.6.0 lowercase tags, mutex-vs-set consistency, removed global, on_disabled, and actor XOR", () => {
    const bad = [
      '{"kind":"gate","id":"g1","global":true,"cmd":["true"]}',
      '{"kind":"gate","id":"g2","on_disabled":"maybe","cmd":["true"]}',
      '{"kind":"gate","id":"g3","tags":{"speed":"FAST"},"cmd":["true"]}',
      '{"kind":"gate","id":"g4","tags":{"axis":"one"},"cmd":["true"]}',
      '{"kind":"gate","id":"g5","tags":{"axis":["one","two"]},"cmd":["true"]}',
      '{"kind":"actor","id":"a1","kdf_env":"K1","token_env":"T1"}',
      '{"kind":"edge","id":"e1","from":"dev","on":""}',
    ].join("\n");
    const diags = validateCanonLines(bad);
    assert.ok(diags.some((d) => d.lineIndex === 0 && d.message.includes("'global' was removed")));
    assert.ok(diags.some((d) => d.lineIndex === 1 && d.message.includes("on_disabled")));
    assert.ok(diags.some((d) => d.lineIndex === 2 && d.message.includes("^[a-z]")));
    assert.ok(diags.some((d) => d.lineIndex === 4 && d.message.includes("was declared as mutex")));
    assert.ok(diags.some((d) => d.lineIndex === 5 && d.message.includes("strict XOR")));
    assert.ok(diags.some((d) => d.lineIndex === 6 && d.message.includes("edge 'on'")));
    assert.ok(diags.some((d) => d.lineIndex === 6 && d.message.includes("edge missing 'to'")));

    const idChecks = [
      '{"kind":"tool","id":"x03.size","cmd":["true"]}',
      '{"kind":"fact","id":"1bad"}',
      '{"kind":"fact","id":"a23456789012345678901234567890123"}',
      '{"kind":"gate","id":"x08-living_docs","cmd":["true"]}',
      '{"kind":"tool","id":"x03_size","cmd":["true"]}',
    ].join("\n");
    const idDiags = validateCanonLines(idChecks);
    assert.equal(idDiags.length, 3);
    assert.deepEqual(
      idDiags.map((d) => d.lineIndex),
      [0, 1, 2],
    );
  });

  it("computes inline diff spans and LCS line diffs without shift-marking", () => {
    const sp = diffInlineSpan(
      '{"kind":"gate","id":"g1","cmd":["true"]}',
      '{"kind":"gate","id":"g1","cmd":["true"],"enabled":false}',
    );
    assert.equal(sp.delMid, "");
    assert.equal(sp.addMid, ',"enabled":false');

    const saved = [
      '{"kind":"meta","root":"."}',
      '{"kind":"gate","id":"g1","cmd":["true"]}',
      '{"kind":"gate","id":"g2","cmd":["true"]}',
    ].join("\n");
    const inserted = [
      '{"kind":"meta","root":"."}',
      '{"kind":"fact","id":"f0","default":1}',
      '{"kind":"gate","id":"g1","cmd":["true"]}',
      '{"kind":"gate","id":"g2","cmd":["true"]}',
    ].join("\n");
    const diff = computeLineDiff(saved, inserted);
    assert.equal(diff.added, 1);
    assert.equal(diff.modified, 0);
    assert.deepEqual([...diff.editedIndices], [1]);
  });
});

describe("admin/src_graph lmnop/davis/da/topology layout & spotlight", () => {
  it("indexes $id data refs, needs ordering, FSA edges, RBAC roles, and dims non-matching tags", () => {
    const sample = [
      '{"kind":"meta","root":"."}',
      '{"kind":"state","id":"dev","tags":{"stage":"open"}}',
      '{"kind":"fact","id":"cfg","default":1}',
      '{"kind":"tool","id":"t_build","cmd":["build","$cfg"],"tags":{"speed":"fast","stack":["rust"]}}',
      '{"kind":"gate","id":"g_lint","needs":["t_build"],"cmd":["lint"],"tags":{"speed":"fast","stack":["rust","web"]}}',
      '{"kind":"gate","id":"g_slow","cmd":["slow"],"enabled":false,"on_disabled":"pass","tags":{"speed":"slow","stack":["web"]}}',
      '{"kind":"edge","id":"e_pre","from":"dev","on":"pre","to":"ready","gates":["g_lint"],"fault_to":"failed"}',
      '{"kind":"acl","id":"role_admin","allow":["admin:*"]}',
      '{"kind":"actor","id":"actor_dev","roles":["role_admin"],"token_env":"BOT_SHA"}',
    ].join("\n");

    const idx = indexCanonGraph(sample);
    assert.ok(idx.nodes.has("state:dev"));
    assert.ok(idx.nodes.has("state:failed"));
    assert.ok(
      idx.edges.some((e) => e.from === "fact:cfg" && e.to === "tool:t_build" && e.rel === "reads"),
    );
    assert.ok(
      idx.edges.some((e) => e.from === "tool:t_build" && e.to === "gate:g_lint" && e.needs),
    );
    assert.ok(idx.edges.some((e) => e.from === "edge:e_pre" && e.to === "state:failed" && e.fault));
    assert.ok(idx.edges.some((e) => e.from === "actor:actor_dev" && e.to === "acl:role_admin"));

    const activeTags = new Map([["speed", new Set(["fast"])]]);
    const gLint = idx.nodes.get("gate:g_lint");
    const gSlow = idx.nodes.get("gate:g_slow");
    assert.ok(gLint && gSlow);
    assert.equal(nodeMatchesTagFilter(gLint, activeTags), true);
    assert.equal(nodeMatchesTagFilter(gSlow, activeTags), false);

    const built = buildGraphLayout(idx, {
      layer: "all",
      activeTags,
      gateStatus: new Map([
        ["g_lint", "pass"],
        ["g_slow", "waived"],
      ]),
    });
    assert.ok(built.layout.nodes.length >= 9);
    const slowNode = built.layout.nodes.find((n) => n.id === "gate:g_slow");
    const lintNode = built.layout.nodes.find((n) => n.id === "gate:g_lint");
    assert.ok(slowNode?.class?.includes("is-dimmed"));
    assert.ok(slowNode?.class?.includes("is-waived"));
    assert.ok(lintNode?.class?.includes("is-pass"));
    assert.ok(!lintNode?.class?.includes("is-dimmed"));
  });

  it("fuzzes validateCanonLines, computeLineDiff, and indexCanonGraph deterministically without throwing", () => {
    let seed = 0x51a7_c0de;
    const next = () => {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
      return seed;
    };
    const alpha = 'abcdefghijklmnopqrstuvwxyz0123456789_-.:/$[]{},"\n ';
    for (let c = 0; c < 200; c++) {
      const len = 8 + (next() % 120);
      let raw = "";
      for (let i = 0; i < len; i++) {
        raw += alpha[next() % alpha.length];
      }
      const diags = validateCanonLines(raw);
      assert.ok(Array.isArray(diags));
      const idx = indexCanonGraph(raw);
      const built = buildGraphLayout(idx);
      assert.ok(Array.isArray(built.layout.nodes));
      const diff = computeLineDiff(raw, `${raw}\n`);
      assert.ok(Array.isArray(diff.lines));
    }
  });
});

describe("admin/client contextual error handling & Phase B telemetry", () => {
  it("wraps HTTP error envelopes in ExertClientError with method, path, status, code, and hint", async () => {
    const origFetch = globalThis.fetch;
    globalThis.fetch = async () =>
      new Response(
        JSON.stringify({
          errors: [
            {
              code: "E_STALE_FINGERPRINT",
              msg: ["stale fp"],
              hint: "reload canon and retry save",
            },
          ],
        }),
        { status: 409, headers: { "Content-Type": "application/json" } },
      );
    try {
      const client = createClient(() => "tok-123");
      await assert.rejects(
        () => client.saveCanon({ fingerprint: "0000", content: "" }),
        (err) => {
          assert.ok(err instanceof ExertClientError);
          assert.equal(err.status, 409);
          assert.equal(err.code, "E_STALE_FINGERPRINT");
          assert.equal(err.method, "POST");
          assert.equal(err.path, "/admin/save");
          assert.equal(err.hint, "reload canon and retry save");
          return true;
        },
      );
    } finally {
      globalThis.fetch = origFetch;
    }
  });

  it("formats wall vs parallel stage timing and applies is-running graph class", async () => {
    const { formatCheckTiming } = await import("../src/panes/kpi.js");
    assert.equal(formatCheckTiming(420, 1200), "420ms wall · 1200ms stages");
    assert.equal(formatCheckTiming(420, 420), "420ms");
    assert.equal(formatCheckTiming(0, 0), "0ms");

    const idx = indexCanonGraph('{"kind":"gate","id":"g_live","cmd":["true"]}\n');
    const built = buildGraphLayout(idx, {
      gateStatus: new Map([["g_live", "running"]]),
    });
    const node = built.layout.nodes.find((n) => n.label === "g_live");
    assert.ok(node, "expected g_live graph node");
    assert.ok(String(node.class ?? "").includes("is-running"));
  });

  it("keeps workbench.js free of literal NUL bytes", async () => {
    const fs = await import("node:fs");
    const raw = fs.readFileSync(new URL("../src/panes/workbench.js", import.meta.url));
    assert.equal(raw.includes(0), false, "workbench.js must not contain raw 0x00 bytes");
  });
});
