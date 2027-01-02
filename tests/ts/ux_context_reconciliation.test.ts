import assert from "node:assert/strict";
import { test } from "node:test";
import type { DesignScope } from "../../src/studio/src/design-model/contracts.js";
import { typeKindExplanation, type CardPositions, type MapEdge, type MapResponse, type StudioItem } from "../../src/studio/src/model/studio-model.js";
import { buildTree } from "../../src/studio/src/workspace/architecture-tree.js";
import {
  collectDeclaredLayoutPositions, reconcileDesignState, reconcileExploreState,
} from "../../src/studio/src/workspace/context-persistence.js";
import { beginScope, choose, initialScope, readyScopeState, returnToInterfaceScope } from "../../src/studio/src/workspace/workspace-state.js";
import { scopeFromPublished } from "../../src/studio/src/design-interface/design-scope.js";
import { resolveSelection } from "../../src/studio/src/inspector/design/view-model.js";

const comp = (id: string, parent = "system", extra: Partial<StudioItem> = {}): StudioItem => ({
  id: `component:${id}`, name: id, display_name: id, kind: "component", parent, ...extra,
});

const edge = (source: string, target: string): MapEdge => ({
  id: `req:${source}->${target}`, source: `component:${source}`, target: `component:${target}`,
  kind: "requires", resolution: "declared", scope_class: "internal", origin: "declared", drawn: true,
});

test("reconcileDesignState keeps valid context and falls back to nearest parent when removed", () => {
  const core = comp("core", "system", { has_children: true });
  const evalMod = comp("eval", "component:core", { public: ["verdicts.decide"] });
  const cli = comp("cli", "system");
  const tree = buildTree({ id: "system", name: "System", kind: "system" }, [[core, evalMod, cli]]);

  const designScope: DesignScope = {
    view: "components",
    owner: core,
    members: [evalMod],
    context: [cli],
    dependencies: [{ edge: edge("cli", "eval"), source: cli, target: evalMod, through: ["verdicts.decide"], rationale: "Call eval." }],
    provider: null,
    contracts: new Map(),
    interfaces: {
      state: "complete",
      items: [{
        id: "component:eval:verdicts",
        name: "verdicts",
        providerId: "component:eval",
        consumers: [],
        operations: [{ id: "verdicts.decide", name: "decide", visibility: "public", parameters: [], returns: "bool" }],
        dataTypes: [],
        proposal: false,
      }],
    },
    holds: [],
  };

  // Preserves valid selection & refreshes object.
  const refreshedEval = comp("eval", "component:core", { responsibilities: ["Updated."] });
  const tree2 = buildTree({ id: "system", name: "System", kind: "system" }, [[core, refreshedEval, cli]]);
  const kept = reconcileDesignState({
    tree: tree2,
    target: core,
    scope: [tree.root, core],
    view: "components",
    selection: evalMod,
    interfaceId: null,
    edge: null,
    designScope,
  });
  assert.equal(kept.target.id, "component:core");
  assert.equal(kept.selection?.id, "component:eval");
  assert.deepEqual(kept.selection?.responsibilities, ["Updated."]);
  assert.equal(kept.notice, null);

  // Selected child removed while sibling remains -> keeps scope `core` and selects parent `core`.
  const keepSibling = comp("other", "component:core");
  const treeWithSibling = buildTree({ id: "system", name: "System", kind: "system" }, [[core, keepSibling, cli]]);
  const childRemovedWithSibling = reconcileDesignState({
    tree: treeWithSibling,
    target: core,
    scope: [tree.root, core],
    view: "components",
    selection: evalMod,
    interfaceId: null,
    edge: null,
    designScope: null,
  });
  assert.equal(childRemovedWithSibling.target.id, "component:core");
  assert.equal(childRemovedWithSibling.selection?.id, "component:core");
  assert.match(childRemovedWithSibling.notice ?? "", /eval.*no longer exists.*parent core/i);

  // Selected child was the last child of `core` -> view falls back to `system`, selection still falls back to `core`.
  const treeWithoutEval = buildTree({ id: "system", name: "System", kind: "system" }, [[core, cli]]);
  const childRemoved = reconcileDesignState({
    tree: treeWithoutEval,
    target: core,
    scope: [tree.root, core],
    view: "components",
    selection: evalMod,
    interfaceId: null,
    edge: null,
    designScope: null,
  });
  assert.equal(childRemoved.target.id, "system");
  assert.equal(childRemoved.view, "system");
  assert.equal(childRemoved.selection?.id, "component:core");
  assert.match(childRemoved.notice ?? "", /eval.*no longer exists.*parent core/i);

  // Selected interface removed -> falls back to provider component with explanatory notice.
  const ifaceRemoved = reconcileDesignState({
    tree: tree2,
    target: core,
    scope: [tree.root, core],
    view: "components",
    selection: null,
    interfaceId: "component:eval:removed",
    edge: null,
    designScope,
  });
  assert.equal(ifaceRemoved.interfaceId, null);
  assert.equal(ifaceRemoved.selection?.id, "component:core");
  assert.match(ifaceRemoved.notice ?? "", /Interface removed was removed/i);

  // Opened scope owner removed -> falls back to root `System` with explanatory notice.
  const treeWithoutCore = buildTree({ id: "system", name: "System", kind: "system" }, [[cli]]);
  const ownerRemoved = reconcileDesignState({
    tree: treeWithoutCore,
    target: core,
    scope: [tree.root, core],
    view: "components",
    selection: evalMod,
    interfaceId: null,
    edge: null,
    designScope: null,
  });
  assert.equal(ownerRemoved.target.id, "system");
  assert.equal(ownerRemoved.view, "system");
  assert.match(ownerRemoved.notice ?? "", /core was removed.*System/i);
});

test("reconcileExploreState falls back to parent when rescan removes an element", () => {
  const core = comp("core", "system");
  const mod = { id: "module:core.old", name: "old", kind: "module", parent: "component:core" };
  const tree = buildTree({ id: "system", name: "System", kind: "system" }, [[core]]);
  const response: MapResponse = {
    snapshot: "snap2",
    parent: "component:core",
    view: "contents",
    items: [],
    groups: [],
    scope_chain: [{ id: "system", name: "System", kind: "system" }, core],
    stubs: [],
    edges: [],
    scope_counts: {
      internal: { drawn: 0, underlying: 0, not_drawn: 0 },
      boundary: { drawn: 0, underlying: 0, not_drawn: 0 },
      external: { drawn: 0, underlying: 0, not_drawn: 0 },
      untargeted: { drawn: 0, underlying: 0, not_drawn: 0 },
    },
    next_cursor: null,
    total: 0,
    group_total: 0,
    stub_total: 0,
    edge_total: 0,
    scope_complete: true,
  };
  const res = reconcileExploreState({
    response,
    tree,
    scope: [{ id: "system", name: "System", kind: "system" }, core],
    selection: mod,
    edge: null,
    bundle: null,
    entity: null,
  });
  assert.equal(res.selection?.id, "component:core");
  assert.match(res.notice ?? "", /old no longer exists.*core/i);
});

test("collectDeclaredLayoutPositions maps component cards and filters non-declared ids", () => {
  const positions: CardPositions = new Map([
    ["system:system", new Map([
      ["component-card:component:core", { x: 120.456, y: 80.123 }],
      ["component-card:component:ghost", { x: 10, y: 10 }],
      ["package-frame:component:core", { x: 0, y: 0 }],
    ])],
    ["explore:system", new Map([
      ["component:core", { x: 999, y: 999 }],
      ["component:eval", { x: 500, y: 500 }],
    ])],
  ]);
  const declared = new Set(["core", "eval"]);
  assert.deepEqual(collectDeclaredLayoutPositions(positions, declared), [
    { id: "core", x: 120.46, y: 80.12 },
  ]);
});

test("typeKindExplanation provides plain-language descriptions for Opaque, Record, Enumeration", () => {
  const opaque = typeKindExplanation("opaque");
  const record = typeKindExplanation("Record");
  const enumeration = typeKindExplanation("ENUMERATION");
  assert.ok(opaque && /hidden/i.test(opaque.summary));
  assert.ok(record && /fields/i.test(record.summary));
  assert.ok(enumeration && /variants/i.test(enumeration.summary));
  assert.equal(typeKindExplanation("unknown"), null);
});

test("reconcileDesignState keeps interface view when selecting nested or top-level consumers (#3232)", () => {
  const authoring = comp("authoring", "system", { public: ["application.save"] });
  const authoringChild = comp("authoring-sub", "component:authoring");
  const interfaces = comp("interfaces", "system", { has_children: true });
  const interfacesMcp = comp("interfaces-mcp", "component:interfaces");
  const topConsumer = comp("cli", "system");
  const otherProvider = comp("billing", "system", { public: ["billing.charge"] });
  const tree = buildTree(
    { id: "system", name: "System", kind: "system" },
    [[authoring, interfaces, topConsumer, otherProvider], [authoringChild, interfacesMcp]],
  );

  // Nested consumer without `public` keeps provider interface view even when provider has children.
  const nestedKeep = reconcileDesignState({
    tree, target: authoring, scope: [tree.root, authoring], view: "interface",
    selection: interfacesMcp, interfaceId: null, edge: null, designScope: null,
  });
  assert.equal(nestedKeep.target.id, authoring.id);
  assert.equal(nestedKeep.view, "interface");
  assert.equal(nestedKeep.selection?.id, interfacesMcp.id);
  assert.equal(nestedKeep.notice, null);

  // Nested consumer is published in interface scope.context and resolves as component (not missing).
  const contracts = new Map([[authoring.id, { path: "authoring/.archkeel.json", node: { id: "authoring" } }]]);
  const ifaceScope = scopeFromPublished("interface", authoring, [authoring], tree.items, [
    edge("interfaces-mcp", "authoring"), edge("cli", "authoring"),
  ], contracts).scope;
  assert.equal(resolveSelection(ifaceScope, interfacesMcp.id, null, null).kind, "component");
  assert.equal(resolveSelection(ifaceScope, topConsumer.id, null, null).kind, "component");

  // Top-level consumer without `public` and consumer WITH `public` both keep provider interface view.
  for (const picked of [topConsumer, otherProvider]) {
    const res = reconcileDesignState({
      tree, target: authoring, scope: [tree.root, authoring], view: "interface",
      selection: picked, interfaceId: null, edge: null, designScope: null,
    });
    assert.equal(res.target.id, authoring.id);
    assert.equal(res.view, "interface");
    assert.equal(res.selection?.id, picked.id);
    assert.equal(res.notice, null);
  }

  // Leaf provider also stays on interface view when a nested consumer is selected.
  const leafProvider = comp("leaf-api", "system", { public: ["api.run"] });
  const leafTree = buildTree(
    { id: "system", name: "System", kind: "system" },
    [[leafProvider, interfaces, topConsumer, otherProvider], [interfacesMcp]],
  );
  const leafKeep = reconcileDesignState({
    tree: leafTree, target: leafProvider, scope: [leafTree.root, leafProvider], view: "interface",
    selection: interfacesMcp, interfaceId: null, edge: null, designScope: null,
  });
  assert.equal(leafKeep.target.id, leafProvider.id);
  assert.equal(leafKeep.view, "interface");
  assert.equal(leafKeep.selection?.id, interfacesMcp.id);

  // Negative: provider losing its last `public` exits interface even when selected consumer has `public`.
  const noPublicLeaf = comp("leaf-api", "system");
  const lostLeafTree = buildTree(
    { id: "system", name: "System", kind: "system" },
    [[noPublicLeaf, otherProvider]],
  );
  const exitedLeaf = reconcileDesignState({
    tree: lostLeafTree, target: leafProvider, scope: [lostLeafTree.root, leafProvider], view: "interface",
    selection: otherProvider, interfaceId: null, edge: null, designScope: null,
  });
  assert.equal(exitedLeaf.view, "system");
  assert.equal(exitedLeaf.target.id, "system");

  const noPublicParent = comp("authoring", "system");
  const lostParentTree = buildTree(
    { id: "system", name: "System", kind: "system" },
    [[noPublicParent, otherProvider], [authoringChild]],
  );
  const exitedParent = reconcileDesignState({
    tree: lostParentTree, target: authoring, scope: [lostParentTree.root, authoring], view: "interface",
    selection: otherProvider, interfaceId: null, edge: null, designScope: null,
  });
  assert.equal(exitedParent.view, "components");
  assert.equal(exitedParent.target.id, authoring.id);

  // Negative: `internal` target losing its last child exits even when selection has children.
  const emptyAuthoringTree = buildTree(
    { id: "system", name: "System", kind: "system" },
    [[noPublicParent, interfaces], [interfacesMcp]],
  );
  const exitedInternal = reconcileDesignState({
    tree: emptyAuthoringTree, target: authoring, scope: [emptyAuthoringTree.root, authoring], view: "internal",
    selection: interfaces, interfaceId: null, edge: null, designScope: null,
  });
  assert.equal(exitedInternal.view, "system");
  assert.equal(exitedInternal.target.id, "system");

  // Return link from a component diagram opened from an interface view (#3232).
  const onInterface = {
    ...readyScopeState(beginScope(initialScope("interface"), authoring, "interface"), 1, authoring, [tree.root, authoring]),
    interfaceId: "component:authoring:application",
  };
  const selectedConsumer = choose(onInterface, interfaces);
  assert.equal(selectedConsumer.selection?.id, interfaces.id);
  assert.equal(selectedConsumer.interfaceId, null);
  const openedContainer = beginScope(selectedConsumer, interfaces, "internal");
  assert.deepEqual(openedContainer.interfaceOrigin, { owner: authoring, interfaceId: "component:authoring:application" });
  // A second beginScope before the first finishes loading must not overwrite interfaceOrigin with the intermediate target.
  const openedWhileLoading = beginScope(openedContainer, authoringChild, "internal");
  assert.deepEqual(openedWhileLoading.interfaceOrigin, { owner: authoring, interfaceId: "component:authoring:application" });
  const containerReady = readyScopeState(openedContainer, openedContainer.request, interfaces, [tree.root, interfaces]);
  assert.deepEqual(containerReady.interfaceOrigin, { owner: authoring, interfaceId: "component:authoring:application" });
  const returned = returnToInterfaceScope(containerReady, tree);
  assert.equal(returned.target.id, authoring.id);
  assert.equal(returned.requestedView, "interface");
  assert.equal(returned.interfaceId, "component:authoring:application");
  assert.equal(returned.preserveSelection, false);
  assert.equal(returned.restoreInterfaceId, true);
  assert.equal(returned.interfaceOrigin, null);
  const cancelledReturn = beginScope(returned, interfaces, "components");
  assert.equal(cancelledReturn.restoreInterfaceId, false);
  const returnedReady = readyScopeState(returned, returned.request, authoring, [tree.root, authoring]);
  assert.equal(returnedReady.view, "interface");
  assert.equal(returnedReady.interfaceId, "component:authoring:application");
  assert.equal(returnedReady.restoreInterfaceId, false);

  // Navigating to system or another interface clears interfaceOrigin; lost `public` clears it safely.
  assert.equal(beginScope(containerReady, tree.root, "system").interfaceOrigin, null);
  assert.equal(beginScope(containerReady, otherProvider, "interface").interfaceOrigin, null);
  assert.equal(beginScope(onInterface, authoring, "components").interfaceOrigin, null);
  const clearedStale = returnToInterfaceScope(containerReady, lostParentTree);
  assert.equal(clearedStale.interfaceOrigin, null);
  assert.equal(clearedStale.target.id, interfaces.id);
});
