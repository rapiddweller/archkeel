import assert from "node:assert/strict";
import { test } from "node:test";
import { isItem } from "../../src/studio/src/api/studio-api-records.js";
import type { StudioItem } from "../../src/studio/src/model/studio-model.js";
import { buildTree } from "../../src/studio/src/workspace/architecture-tree.js";
import { loadPersistedContext, savePersistedContext } from "../../src/studio/src/workspace/context-persistence.js";
import { designTargetForMode, exploreTargetForMode } from "../../src/studio/src/workspace/relationship-context.js";
import {
  collectDescendantComponents, isSubtreeLoaded, resolveDescendantsState, resolveScopeDepth, scopeDepthLabel,
  scopeMembersForDepth, supportsScopeDepth,
} from "../../src/studio/src/workspace/scope-depth.js";
import { system } from "../../src/studio/src/workspace/workspace-state.js";

const adapter: StudioItem = {
  id: "component:adapter",
  name: "Adapter",
  kind: "component",
  parent: "system",
  direct_module_count: 1,
  module_count: 4,
  direct_child_count: 2,
};
const childA: StudioItem = {
  id: "component:child_a",
  name: "Child A",
  kind: "component",
  parent: adapter.id,
  direct_module_count: 1,
  module_count: 2,
  direct_child_count: 1,
};
const childB: StudioItem = {
  id: "component:child_b",
  name: "Child B",
  kind: "component",
  parent: adapter.id,
  direct_module_count: 1,
  module_count: 1,
  direct_child_count: 0,
};
const grandchild: StudioItem = {
  id: "component:grandchild",
  name: "Grandchild",
  kind: "component",
  parent: childA.id,
  direct_module_count: 1,
  module_count: 1,
  direct_child_count: 0,
};
const adapterModule: StudioItem = {
  id: "module:app.adapter",
  name: "app.adapter",
  kind: "module",
  parent: adapter.id,
  path: "app/adapter.py",
};

test("direct depth returns only direct child components while descendants includes the full subtree once", () => {
  const tree = buildTree(system, [[adapter, childA, childB, grandchild, adapterModule]]);
  assert.equal(resolveScopeDepth(undefined), "direct");
  assert.equal(resolveScopeDepth("descendants"), "descendants");
  assert.equal(scopeDepthLabel("direct"), "Direct");
  assert.equal(scopeDepthLabel("descendants"), "All descendants");

  const direct = scopeMembersForDepth(tree, adapter.id, "direct");
  assert.deepEqual(direct.map(item => item.id), [childA.id, childB.id]);

  const descendants = scopeMembersForDepth(tree, adapter.id, "descendants");
  assert.deepEqual(descendants.map(item => item.id), [childA.id, childB.id, grandchild.id]);
  assert.equal(new Set(descendants.map(item => item.id)).size, 3);
});

test("collectDescendantComponents stops cleanly on cyclic children maps", () => {
  const cyclicChildren = new Map<string, readonly StudioItem[]>([
    [adapter.id, [childA, childB]],
    [childA.id, [grandchild, adapter]],
    [grandchild.id, [childA]],
  ]);
  const tree = {
    root: system,
    items: new Map([[system.id, system], [adapter.id, adapter], [childA.id, childA], [childB.id, childB], [grandchild.id, grandchild]]),
    children: cyclicChildren,
    chain: () => [system, adapter],
  };
  const descendants = collectDescendantComponents(tree, adapter.id);
  assert.deepEqual(descendants.map(item => item.id), [childA.id, childB.id, grandchild.id]);
});

test("depth setting is preserved in session context across Explore and Design switches", () => {
  const storage = new Map<string, string>();
  const previousWindow = (globalThis as { window?: unknown }).window;
  const mockStorage = {
    getItem: (key: string) => storage.get(key) ?? null,
    setItem: (key: string, value: string) => { storage.set(key, value); },
    removeItem: (key: string) => { storage.delete(key); },
    clear: () => { storage.clear(); },
    key: () => null,
    length: 0,
  };
  (globalThis as { window?: unknown }).window = { sessionStorage: mockStorage };
  try {
    const projectKey = "verification:adapter-fixture:/";
    savePersistedContext(projectKey, { mode: "explore", depth: "descendants", targetId: adapter.id });
    assert.equal(loadPersistedContext(projectKey).depth, "descendants");

    const tree = buildTree(system, [[adapter, childA, childB, grandchild]]);
    const designNav = designTargetForMode(adapter, tree, system, [system, adapter]);
    assert.equal(designNav.target.id, adapter.id);
    assert.equal(designNav.view, "components");
    savePersistedContext(projectKey, { mode: "design", targetId: designNav.target.id });
    assert.equal(loadPersistedContext(projectKey).depth, "descendants");

    const exploreNav = exploreTargetForMode(designNav.target, tree, system, [system, adapter]);
    assert.equal(exploreNav.id, adapter.id);
    savePersistedContext(projectKey, { mode: "explore", targetId: exploreNav.id });
    assert.equal(loadPersistedContext(projectKey).depth, "descendants");
  } finally {
    if (previousWindow === undefined) {
      delete (globalThis as { window?: unknown }).window;
    } else {
      (globalThis as { window?: unknown }).window = previousWindow;
    }
  }
});

test("isSubtreeLoaded rejects lazy trees with unloaded descendants and accepts complete subtrees", () => {
  const tree = buildTree(system, [[adapter, childA, childB, grandchild]]);
  assert.equal(isSubtreeLoaded(tree, adapter.id), true);

  const partial = { ...tree, loadedParents: new Set([system.id, adapter.id]) };
  assert.equal(isSubtreeLoaded(partial, adapter.id), false);

  const loaded = {
    ...tree,
    loadedParents: new Set([system.id, adapter.id, childA.id, childB.id, grandchild.id]),
  };
  assert.equal(isSubtreeLoaded(loaded, adapter.id), true);
});

test("zero-direct-file parent reports 0 direct modules while still enumerating descendants once", () => {
  const emptyParent: StudioItem = {
    id: "component:empty_parent",
    name: "Empty Parent",
    kind: "component",
    parent: "system",
    direct_module_count: 0,
    module_count: 2,
    direct_child_count: 2,
  };
  const leafX: StudioItem = {
    id: "component:leaf_x",
    name: "Leaf X",
    kind: "component",
    parent: emptyParent.id,
    direct_module_count: 1,
    module_count: 1,
    direct_child_count: 0,
  };
  const leafY: StudioItem = {
    id: "component:leaf_y",
    name: "Leaf Y",
    kind: "component",
    parent: emptyParent.id,
    direct_module_count: 1,
    module_count: 1,
    direct_child_count: 0,
  };
  const tree = buildTree(system, [[emptyParent, leafX, leafY]]);
  const descendants = scopeMembersForDepth(tree, emptyParent.id, "descendants");
  assert.deepEqual(descendants.map(item => item.id), [leafX.id, leafY.id]);
  const directSum = [emptyParent, ...descendants].reduce((sum, item) => sum + (item.direct_module_count ?? 0), 0);
  assert.equal(directSum, emptyParent.module_count);
});

test("supportsScopeDepth accepts only system, part, and component owners", () => {
  for (const kind of ["system", "part", "component"]) {
    assert.equal(supportsScopeDepth(kind), true);
  }
  for (const kind of ["module", "directory", "file_group", "layer", "class", undefined]) {
    assert.equal(supportsScopeDepth(kind), false);
  }
});

test("isItem validates direct_module_count and direct_child_count", () => {
  assert.equal(isItem({ ...adapter, direct_module_count: 1, direct_child_count: 2 }), true);
  assert.equal(isItem({ ...adapter, direct_module_count: null, direct_child_count: null }), true);
  assert.equal(isItem({ ...adapter, direct_module_count: undefined, direct_child_count: undefined }), true);
  assert.equal(isItem({ ...adapter, direct_module_count: -1 }), false);
  assert.equal(isItem({ ...adapter, direct_module_count: "1" }), false);
  assert.equal(isItem({ ...adapter, direct_child_count: -1 }), false);
  assert.equal(isItem({ ...adapter, direct_child_count: 1.5 }), false);
});

test("resolveDescendantsState gates ready output on matching snapshot and owner presence", () => {
  const retry = () => {};
  const treeB = { ...buildTree(system, [[adapter, childA, childB, grandchild]]), snapshot: "snap-B" };
  const base = {
    depth: "descendants" as const,
    mode: "explore" as const,
    files: false,
    ownerId: adapter.id,
    ownerKind: adapter.kind,
    responseSnapshot: "snap-A",
    tree: treeB,
    treeCurrent: false,
    treeFailed: false,
    treeError: null,
    retryTree: retry,
  };

  // Mismatched snapshot while the new tree is still loading stays loading and never leaks snap-B counts.
  assert.deepEqual(resolveDescendantsState(base), { status: "loading" });

  // Mismatched snapshot after the tree finished loading or failed surfaces an error with retry.
  const mismatchError = resolveDescendantsState({ ...base, treeCurrent: true });
  assert.equal(mismatchError?.status, "error");
  assert.equal(mismatchError?.status === "error" ? mismatchError.retry : null, retry);
  assert.equal(resolveDescendantsState({ ...base, treeFailed: true })?.status, "error");

  // Matching snapshot without the owner never emits a false empty ready state.
  const treeMissingOwner = { ...buildTree(system, []), snapshot: "snap-A" };
  assert.equal(resolveDescendantsState({ ...base, tree: treeMissingOwner, treeCurrent: true })?.status, "error");
  const lazyMissingOwner = { ...treeMissingOwner, loadedParents: new Set([system.id]) };
  assert.deepEqual(resolveDescendantsState({ ...base, tree: lazyMissingOwner, treeCurrent: true }), { status: "loading" });

  // Missing map snapshot never publishes ready descendants.
  assert.deepEqual(resolveDescendantsState({ ...base, responseSnapshot: null }), { status: "loading" });

  // Matching snapshot with owner present and loaded subtree returns ready descendants.
  const treeA = { ...buildTree(system, [[adapter, childA, childB, grandchild]]), snapshot: "snap-A" };
  const ready = resolveDescendantsState({ ...base, tree: treeA, treeCurrent: true });
  assert.equal(ready?.status, "ready");
  assert.deepEqual(
    ready?.status === "ready" ? ready.items.map(item => item.id) : [],
    [childA.id, childB.id, grandchild.id],
  );
});
