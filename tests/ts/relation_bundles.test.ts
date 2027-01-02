import assert from "node:assert/strict";
import { test } from "node:test";
import type { ElkNode } from "elkjs";
import type { MapEdge, StudioItem } from "../../src/studio/src/model/studio-model.js";
import { buildLayoutGraph, filterCollapsedPage, pageItems } from "../../src/studio/src/whiteboard/layout.js";
import { bundleId, bundleRelations, emptyFacetInfo, selectRelations } from "../../src/studio/src/whiteboard/relations.js";

const item = (id: string): StudioItem => ({ id, name: id, kind: "component" });
const edge = (id: string, kind: MapEdge["kind"]): MapEdge => ({
  id, source: "component:a", target: "component:b", kind, resolution: "resolved", scope_class: "internal",
  origin: "observed", drawn: true,
});

// Not claimed: the ids of the retired page scene. The ids of the Studio diagram stay distinct for parallel
// relations between two components (the guarantee that `report-scene.js` stated for its own edges).
test("parallel relations of two interfaces and a call between two components keep distinct ids", () => {
  const entries = new Map([item("component:a"), item("component:b")].map(entry => [entry.id, entry]));
  const page = { parent: "system", items: [...entries.values()], groups: [], stubs: [] };
  const edges = [edge("i1", "interface"), edge("i2", "interface"), edge("c1", "call")];
  const { lines } = bundleRelations(entries, page, edges, new Set());
  const ids = lines.map(bundleId);
  assert.equal(new Set(ids).size, ids.length);
  assert.equal(lines.length, 2);
  const interfaces = lines.find(line => line.kind === "interface");
  assert.deepEqual(interfaces?.relations.map(relation => relation.id), ["i1", "i2"]);
  assert.equal(lines.find(line => line.kind === "call")?.relations.length, 1);
});


test("empty facets count only their own boundary relations", () => {
  const parent = { id: "component:a", name: "A", kind: "component" } as const;
  const root = { id: "system", name: "System", kind: "system" } as const;
  const boundary = { ...edge("i", "import"), scope_class: "boundary" as const, count: 7 };
  const page = { parent: parent.id, items: [item("component:b")], edges: [boundary],
    scope_chain: [root, parent], scope_complete: true };
  assert.equal(emptyFacetInfo("interfaces", page, true, 0, 0)?.detail, "no inter-part interface relationships published in this scope");
  assert.equal(emptyFacetInfo("declared", page, true, 0, 0)?.reason, "no local edges");
  for (const [facet, kind, expected] of [
    ["interfaces", "interface", "7 boundary interface edge(s) cross this scope"],
    ["declared", "requires", "7 boundary grant(s) reach outside this scope"],
  ] as const) {
    const found = emptyFacetInfo(facet, { ...page, edges: [{ ...boundary, kind }] }, true, 0, 0);
    assert.equal(found?.detail, expected);
    assert.equal(found?.actionTarget?.id, "system");
    assert.equal(found?.actionLabel, "Open System");
  }
  assert.equal(emptyFacetInfo("interfaces", { ...page, scope_complete: false }, true, 0, 0)?.reason, "evidence missing or truncated");
});


test("incomplete coverage preserves known within-card calls and untargeted sites", () => {
  const local = { ...edge("within", "call"), target: "component:a", count: 6, drawn: false };
  const page = { parent: "system", items: [], edges: [local], scope_chain: [], scope_complete: false };
  const result = emptyFacetInfo("calls", page, true, 10, 2);
  assert.equal(result?.reason, "evidence missing or truncated");
  assert.match(result?.detail ?? "", /6 sites within one card/);
});

test("a collector-resolved call without a linked definition explains why it is not drawn", () => {
  const unlinked: MapEdge = { ...edge("call", "call"), target: null, scope_class: "untargeted", drawn: false };
  const specific = { ...unlinked, id: "specific", reason: "Declaration not in checked scope" };
  const unresolved = { ...unlinked, id: "unresolved", resolution: "unresolved" };
  const result = selectRelations([unlinked, specific, unresolved], "calls", new Set([unlinked.source]));
  assert.equal(result.drawn.length, 0);
  assert.deepEqual([...result.undrawnReasons], [
    ["No linked target definition", 1],
    ["untargeted · Declaration not in checked scope", 1],
    ["untargeted · unresolved", 1],
  ]);
});

function collectGraphIds(node: ElkNode, out = new Set<string>()): Set<string> {
  for (const child of node.children ?? []) {
    out.add(child.id);
    collectGraphIds(child, out);
  }
  return out;
}

test("collapsing an outer ancestor in a 3-level hierarchy remaps nested items and groups so ELK endpoints stay valid", () => {
  const outer: StudioItem = { id: "dir:outer", name: "outer", kind: "directory", parent: "component:app" };
  const inner: StudioItem = { id: "dir:outer/inner", name: "inner", kind: "directory", parent: "dir:outer" };
  const modA: StudioItem = { id: "module:a", name: "a.py", kind: "module", parent: "dir:outer/inner" };
  const modB: StudioItem = { id: "module:b", name: "b.py", kind: "module", parent: "dir:outer/inner" };
  const peer: StudioItem = { id: "module:peer", name: "peer.py", kind: "module", parent: "component:app" };
  const rawPage = { parent: "component:app", groups: [outer, inner], items: [modA, modB, peer], stubs: [] };
  const entries = pageItems(rawPage);
  const edges = [
    { ...edge("e-deep-cross", "import"), source: modA.id, target: peer.id, count: 2 },
    { ...edge("e-group-cross", "import"), source: inner.id, target: peer.id, count: 3 },
    { ...edge("e-deep-internal", "import"), source: modA.id, target: modB.id, count: 4 },
  ];

  for (const collapsed of [new Set([outer.id]), new Set([outer.id, inner.id])]) {
    const { lines, internal, stubs } = bundleRelations(entries, rawPage, edges, collapsed);
    const visiblePage = { ...filterCollapsedPage(rawPage, collapsed, entries), stubs };
    const { graph } = buildLayoutGraph(visiblePage, lines, collapsed);
    const renderedIds = collectGraphIds(graph);

    assert.ok(renderedIds.has(outer.id));
    assert.ok(renderedIds.has(peer.id));
    assert.equal(renderedIds.has(inner.id), false);
    assert.equal(renderedIds.has(modA.id), false);
    assert.equal(lines.length, 1);
    assert.equal(lines[0].source.id, outer.id);
    assert.equal(lines[0].target.id, peer.id);
    assert.deepEqual(lines[0].relations.map(r => r.id).sort(), ["e-deep-cross", "e-group-cross"]);
    assert.equal(lines[0].relations.reduce((sum, r) => sum + (r.count ?? 1), 0), 5);
    assert.equal(internal.get(outer.id)?.length, 1);
    assert.deepEqual(internal.get(outer.id)?.[0].relations.map(r => r.id), ["e-deep-internal"]);
    assert.equal(internal.get(outer.id)?.[0].relations[0].count, 4);
    for (const elkEdge of graph.edges ?? []) {
      for (const endpoint of [...elkEdge.sources, ...elkEdge.targets]) {
        assert.ok(renderedIds.has(endpoint), `missing ELK layout endpoint ${endpoint}`);
      }
    }
  }
});
