import assert from "node:assert/strict";
import { test } from "node:test";
import type { MapResponse, StudioItem } from "../../src/studio/src/model/studio-model.js";
import {
  createExpansionController,
  pruneExpandedSubtree,
  type LoadExpandedScopeFn,
  type ScopeExpandRecord,
} from "../../src/studio/src/workspace/expand-scopes.js";
import { canExpandInPlace, parentFileCounts } from "../../src/studio/src/whiteboard/card-details.js";
import { buildLayoutGraph, pageItems, planSearchReveal, searchScopeMatches } from "../../src/studio/src/whiteboard/layout.js";
import { mapEdge } from "../../src/studio/src/whiteboard/edges.tsx";
import { buildMapNodes, groupZDepths } from "../../src/studio/src/whiteboard/nodes.tsx";
import { bundleRelations } from "../../src/studio/src/whiteboard/relations.js";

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

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

test("B1: pruneExpandedSubtree removes collapsed parent and all nested descendants from server layout", () => {
  const activePage = makePage("system", {
    groups: [
      { id: "component:core", name: "core", kind: "component", parent: "system" },
      { id: "component:core.parser", name: "parser", kind: "component", parent: "component:core" },
      { id: "component:core.parser.lex", name: "lex", kind: "component", parent: "component:core.parser" },
      { id: "component:ui", name: "ui", kind: "component", parent: "system" },
    ],
    items: [
      { id: "component:core.eval", name: "eval", kind: "component", parent: "component:core" },
      { id: "module:lex", name: "lex.py", kind: "module", parent: "component:core.parser.lex" },
      { id: "module:ui", name: "ui.rs", kind: "module", parent: "component:ui" },
    ],
  });

  const expanded = ["component:core", "component:core.parser", "component:core.parser.lex", "component:ui"];
  assert.deepEqual(pruneExpandedSubtree(expanded, "component:core", activePage), ["component:ui"]);
  assert.deepEqual(pruneExpandedSubtree(["component:core", "component:core.parser"], "component:core", activePage), []);
});

test("Codex P2 5118999464: Expand -> Collapse all (in-flight) -> Expand supersedes stale load cleanly", async () => {
  const coreItem: StudioItem = { id: "component:core", name: "core", kind: "component", parent: "system" };
  const base = makePage("system", { items: [coreItem], total: 1 });
  const expandedResult1 = makePage("system", {
    groups: [coreItem],
    items: [{ id: "component:core.stale", name: "stale", kind: "component", parent: "component:core" }],
    total: 1,
    group_total: 1,
  });
  const expandedResult2 = makePage("system", {
    groups: [coreItem],
    items: [{ id: "component:core.fresh", name: "fresh", kind: "component", parent: "component:core" }],
    total: 1,
    group_total: 1,
  });

  const pending: Array<{
    expanded: readonly string[] | undefined;
    active: () => boolean;
    req: ReturnType<typeof deferred<MapResponse | null>>;
  }> = [];
  const loadScope: LoadExpandedScopeFn = (_current, active, _discovery, _hideTests, expanded) => {
    const req = deferred<MapResponse | null>();
    pending.push({ expanded, active, req });
    return req.promise;
  };

  let latest: ScopeExpandRecord | null = null;
  const controller = createExpansionController(loadScope, next => { latest = next; });
  controller.syncScope(base, "verification", false);
  assert.equal(pending.length, 0, "lazy initial scope must make zero expansion requests");

  // 1) Start Expand core (in-flight).
  controller.expand(coreItem);
  assert.equal(pending.length, 1);
  assert.deepEqual(pending[0].expanded, ["component:core"]);
  assert.deepEqual(latest?.expanded, ["component:core"]);
  assert.deepEqual(latest?.loading, ["component:core"]);

  // 2) Collapse all while request #1 is still in-flight.
  controller.collapseAll();
  assert.equal(pending[0].active(), false, "collapseAll must invalidate in-flight request token");
  assert.deepEqual(latest?.expanded, []);
  assert.deepEqual(latest?.loading, []);
  assert.equal(latest?.response, null);

  // 3) Re-expand core while request #1 is STILL in-flight.
  controller.expand(coreItem);
  assert.equal(pending.length, 2, "re-expanding after Collapse all must dispatch a fresh request");
  assert.deepEqual(pending[1].expanded, ["component:core"]);
  assert.deepEqual(latest?.expanded, ["component:core"]);
  assert.deepEqual(latest?.loading, ["component:core"]);

  // 4) Stale request #1 finishes first and MUST be ignored.
  pending[0].req.resolve(expandedResult1);
  await Promise.resolve();
  await Promise.resolve();
  assert.deepEqual(latest?.loading, ["component:core"], "stale reply must not clear fresh loading state");
  assert.equal(latest?.response, null, "stale reply must not overwrite active response");

  // 5) Fresh request #2 resolves and commits cleanly.
  pending[1].req.resolve(expandedResult2);
  await Promise.resolve();
  await Promise.resolve();
  assert.deepEqual(latest?.expanded, ["component:core"]);
  assert.deepEqual(latest?.loading, []);
  assert.equal(latest?.response, expandedResult2);
});

test("B5d: createExpansionController rolls back on snapshot mismatch and allows immediate retry", async () => {
  const uiItem: StudioItem = { id: "component:ui", name: "ui", kind: "component", parent: "system" };
  const base = makePage("system", { items: [uiItem], total: 1 });
  const stale = makePage("system", { snapshot: "stale-snap", groups: [uiItem], group_total: 1 });
  const fresh = makePage("system", {
    groups: [uiItem],
    items: [{ id: "module:ui.lib", name: "ui.lib", kind: "module", parent: "component:ui" }],
    total: 1,
    group_total: 1,
  });

  let call = 0;
  const loadScope: LoadExpandedScopeFn = async () => (++call === 1 ? stale : fresh);
  let latest: ScopeExpandRecord | null = null;
  const controller = createExpansionController(loadScope, next => { latest = next; });
  controller.syncScope(base, "verification", false);

  controller.expand(uiItem);
  await Promise.resolve();
  await Promise.resolve();
  assert.deepEqual(latest?.expanded, []);
  assert.deepEqual(latest?.loading, []);
  assert.match(latest?.errors["component:ui"] ?? "", /snapshot changed/i);

  controller.expand(uiItem);
  await Promise.resolve();
  await Promise.resolve();
  assert.deepEqual(latest?.expanded, ["component:ui"]);
  assert.deepEqual(latest?.loading, []);
  assert.equal(latest?.errors["component:ui"], undefined);
  assert.equal(latest?.response, fresh);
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

  // Q20: unknown coverage ({ complete: null, truncated: null }) must not claim scopeComplete.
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

test("Codex P2 5119119033: full-scope search finds matches inside collapsed groups and outside focus slice", () => {
  const layerGroup: StudioItem = { id: '["layer","system","Core"]', name: "Core", kind: "layer", parent: "system" };
  const nestedGroup: StudioItem = {
    id: "component:core", name: "core", kind: "component", parent: "system", layer_group: layerGroup.id,
  };
  const hiddenMod: StudioItem = {
    id: "module:core.secret", name: "secret.py", kind: "module", parent: "component:core",
  };
  const visibleMod: StudioItem = { id: "module:ui.home", name: "home.py", kind: "module", parent: "system" };
  const fullPage = {
    parent: "system",
    groups: [layerGroup, nestedGroup],
    items: [hiddenMod, visibleMod],
    stubs: [],
  };
  const entries = new Map([layerGroup, nestedGroup, hiddenMod, visibleMod].map(item => [item.id, item]));

  // 1) Item hidden inside collapsed layer + collapsed nested component group.
  const collapsedVisible = { parent: "system", groups: [layerGroup], items: [visibleMod], stubs: [] };
  const collapsedMatch = searchScopeMatches(fullPage, entries, "secret.py");
  assert.deepEqual(collapsedMatch.direct, [hiddenMod.id]);
  assert.equal(collapsedMatch.total, 4);
  assert.ok(collapsedMatch.matched.has(layerGroup.id), "collapsed layer ancestor must highlight");
  const collapsedPlan = planSearchReveal(
    fullPage, collapsedVisible, entries, collapsedMatch.direct,
    new Set([layerGroup.id, nestedGroup.id]), false,
  );
  assert.equal(collapsedPlan.visibleMatches, 0);
  assert.equal(collapsedPlan.hiddenMatches, 1);
  assert.deepEqual(new Set(collapsedPlan.expandGroups), new Set([layerGroup.id, nestedGroup.id]));
  assert.equal(collapsedPlan.exitFocus, false);

  // 2) Item loaded in scope but outside the active connection-focus / file-focus neighborhood.
  const focusedVisible = { parent: "system", groups: [], items: [visibleMod], stubs: [] };
  const focusPlan = planSearchReveal(
    fullPage, focusedVisible, entries, collapsedMatch.direct, new Set(), true,
  );
  assert.equal(focusPlan.visibleMatches, 0);
  assert.equal(focusPlan.hiddenMatches, 1);
  assert.deepEqual(focusPlan.expandGroups, []);
  assert.equal(focusPlan.exitFocus, true);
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

test("Codex P2 5119225969: explicit lr/tb reverses ELK unlinked direction while preserving auto and linked graphs", () => {
  const modules: StudioItem[] = Array.from({ length: 5 }, (_, idx) => ({
    id: `module:m${idx}`,
    name: `m${idx}.py`,
    kind: "module",
    parent: "component:core",
  }));
  const unlinkedPage = { parent: "component:core", groups: [], items: modules, stubs: [] };

  const lr = buildLayoutGraph(unlinkedPage, [], new Set(), false, false, "lr");
  assert.equal(lr.vertical, false);
  assert.equal(lr.graph.layoutOptions?.["elk.direction"], "DOWN");

  const tb = buildLayoutGraph(unlinkedPage, [], new Set(), false, false, "tb");
  assert.equal(tb.vertical, true);
  assert.equal(tb.graph.layoutOptions?.["elk.direction"], "RIGHT");

  // Auto behavior stays unchanged: 5 unlinked modules read vertically (RIGHT), <= 4 read across (DOWN).
  const autoFive = buildLayoutGraph(unlinkedPage, [], new Set(), false, false, "auto");
  assert.equal(autoFive.graph.layoutOptions?.["elk.direction"], "RIGHT");
  const autoFour = buildLayoutGraph(
    { parent: "component:core", groups: [], items: modules.slice(0, 4), stubs: [] },
    [],
    new Set(),
    false,
    false,
    "auto",
  );
  assert.equal(autoFour.graph.layoutOptions?.["elk.direction"], "DOWN");

  // Compound unlinked groups also translate explicit lr/tb cleanly.
  const group: StudioItem = { id: "component:sub", name: "sub", kind: "component", parent: "component:core" };
  const groupedPage = {
    parent: "component:core",
    groups: [group],
    items: modules.map(item => ({ ...item, parent: group.id })),
    stubs: [],
  };
  const groupedLr = buildLayoutGraph(groupedPage, [], new Set(), false, false, "lr");
  assert.equal(groupedLr.graph.layoutOptions?.["elk.direction"], "DOWN");
  assert.equal(groupedLr.graph.children?.[0]?.layoutOptions?.["elk.direction"], "DOWN");
  const groupedTb = buildLayoutGraph(groupedPage, [], new Set(), false, false, "tb");
  assert.equal(groupedTb.graph.layoutOptions?.["elk.direction"], "RIGHT");
  assert.equal(groupedTb.graph.children?.[0]?.layoutOptions?.["elk.direction"], "RIGHT");

  // Linked graphs keep standard flow directions: lr -> RIGHT, tb -> DOWN.
  const linkedEdge = {
    source: modules[0],
    target: modules[1],
    kind: "import" as const,
    count: 1,
    relations: [{ id: "imp-1", source: modules[0].id, target: modules[1].id, kind: "import" as const, resolution: "resolved" }],
  };
  assert.equal(buildLayoutGraph(unlinkedPage, [linkedEdge], new Set(), false, false, "lr").graph.layoutOptions?.["elk.direction"], "RIGHT");
  assert.equal(buildLayoutGraph(unlinkedPage, [linkedEdge], new Set(), false, false, "tb").graph.layoutOptions?.["elk.direction"], "DOWN");
});

test("Fix 1 (Q21): createExpansionController isolates expansion across component files level switches", async () => {
  const renderItem: StudioItem = { id: "component:ui.render", name: "render", kind: "component", parent: "component:ui" };
  const directMod: StudioItem = { id: "module:ui.__init__", name: "ui.lib", kind: "module", parent: "component:ui" };
  const componentsPage = makePage("component:ui", { items: [renderItem], total: 1 });
  const modulesPage = makePage("component:ui", { items: [directMod], total: 1 });
  const expandedRender = makePage("component:ui", {
    groups: [renderItem],
    items: [
      directMod,
      { id: "module:ui.render.draw", name: "draw", kind: "module", parent: "component:ui.render" },
    ],
    total: 2,
    group_total: 1,
  });

  const loadScope: LoadExpandedScopeFn = async () => expandedRender;
  let latest: ScopeExpandRecord | null = null;
  const controller = createExpansionController(loadScope, next => { latest = next; });

  controller.syncScope(componentsPage, "verification", false, false);
  controller.expand(renderItem);
  await Promise.resolve();
  await Promise.resolve();
  assert.deepEqual(latest?.expanded, ["component:ui.render"]);
  assert.equal(latest?.response, expandedRender);

  // Switching Components -> Modules must reset expansion cleanly (no orphaned descendants).
  controller.syncScope(modulesPage, "verification", false, true);
  assert.deepEqual(latest?.expanded, []);
  assert.equal(latest?.response, null);
  assert.match(latest?.scopeKey ?? "", /:true$/);

  // Switching Modules -> Components starts unexpanded and allows clean re-expand.
  controller.syncScope(componentsPage, "verification", false, false);
  assert.deepEqual(latest?.expanded, []);
  assert.equal(latest?.response, null);
  assert.match(latest?.scopeKey ?? "", /:false$/);
  controller.expand(renderItem);
  await Promise.resolve();
  await Promise.resolve();
  assert.deepEqual(latest?.expanded, ["component:ui.render"]);
  assert.equal(latest?.response, expandedRender);
});

test("Codex P2 5119406825 (Q21): bundled boundary stub search highlights and fits its rendered context layer", () => {
  const localLayer: StudioItem = { id: '["layer","system","Core"]', name: "Core", kind: "layer", parent: "system" };
  const localComp: StudioItem = {
    id: "component:core.shared_engine",
    name: "shared_engine",
    kind: "component",
    parent: "system",
    layer_group: localLayer.id,
  };
  const authLayer: StudioItem = { id: '["layer","system","Auth"]', name: "Auth", kind: "layer", stub: true };
  const extStub: StudioItem = {
    id: "component:ext_shared_auth",
    name: "ext_shared_auth",
    kind: "component",
    parent: "external",
    stub: true,
    context: [authLayer],
  };
  const rawPage = {
    parent: "system",
    groups: [localLayer],
    items: [localComp],
    stubs: [extStub],
  };
  const drawnEdge = {
    id: "req-1",
    source: localComp.id,
    target: extStub.id,
    kind: "requires" as const,
    origin: "declared" as const,
    resolution: "declared",
    drawn: true,
  };
  const collapsed = new Set([localLayer.id]);
  const entries = pageItems(rawPage);
  const { stubs, stubEndpoints } = bundleRelations(entries, rawPage, [drawnEdge], collapsed);
  assert.deepEqual(stubs.map(item => item.id), [authLayer.id]);
  assert.equal(stubEndpoints.get(extStub.id), authLayer.id);

  const searchUniverse = { ...rawPage, stubs: [extStub, ...stubs] };
  const searchEntries = pageItems(searchUniverse);
  const visiblePage = { parent: "system", groups: [localLayer], items: [], stubs };

  // 1) Searching the bundled boundary stub highlights and fits the rendered context layer node.
  const stubMatch = searchScopeMatches(searchUniverse, searchEntries, "ext_shared_auth", stubEndpoints);
  assert.deepEqual(stubMatch.direct, [extStub.id]);
  assert.ok(stubMatch.matched.has(authLayer.id), "rendered context layer must be highlighted");
  const visiblePlan = planSearchReveal(
    searchUniverse, visiblePage, searchEntries, stubMatch.direct, collapsed, false, stubEndpoints,
  );
  assert.equal(visiblePlan.visibleMatches, 1);
  assert.equal(visiblePlan.hiddenMatches, 0);
  assert.deepEqual(visiblePlan.expandGroups, []);
  assert.equal(visiblePlan.exitFocus, false);
  assert.deepEqual(visiblePlan.fitIds, [authLayer.id]);

  // Verify rendered node metadata marks the bundled context layer as a search match (not dimmed).
  const renderedNodes = buildMapNodes({
    layout: {
      nodes: [
        { id: localLayer.id, position: { x: 0, y: 0 }, width: 200, height: 100 },
        { id: authLayer.id, position: { x: 260, y: 0 }, width: 200, height: 80 },
      ],
      routes: new Map(),
    },
    response: { parent: "system", groups: [localLayer], stubs, scope_complete: true, coverage: { complete: true, truncated: false } },
    items: pageItems(visiblePage),
    internal: new Map(),
    layers: new Map([[localLayer.id, { count: 1, publicCount: 0 }]]),
    collapsedSet: collapsed,
    loadingIds: new Set(),
    expandErrors: {},
    positions: new Map(),
    layoutKey: "explore:system",
    neighborFocus: "all",
    observed: false,
    vertical: false,
    reading: false,
    matchingIds: stubMatch.matched,
    hasSearch: true,
  });
  const authNode = renderedNodes.find(node => node.id === authLayer.id);
  assert.equal(authNode?.data.searchMatch, true);
  assert.equal(authNode?.data.searchDimmed, false);

  // 2) If a focus slice hides the rendered context layer, plan exits focus and still fits the context layer.
  const slicedPage = { parent: "system", groups: [localLayer], items: [], stubs: [] };
  const slicedPlan = planSearchReveal(
    searchUniverse, slicedPage, searchEntries, stubMatch.direct, collapsed, true, stubEndpoints,
  );
  assert.equal(slicedPlan.visibleMatches, 0);
  assert.equal(slicedPlan.hiddenMatches, 1);
  assert.equal(slicedPlan.exitFocus, true);
  assert.deepEqual(slicedPlan.fitIds, [authLayer.id]);

  // 3) Mixed query matching both a collapsed local item and a bundled stub keeps both IDs for post-expand fit.
  const mixedMatch = searchScopeMatches(searchUniverse, searchEntries, "shared", stubEndpoints);
  assert.deepEqual(new Set(mixedMatch.direct), new Set([localComp.id, extStub.id]));
  assert.ok(mixedMatch.matched.has(localLayer.id));
  assert.ok(mixedMatch.matched.has(authLayer.id));
  const mixedPlan = planSearchReveal(
    searchUniverse, visiblePage, searchEntries, mixedMatch.direct, collapsed, false, stubEndpoints,
  );
  assert.deepEqual(mixedPlan.expandGroups, [localLayer.id]);
  assert.deepEqual(new Set(mixedPlan.fitIds), new Set([localComp.id, authLayer.id, extStub.id]));
});

test("Codex P2 5120762415: group zIndex < edge zIndex < card zIndex holds at 3 nesting levels", () => {
  const level1: StudioItem = { id: "component:l1", name: "l1", kind: "component", parent: "system" };
  const level2: StudioItem = { id: "component:l1.l2", name: "l2", kind: "component", parent: level1.id };
  const level3: StudioItem = { id: "component:l1.l2.l3", name: "l3", kind: "component", parent: level2.id };
  const leafA: StudioItem = { id: "module:a", name: "a.py", kind: "module", parent: level3.id };
  const leafB: StudioItem = { id: "module:b", name: "b.py", kind: "module", parent: level3.id };
  const groups = [level1, level2, level3];
  const items = new Map<string, StudioItem>([...groups, leafA, leafB].map(item => [item.id, item]));

  const nodes = buildMapNodes({
    layout: {
      nodes: [
        { id: level1.id, position: { x: 0, y: 0 }, width: 700, height: 500 },
        { id: level2.id, parentId: level1.id, position: { x: 20, y: 80 }, width: 640, height: 390 },
        { id: level3.id, parentId: level2.id, position: { x: 20, y: 80 }, width: 580, height: 280 },
        { id: leafA.id, parentId: level3.id, position: { x: 20, y: 80 }, width: 180, height: 70 },
        { id: leafB.id, parentId: level3.id, position: { x: 260, y: 80 }, width: 180, height: 70 },
      ],
      routes: new Map(),
    },
    response: { parent: "system", groups, stubs: [], scope_complete: true, coverage: { complete: true, truncated: false } },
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

  const { maxGroupDepth, edgeBaseZ, cardZIndex } = groupZDepths(groups, "system");
  assert.equal(maxGroupDepth, 2);
  assert.equal(edgeBaseZ, 3);
  assert.equal(cardZIndex, 5);

  const bundle = {
    source: leafA,
    target: leafB,
    kind: "import" as const,
    origin: "observed" as const,
    relations: [{ id: "imp-1", source: leafA.id, target: leafB.id, kind: "import" as const, resolution: "resolved" }],
  };
  const noop = () => {};
  const normalEdge = mapEdge(bundle, undefined, false, false, noop, false, null, edgeBaseZ);
  const violationEdge = mapEdge(bundle, undefined, false, false, noop, true, null, edgeBaseZ);
  const selectedEdge = mapEdge(bundle, undefined, true, false, noop, false, null, edgeBaseZ);

  const groupZs = nodes.filter(node => node.type === "scopeGroup").map(node => node.zIndex ?? -1);
  const cardZs = nodes.filter(node => node.type === "card").map(node => node.zIndex ?? -1);
  const maxGroupZ = Math.max(...groupZs);
  const minCardZ = Math.min(...cardZs);

  assert.deepEqual(groupZs, [0, 1, 2]);
  assert.equal(normalEdge.zIndex, 3);
  assert.equal(violationEdge.zIndex, 4);
  assert.equal(selectedEdge.zIndex, 4);
  assert.deepEqual(cardZs, [5, 5]);
  for (const edge of [normalEdge, violationEdge, selectedEdge]) {
    const edgeZ = edge.zIndex ?? -1;
    assert.ok(maxGroupZ < edgeZ, `expected group zIndex (${maxGroupZ}) < edge zIndex (${edgeZ})`);
    assert.ok(edgeZ < minCardZ, `expected edge zIndex (${edgeZ}) < card zIndex (${minCardZ})`);
  }
});
