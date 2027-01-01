import assert from "node:assert/strict";
import { test } from "node:test";
import type { MapResponse, StudioItem } from "../../src/studio/src/model/studio-model.js";
import { mergeCoverage, mergeExpandedScopes, pruneExpandedSubtree } from "../../src/studio/src/workspace/expand-scopes.js";
import { canExpandInPlace, parentFileCounts } from "../../src/studio/src/whiteboard/card-details.js";
import { buildLayoutGraph, searchScopeMatches } from "../../src/studio/src/whiteboard/layout.js";
import { buildMapNodes } from "../../src/studio/src/whiteboard/nodes.tsx";

const EMPTY_COUNTS = {
  internal: { drawn: 0, underlying: 0, not_drawn: 0 },
  boundary: { drawn: 0, underlying: 0, not_drawn: 0 },
  external: { drawn: 0, underlying: 0, not_drawn: 0 },
  untargeted: { drawn: 0, underlying: 0, not_drawn: 0 },
};

function makePage(parent: string, overrides: Partial<MapResponse> = {}): MapResponse {
  return {
    snapshot: "snap-1",
    parent,
    view: "components",
    items: [],
    groups: [],
    scope_chain: [{ id: "system", name: "System", kind: "system" }],
    stubs: [],
    edges: [],
    scope_counts: EMPTY_COUNTS,
    next_cursor: null,
    total: 0,
    group_total: 0,
    stub_total: 0,
    edge_total: 0,
    scope_complete: true,
    coverage: { complete: true, truncated: false, call_coverage_partial: false },
    module_overview: false,
    module_total: null,
    ...overrides,
  };
}

test("B1: pruneExpandedSubtree removes collapsed parent and all nested descendants", () => {
  const corePage = makePage("component:core", {
    items: [
      { id: "component:core.parser", name: "parser", kind: "component", parent: "component:core" },
      { id: "component:core.eval", name: "eval", kind: "component", parent: "component:core" },
    ],
  });
  const parserPage = makePage("component:core.parser", {
    items: [
      { id: "component:core.parser.lex", name: "lex", kind: "component", parent: "component:core.parser" },
    ],
  });
  const lexPage = makePage("component:core.parser.lex", {
    items: [
      { id: "module:lex", name: "lex.py", kind: "module", parent: "component:core.parser.lex" },
    ],
  });
  const uiPage = makePage("component:ui", {
    items: [{ id: "module:ui", name: "ui.rs", kind: "module", parent: "component:ui" }],
  });
  const loaded = new Map<string, MapResponse>([
    ["component:core", corePage],
    ["component:core.parser", parserPage],
    ["component:core.parser.lex", lexPage],
    ["component:ui", uiPage],
  ]);

  const expanded = ["component:core", "component:core.parser", "component:core.parser.lex", "component:ui"];
  assert.deepEqual(pruneExpandedSubtree(expanded, "component:core", loaded), ["component:ui"]);
  assert.deepEqual(pruneExpandedSubtree(["component:core", "component:core.parser"], "component:core", loaded), []);
});

test("B1: mergeExpandedScopes resolves child scopes regardless of expandedIds order", () => {
  const base = makePage("system", {
    items: [{ id: "component:core", name: "core", kind: "component", parent: "system" }],
  });
  const corePage = makePage("component:core", {
    items: [{ id: "component:core.parser", name: "parser", kind: "component", parent: "component:core" }],
  });
  const parserPage = makePage("component:core.parser", {
    items: [{ id: "module:lex", name: "lex.py", kind: "module", parent: "component:core.parser" }],
  });
  const loaded = new Map([
    ["component:core", corePage],
    ["component:core.parser", parserPage],
  ]);
  const merged = mergeExpandedScopes(base, ["component:core.parser", "component:core"], loaded);
  assert.deepEqual(merged.groups.map(g => g.id).sort(), ["component:core", "component:core.parser"]);
  assert.deepEqual(merged.items.map(i => i.id), ["module:lex"]);
});

test("B5a: mergeCoverage and mergeExpandedScopes merge coverage conservatively", () => {
  const degraded = mergeCoverage(
    { complete: true, truncated: false, call_coverage_partial: false, gaps: ["g1"] },
    { complete: false, truncated: true, call_coverage_partial: true, gaps: ["g2", "g1"] },
  );
  assert.equal(degraded?.complete, false);
  assert.equal(degraded?.truncated, true);
  assert.equal(degraded?.call_coverage_partial, true);
  assert.deepEqual(degraded?.gaps, ["g1", "g2"]);

  const unknownChild = mergeCoverage({ complete: true, truncated: false }, null);
  assert.equal(unknownChild?.complete, null);
  assert.equal(unknownChild?.truncated, null);

  const base = makePage("system", {
    items: [{ id: "component:core", name: "core", kind: "component", parent: "system" }],
    coverage: { complete: true, truncated: false, call_coverage_partial: false },
  });
  const child = makePage("component:core", {
    items: [{ id: "module:a", name: "a.py", kind: "module", parent: "component:core" }],
    scope_complete: false,
    scope_truncated: true,
    coverage: { complete: false, truncated: true, call_coverage_partial: true },
  });
  const merged = mergeExpandedScopes(base, ["component:core"], new Map([["component:core", child]]));
  assert.equal(merged.scope_complete, false);
  assert.equal(merged.scope_truncated, true);
  assert.equal(merged.coverage?.complete, false);
  assert.equal(merged.coverage?.truncated, true);
  assert.equal(merged.coverage?.call_coverage_partial, true);
});

test("B5b & N6: buildMapNodes counts nested sub-groups, forwards scopeComplete, and keeps cards above deep groups", () => {
  const groups: StudioItem[] = [
    { id: "component:core", name: "core", kind: "component", parent: "system" },
    { id: "component:core.parser", name: "parser", kind: "component", parent: "component:core" },
    { id: "component:core.eval", name: "eval", kind: "component", parent: "component:core" },
  ];
  const leaf: StudioItem = { id: "module:lex", name: "lex.py", kind: "module", parent: "component:core.parser" };
  const items = new Map<string, StudioItem>([...groups, leaf].map(item => [item.id, item]));
  const nodes = buildMapNodes({
    layout: {
      nodes: [
        { id: "component:core", position: { x: 0, y: 0 }, width: 600, height: 400 },
        { id: "component:core.parser", parentId: "component:core", position: { x: 20, y: 92 }, width: 250, height: 220 },
        { id: "component:core.eval", parentId: "component:core", position: { x: 300, y: 92 }, width: 250, height: 220 },
        { id: "module:lex", parentId: "component:core.parser", position: { x: 20, y: 92 }, width: 180, height: 70 },
      ],
      routes: new Map(),
    },
    response: {
      parent: "system",
      groups,
      stubs: [],
      scope_complete: false,
      scope_truncated: false,
      coverage: { complete: false, truncated: false },
    },
    items,
    internal: new Map(),
    layers: null,
    collapsedSet: new Set(),
    loadingIds: new Set(),
    expandErrors: {},
    positions: new Map(),
    layoutKey: "explore:system",
    neighborFocus: "all",
    observed: false,
    vertical: false,
    reading: false,
    matchingIds: new Set(),
    hasSearch: false,
  });

  const coreNode = nodes.find(node => node.id === "component:core");
  assert.equal(coreNode?.type, "scopeGroup");
  if (coreNode?.type === "scopeGroup") {
    assert.equal(coreNode.data.count, 2);
    assert.equal(coreNode.data.scopeComplete, false);
  }

  // Deep nesting zIndex check: 12 nested groups must still sit below card nodes.
  const deepGroups: StudioItem[] = Array.from({ length: 12 }, (_, idx) => ({
    id: `g${idx}`,
    name: `g${idx}`,
    kind: "component",
    parent: idx === 0 ? "system" : `g${idx - 1}`,
  }));
  const deepLeaf: StudioItem = { id: "leaf", name: "leaf.py", kind: "module", parent: "g11" };
  const deepNodes = buildMapNodes({
    layout: {
      nodes: [
        ...deepGroups.map((g, idx) => ({
          id: g.id,
          parentId: idx === 0 ? undefined : `g${idx - 1}`,
          position: { x: 0, y: 0 },
          width: 200,
          height: 200,
        })),
        { id: "leaf", parentId: "g11", position: { x: 10, y: 10 }, width: 100, height: 60 },
      ],
      routes: new Map(),
    },
    response: { parent: "system", groups: deepGroups, stubs: [], scope_complete: true, coverage: null },
    items: new Map([...deepGroups, deepLeaf].map(item => [item.id, item])),
    internal: new Map(),
    layers: null,
    collapsedSet: new Set(),
    loadingIds: new Set(),
    expandErrors: {},
    positions: new Map(),
    layoutKey: "explore:system",
    neighborFocus: "all",
    observed: false,
    vertical: false,
    reading: false,
    matchingIds: new Set(),
    hasSearch: false,
  });
  const maxGroupZ = Math.max(...deepNodes.filter(n => n.type === "scopeGroup").map(n => n.zIndex ?? 0));
  const leafZ = deepNodes.find(n => n.id === "leaf")?.zIndex ?? 0;
  assert.ok(leafZ > maxGroupZ, `expected leaf zIndex (${leafZ}) > max group zIndex (${maxGroupZ})`);
  const deepGroup = deepNodes.find(n => n.id === "g0");
  assert.equal(deepGroup?.type, "scopeGroup");
  if (deepGroup?.type === "scopeGroup") {
    assert.equal(deepGroup.data.scopeComplete, false, "missing coverage must not claim scopeComplete");
  }

  // Q20: merged unknown child coverage ({ complete: null, truncated: null }) must not claim scopeComplete.
  const unknownCovNodes = buildMapNodes({
    layout: {
      nodes: [{ id: "component:core", position: { x: 0, y: 0 }, width: 300, height: 200 }],
      routes: new Map(),
    },
    response: {
      parent: "system",
      groups: [groups[0]],
      stubs: [],
      scope_complete: true,
      scope_truncated: false,
      coverage: { complete: null, truncated: null },
    },
    items: new Map([[groups[0].id, groups[0]]]),
    internal: new Map(),
    layers: null,
    collapsedSet: new Set(),
    loadingIds: new Set(),
    expandErrors: {},
    positions: new Map(),
    layoutKey: "explore:system",
    neighborFocus: "all",
    observed: false,
    vertical: false,
    reading: false,
    matchingIds: new Set(),
    hasSearch: false,
  });
  const unknownGroup = unknownCovNodes.find(n => n.id === "component:core");
  assert.equal(unknownGroup?.type, "scopeGroup");
  if (unknownGroup?.type === "scopeGroup") {
    assert.equal(unknownGroup.data.scopeComplete, false);
  }
});

test("B5c: searchScopeMatches keeps direct.length <= total across groups and empty groups", () => {
  const coreGroup: StudioItem = { id: "component:core", name: "core", kind: "component", parent: "system" };
  const coreMod: StudioItem = { id: "module:core_mod", name: "core_mod.py", kind: "module", parent: "component:core" };
  const pageWithMod = { parent: "system", groups: [coreGroup], items: [coreMod], stubs: [] };
  const entries = new Map([coreGroup, coreMod].map(i => [i.id, i]));
  const res1 = searchScopeMatches(pageWithMod, entries, "core");
  assert.equal(res1.direct.length, 2);
  assert.equal(res1.total, 2);
  assert.ok(res1.direct.length <= res1.total);

  const emptyGroupPage = { parent: "system", groups: [coreGroup], items: [], stubs: [] };
  const res2 = searchScopeMatches(emptyGroupPage, new Map([[coreGroup.id, coreGroup]]), "core");
  assert.equal(res2.direct.length, 1);
  assert.equal(res2.total, 1);
  assert.ok(res2.direct.length <= res2.total);
});

test("N5: canExpandInPlace, layout component card height, and parentFileCounts null halves", () => {
  const onlyDirect: StudioItem = { id: "component:a", name: "a", kind: "component", direct_module_count: 1 };
  const plain: StudioItem = { id: "component:b", name: "b", kind: "component", has_children: false };
  assert.equal(canExpandInPlace(onlyDirect, false), true);
  assert.equal(canExpandInPlace(onlyDirect, true), false);
  assert.equal(canExpandInPlace(plain, false), false);

  const { graph } = buildLayoutGraph(
    { parent: "system", groups: [], items: [onlyDirect, plain], stubs: [] },
    [],
  );
  const aHeight = graph.children?.find(c => c.id === onlyDirect.id)?.height ?? 0;
  const bHeight = graph.children?.find(c => c.id === plain.id)?.height ?? 0;
  assert.equal(aHeight - bHeight, 24);

  assert.equal(parentFileCounts({ id: "c1", name: "c1", kind: "component", direct_module_count: null, module_count: 4 }), "direct: not measured · 4 including children");
  assert.equal(parentFileCounts({ id: "c2", name: "c2", kind: "component", direct_module_count: 2, module_count: null }), "2 direct · subtree: not measured");
  assert.equal(parentFileCounts({ id: "c3", name: "c3", kind: "component", direct_module_count: null, module_count: null }), null);
});
