import assert from "node:assert/strict";
import { test } from "node:test";
import {
  buildTree, createLazyTreeController, isParentLoaded, loadArchitectureTree, mergeTreeChildren,
  type LazyTreeSnapshot,
} from "../../src/studio/src/workspace/architecture-tree.js";
import {
  createPendingGuard, needsExploreRestoreLookup, reconcileExploreState, rescanLookupFor, resolveExploreRestore, resolveRescanSelection,
} from "../../src/studio/src/workspace/context-persistence.js";
import { snapshotOpenMap, treeActiveIds, visibleRows } from "../../src/studio/src/shell/ArchitectureTree.js";
import { designTargetForMode, resolveExploreModeTarget } from "../../src/studio/src/workspace/relationship-context.js";
import type { MapResponse, StudioItem } from "../../src/studio/src/model/studio-model.js";
import { system } from "../../src/studio/src/workspace/workspace-state.js";

function comp(id: string, parent: string, extra: Partial<StudioItem> = {}): StudioItem {
  return { id, name: id, display_name: id, kind: "component", parent, has_children: true, ...extra };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

/** Build a synthetic 4-level tree whose eager BFS requires exactly 263 `/children` pages. */
function makeLargeFixture(snapshot = "s1") {
  const byParent = new Map<string, StudioItem[]>();
  const root = comp("component:root", "system", { path: "" });
  byParent.set("system", [root]);
  // 1 (system) + 1 (root) + 10 (l2) + 50 (l3) + 201 (l4 with has_children: true) = 263 parent pages.
  const l2 = Array.from({ length: 10 }, (_, i) => comp(`component:l2_${i}`, root.id));
  byParent.set(root.id, l2);
  const l3All: StudioItem[] = [];
  for (const [i, parent] of l2.entries()) {
    const kids = Array.from({ length: 5 }, (_, j) => comp(`component:l3_${i}_${j}`, parent.id));
    byParent.set(parent.id, kids);
    l3All.push(...kids);
  }
  let l4Count = 0;
  for (const [i, parent] of l3All.entries()) {
    const count = i === 0 ? 5 : 4; // 5 + 49*4 = 201
    const kids = Array.from({ length: count }, (_, j) =>
      comp(`component:l4_${l4Count + j}`, parent.id, { has_children: true }));
    l4Count += count;
    byParent.set(parent.id, kids);
    for (const leaf of kids) {
      byParent.set(leaf.id, [{ id: `module:${leaf.id}`, name: "mod", kind: "module", parent: leaf.id }]);
    }
  }
  return {
    root, l2, byParent,
    serve(url: string): { body: string; response: Response } {
      const parent = new URL(url, "http://localhost").searchParams.get("parent") ?? "system";
      const items = byParent.get(parent) ?? [];
      const body = JSON.stringify({ snapshot, items, next_cursor: null });
      return { body, response: new Response(body) };
    },
  };
}

test("benchmark: lazy startup eliminates eager 263-page BFS fan-out", async () => {
  const fixture = makeLargeFixture("s1");
  const original = globalThis.fetch;
  let requests = 0;
  let bytes = 0;
  try {
    globalThis.fetch = async (input) => {
      requests += 1;
      const { body, response } = fixture.serve(String(input));
      bytes += body.length;
      return response;
    };
    const eagerTree = await loadArchitectureTree(() => true, "Demo", undefined, true);
    const eagerRequests = requests;
    const eagerBytes = bytes;
    assert.equal(eagerTree?.items.size, 263); // system + root + 10 + 50 + 201
    assert.equal(eagerRequests, 263);

    requests = 0;
    bytes = 0;
    const lazyTree = await loadArchitectureTree(() => true, "Demo", undefined, false);
    const lazyRequests = requests;
    const lazyBytes = bytes;
    assert.ok(lazyTree);
    assert.equal(lazyRequests, 2); // system -> root -> direct top-level components only
    assert.equal(lazyTree.root.id, fixture.root.id);
    assert.equal(lazyTree.children.get(fixture.root.id)?.length, 10);
    assert.ok(lazyBytes < eagerBytes / 10);
    assert.equal(isParentLoaded(lazyTree, "system"), true);
    assert.equal(isParentLoaded(lazyTree, fixture.root.id), true);
    assert.equal(isParentLoaded(lazyTree, fixture.l2[0].id), false);
    console.log(
      `BENCHMARK tree_startup: eager=${eagerRequests} req (${eagerBytes} B), lazy=${lazyRequests} req (${lazyBytes} B)`,
    );
  } finally {
    globalThis.fetch = original;
  }
});

test("multi-root lazy startup fetches only system children (1 request)", async () => {
  const original = globalThis.fetch;
  const asked: string[] = [];
  try {
    globalThis.fetch = async (input) => {
      const parent = new URL(String(input), "http://localhost").searchParams.get("parent") ?? "";
      asked.push(parent);
      return Response.json({
        snapshot: "s1",
        items: [comp("component:a", "system"), comp("component:b", "system", { has_children: false })],
        next_cursor: null,
      });
    };
    const tree = await loadArchitectureTree(() => true, "Multi", undefined, false);
    assert.ok(tree);
    assert.deepEqual(asked, ["system"]);
    assert.equal(isParentLoaded(tree, "system"), true);
    assert.equal(isParentLoaded(tree, "component:a"), false);
    assert.equal(isParentLoaded(tree, "component:b"), true); // leaf with has_children: false
  } finally {
    globalThis.fetch = original;
  }
});

test("module-only discovery skips /children requests completely", async () => {
  const original = globalThis.fetch;
  let calls = 0;
  try {
    globalThis.fetch = async () => { calls += 1; throw new Error("unexpected fetch"); };
    const discovery: MapResponse = {
      snapshot: "s1", parent: "system", view: "hierarchy",
      items: [{ id: "module:a", name: "a", kind: "module", parent: "system" }],
      groups: [], scope_chain: [], stubs: [], edges: [],
      scope_counts: {
        internal: { drawn: 0, underlying: 0, not_drawn: 0 }, boundary: { drawn: 0, underlying: 0, not_drawn: 0 },
        external: { drawn: 0, underlying: 0, not_drawn: 0 }, untargeted: { drawn: 0, underlying: 0, not_drawn: 0 },
      },
      next_cursor: null, total: 1, module_total: 1, group_total: 0, stub_total: 0, edge_total: 0, scope_complete: true,
    };
    const tree = await loadArchitectureTree(() => true, "ModOnly", discovery, false);
    assert.ok(tree);
    assert.equal(calls, 0);
    assert.equal(tree.snapshot, "s1");
    assert.equal(isParentLoaded(tree, "system"), true);
  } finally {
    globalThis.fetch = original;
  }
});

test("lazy expansion caches per snapshot, deduplicates concurrent opens, and builds exact breadcrumbs", async () => {
  const fixture = makeLargeFixture("s1");
  const original = globalThis.fetch;
  const counts = new Map<string, number>();
  let latest: LazyTreeSnapshot | null = null;
  const ctrl = createLazyTreeController(state => { latest = state; });
  try {
    globalThis.fetch = async (input) => {
      const params = new URL(String(input), "http://localhost").searchParams;
      const parent = params.get("parent") ?? "system";
      counts.set(parent, (counts.get(parent) ?? 0) + 1);
      if (parent !== "system" && parent !== fixture.root.id) {
        assert.equal(params.get("snapshot"), null); // snapshot verified client-side by fetchChildren
      }
      return fixture.serve(String(input)).response;
    };
    await ctrl.loadRoot("0:0:Demo:lazy", "Demo", undefined, false);
    assert.equal(counts.get("system"), 1);
    assert.equal(counts.get(fixture.root.id), 1);
    assert.equal(counts.get(fixture.l2[0].id), undefined);

    // Concurrent expand of same parent issues only 1 request.
    await Promise.all([ctrl.ensureChildren(fixture.l2[0].id), ctrl.ensureChildren(fixture.l2[0].id)]);
    assert.equal(counts.get(fixture.l2[0].id), 1);

    // Repeat open hits cache with 0 extra requests.
    await ctrl.ensureChildren(fixture.l2[0].id);
    assert.equal(counts.get(fixture.l2[0].id), 1);

    // Ensure deeper path loads only ancestors along the branch and gives exact breadcrumb chain.
    const l3Id = "component:l3_0_0";
    await ctrl.ensurePath(["system", fixture.root.id, fixture.l2[0].id, l3Id]);
    assert.equal(counts.get(l3Id), 1);
    assert.equal(counts.get(fixture.l2[1].id), undefined);
    const tree = latest!.tree!;
    assert.deepEqual(
      tree.chain("component:l4_0").map(item => item.id),
      [fixture.root.id, fixture.l2[0].id, l3Id, "component:l4_0"],
    );
  } finally {
    ctrl.dispose();
    globalThis.fetch = original;
  }
});

test("stale root and child responses from a replaced snapshot are dropped", async () => {
  const original = globalThis.fetch;
  const ctrl = createLazyTreeController(() => {});
  const slowRootV1 = deferred<Response>();
  const slowChildS1 = deferred<Response>();
  try {
    let phase = "v1-root";
    globalThis.fetch = async (input) => {
      const parent = new URL(String(input), "http://localhost").searchParams.get("parent");
      if (phase === "v1-root") return slowRootV1.promise;
      if (phase === "s1-root") {
        return Response.json({
          snapshot: "s1",
          items: [comp("component:a", "system")],
          next_cursor: null,
        });
      }
      if (phase === "s1-child" && parent === "component:a") return slowChildS1.promise;
      return Response.json({
        snapshot: "s2",
        items: [comp("component:b", "system")],
        next_cursor: null,
      });
    };

    // Rapid root switch v1 -> s1 drops v1.
    const r1 = ctrl.loadRoot("0:0:Demo:lazy", "Demo", undefined, false);
    phase = "s1-root";
    await ctrl.loadRoot("1:0:Demo:lazy", "Demo", undefined, false);
    slowRootV1.resolve(Response.json({
      snapshot: "old",
      items: [comp("component:stale_root", "system")],
      next_cursor: null,
    }));
    assert.equal(await r1, null);
    assert.equal(ctrl.getState().tree?.snapshot, "s1");
    assert.equal(ctrl.getState().tree?.items.has("component:stale_root"), false);

    // Rapid snapshot switch s1 -> s2 while child fetch is in flight drops stale child.
    phase = "s1-child";
    const childTask = ctrl.ensureChildren("component:a");
    phase = "s2-root";
    await ctrl.loadRoot("2:0:Demo:lazy", "Demo", undefined, false);
    slowChildS1.resolve(Response.json({
      snapshot: "s1",
      items: [comp("component:stale_child", "component:a")],
      next_cursor: null,
    }));
    await childTask;
    const finalTree = ctrl.getState().tree!;
    assert.equal(finalTree.snapshot, "s2");
    assert.equal(finalTree.items.has("component:b"), true);
    assert.equal(finalTree.items.has("component:stale_child"), false);
    assert.equal(finalTree.failedParents, undefined);
  } finally {
    ctrl.dispose();
    globalThis.fetch = original;
  }
});

test("snapshot mismatch, duplicate cursor, wrong parent, and fetch errors stay unloaded and retryable", async () => {
  const original = globalThis.fetch;
  const ctrl = createLazyTreeController(() => {});
  let mode: "mismatch" | "dup-cursor" | "wrong-parent" | "dup-item" | "ok" = "mismatch";
  try {
    globalThis.fetch = async (input) => {
      const params = new URL(String(input), "http://localhost").searchParams;
      const parent = params.get("parent");
      const cursor = params.get("cursor");
      if (parent === "system") {
        return Response.json({ snapshot: "s1", items: [comp("component:a", "system")], next_cursor: null });
      }
      if (mode === "mismatch") {
        return Response.json({ snapshot: "s2", items: [], next_cursor: null });
      }
      if (mode === "dup-cursor") {
        const id = "component:c1";
        if (!cursor) {
          return Response.json({ snapshot: "s1", items: [comp(id, "component:a")], next_cursor: id });
        }
        return Response.json({ snapshot: "s1", items: [comp("component:c2", "component:a")], next_cursor: id });
      }
      if (mode === "wrong-parent") {
        return Response.json({ snapshot: "s1", items: [comp("component:c1", "component:other")], next_cursor: null });
      }
      if (mode === "dup-item") {
        return Response.json({ snapshot: "s1", items: [comp("component:a", "component:a")], next_cursor: null });
      }
      return Response.json({
        snapshot: "s1",
        items: [comp("component:c1", "component:a", { has_children: false })],
        next_cursor: null,
      });
    };

    await ctrl.loadRoot("0:0:Demo:lazy", "Demo", undefined, false);

    for (const [nextMode, pattern] of [
      ["mismatch", /Invalid item page|snapshot/],
      ["dup-cursor", /Invalid item page|cursor/],
      ["wrong-parent", /different parent/],
      ["dup-item", /repeats a component/],
    ] as const) {
      mode = nextMode;
      await ctrl.ensureChildren("component:a");
      const tree = ctrl.getState().tree!;
      assert.equal(isParentLoaded(tree, "component:a"), false, nextMode);
      assert.match(tree.failedParents?.get("component:a") ?? "", pattern, nextMode);
    }

    // Retry succeeds cleanly and clears error.
    mode = "ok";
    await ctrl.ensureChildren("component:a");
    const recovered = ctrl.getState().tree!;
    assert.equal(isParentLoaded(recovered, "component:a"), true);
    assert.equal(recovered.failedParents, undefined);
    assert.equal(recovered.children.get("component:a")?.[0]?.id, "component:c1");
  } finally {
    ctrl.dispose();
    globalThis.fetch = original;
  }
});

test("mergeTreeChildren rejects snapshot mismatches, missing parents, and duplicate IDs", () => {
  const base = { ...buildTree(system, [[comp("component:a", "system")]]), snapshot: "s1", loadedParents: new Set(["system"]) };
  assert.throws(() => mergeTreeChildren(base, system, "component:a", [], "s2"), /snapshot/);
  assert.throws(() => mergeTreeChildren(base, system, "component:missing", [], "s1"), /parent/);
  assert.throws(() => mergeTreeChildren(base, system, "component:a", [comp("component:a", "component:a")], "s1"), /repeats/);
});

test("deep Explore reload restores unloaded depth >= 3 target and selection via exact lookup", async () => {
  const root = comp("component:root", "system", { path: "" });
  const l2 = comp("component:l2", root.id);
  const l3 = comp("component:l3", l2.id);
  const l4 = comp("component:l4", l3.id, { has_children: false });
  const lazyTree = {
    ...buildTree(system, [[root], [l2]]),
    snapshot: "s1",
    loadedParents: new Set(["system", root.id]),
  };
  const lookedUp: string[] = [];
  const lookup = async (id: string, snapshot?: string | null) => {
    assert.equal(snapshot, "s1");
    lookedUp.push(id);
    if (id === l3.id) return l3;
    if (id === l4.id) return l4;
    return undefined;
  };
  assert.equal(needsExploreRestoreLookup(lazyTree, { targetId: l2.id }), false);
  assert.equal(needsExploreRestoreLookup(lazyTree, { targetId: l3.id, selectionId: l4.id }), true);

  const restored = await resolveExploreRestore(lazyTree, { targetId: l3.id, selectionId: l4.id }, "s1", lookup);
  assert.equal(restored.target.id, l3.id);
  assert.equal(restored.selection?.id, l4.id);
  assert.equal(restored.notice, null);
  assert.deepEqual(lookedUp, [l3.id, l4.id]);

  // Missing target falls back to root; lookup error reports an explicit notice.
  const missing = await resolveExploreRestore(lazyTree, { targetId: "component:deleted" }, "s1", lookup);
  assert.equal(missing.target.id, root.id);
  assert.equal(missing.notice, null);

  const failed = await resolveExploreRestore(
    lazyTree, { targetId: l3.id }, "s1", async () => { throw new Error("offline"); },
  );
  assert.equal(failed.target.id, root.id);
  assert.match(failed.notice ?? "", /Could not restore saved scope/);
});

test("Design -> Explore mode switch preserves unloaded depth >= 3 measured components and skips planned nodes", async () => {
  const root = comp("component:root", "system", { path: "" });
  const l2 = comp("component:l2", root.id);
  const l3 = comp("component:l3", l2.id);
  const planned = comp("component:planned", l3.id, { is_planned: true });
  const lazyTree = {
    ...buildTree(system, [[root], [l2]]),
    snapshot: "s1",
    loadedParents: new Set(["system", root.id]),
  };
  const lookedUp: string[] = [];
  const lookup = async (id: string, snapshot?: string | null) => {
    assert.equal(snapshot, "s1");
    lookedUp.push(id);
    return id === l3.id ? l3 : undefined;
  };

  // Measured depth >= 3 component is resolved directly instead of bouncing to l2.
  const deep = await resolveExploreModeTarget(l3, lazyTree, system, [root, l2, l3], "s1", lookup);
  assert.equal(deep.id, l3.id);
  assert.deepEqual(lookedUp, [l3.id]);

  // Planned Design-only child is skipped without lookup and resolves to its measured parent l3.
  lookedUp.length = 0;
  const fromPlanned = await resolveExploreModeTarget(planned, lazyTree, system, [root, l2, l3, planned], "s1", lookup);
  assert.equal(fromPlanned.id, l3.id);
  assert.deepEqual(lookedUp, [l3.id]);

  // Lookup failure falls back cleanly to the deepest loaded ancestor (l2).
  const onError = await resolveExploreModeTarget(
    l3, lazyTree, system, [root, l2, l3], "s1", async () => { throw new Error("offline"); },
  );
  assert.equal(onError.id, l2.id);
});

test("pending restore guard cancels permanently on user navigation and rejects superseded tokens", () => {
  const restore = createPendingGuard(false);
  const first = restore.claim();
  assert.equal(restore.settled, false);

  // A snapshot change claims a new token; the older token can no longer settle or commit.
  const second = restore.claim();
  assert.equal(restore.settle(first), false);
  assert.equal(restore.settled, false);

  // User navigation cancels restoration permanently so a later effect pass cannot restart it.
  restore.cancel();
  assert.equal(restore.settled, true);
  assert.equal(restore.settle(second), false);

  // A later claim after cancellation still cannot commit.
  const third = restore.claim();
  assert.equal(restore.settle(third), false);
});

test("pending mode-switch guard cancels async Explore switch when Design is chosen", async () => {
  const pending = deferred<StudioItem | undefined>();
  const switchGuard = createPendingGuard(false);
  let mode: "design" | "explore" = "design";
  const applied: string[] = [];

  // Start async Design -> Explore switch.
  const exploreToken = switchGuard.claim();
  const task = pending.promise.then(item => {
    if (item && switchGuard.settle(exploreToken)) {
      mode = "explore";
      applied.push(item.id);
    }
  });

  // User chooses Design (or navigates) before lookup resolves.
  switchGuard.cancel();
  mode = "design";
  pending.resolve(comp("component:l3", "component:l2"));
  await task;

  assert.equal(mode, "design");
  assert.deepEqual(applied, []);
});

test("rescan preserves surviving edge-free deep selection B and still reports deleted B or lookup failure", async () => {
  const root = comp("component:root", "system", { path: "" });
  const a = comp("component:a", root.id);
  const b = comp("component:b", a.id, { has_children: false });
  const lazyS2 = {
    ...buildTree(system, [[root], [a]]),
    snapshot: "s2",
    loadedParents: new Set(["system", root.id]),
  };
  const systemMapS2: MapResponse = {
    snapshot: "s2", parent: "system", view: "components",
    items: [root], groups: [], scope_chain: [system], stubs: [], edges: [],
    scope_counts: {
      internal: { drawn: 0, underlying: 0, not_drawn: 0 }, boundary: { drawn: 0, underlying: 0, not_drawn: 0 },
      external: { drawn: 0, underlying: 0, not_drawn: 0 }, untargeted: { drawn: 0, underlying: 0, not_drawn: 0 },
    },
    next_cursor: null, total: 1, module_total: 1, group_total: 0, stub_total: 0, edge_total: 0, scope_complete: true,
  };

  // Surviving deep selection B is verified via exact lookup and preserved with no removal notice.
  const surviving = await resolveRescanSelection(b, systemMapS2, lazyS2, "s2", async (id, snap) => {
    assert.equal(snap, "s2");
    return id === b.id ? b : undefined;
  });
  const kept = reconcileExploreState({
    response: systemMapS2, tree: lazyS2, scope: [system], selection: b,
    edge: null, bundle: null, entity: null, resolvedSelection: surviving,
  });
  assert.equal(kept.selection?.id, b.id);
  assert.equal(kept.notice, null);

  // Genuinely deleted B still reports removal.
  const deleted = await resolveRescanSelection(b, systemMapS2, lazyS2, "s2", async () => undefined);
  const removed = reconcileExploreState({
    response: systemMapS2, tree: lazyS2, scope: [system], selection: b,
    edge: null, bundle: null, entity: null, resolvedSelection: deleted,
  });
  assert.equal(removed.selection?.id, a.id);
  assert.match(removed.notice ?? "", /no longer exists after rescan/);

  // Lookup failure keeps B and reports uncertainty instead of falsely claiming deletion.
  const unknown = await resolveRescanSelection(b, systemMapS2, lazyS2, "s2", async () => { throw new Error("offline"); });
  const keptUnknown = reconcileExploreState({
    response: systemMapS2, tree: lazyS2, scope: [system], selection: b,
    edge: null, bundle: null, entity: null, resolvedSelection: unknown,
  });
  assert.equal(keptUnknown.selection?.id, b.id);
  assert.match(keptUnknown.notice ?? "", /Could not verify whether/);
});

test("Explore -> Design with failed contract keeps unloaded parent A as components, not leaf", () => {
  const root = comp("component:root", "system", { path: "" });
  const a = comp("component:a", root.id, { has_children: true });
  const leaf = comp("component:leaf", root.id, { has_children: false });
  const lazyTree = {
    ...buildTree(system, [[root], [a, leaf]]),
    snapshot: "s1",
    loadedParents: new Set(["system", root.id]),
  };

  // Unloaded parent A is not misclassified as a leaf.
  const fromA = designTargetForMode(a, lazyTree, root, [root, a], null);
  assert.equal(fromA.target.id, a.id);
  assert.equal(fromA.view, "components");

  // True leaf still falls back to root system view with leaf selected.
  const fromLeaf = designTargetForMode(leaf, lazyTree, root, [root, leaf], null);
  assert.equal(fromLeaf.target.id, root.id);
  assert.equal(fromLeaf.view, "system");
  assert.equal(fromLeaf.select?.id, leaf.id);
});

test("clicking current mode Design cancels a pending async Explore switch", async () => {
  const pending = deferred<StudioItem | undefined>();
  const guard = createPendingGuard(false);
  let mode: "design" | "explore" = "design";
  const applied: string[] = [];

  // Replicate workspace.ts setMode ordering: cancelPending runs before `if (next === mode) return`.
  function setMode(next: "design" | "explore") {
    guard.cancel();
    if (next === mode) return;
    const token = guard.claim();
    void pending.promise.then(item => {
      if (item && guard.settle(token)) { mode = next; applied.push(item.id); }
    });
  }

  const exploreToken = guard.claim();
  const task = pending.promise.then(item => {
    if (item && guard.settle(exploreToken)) { mode = "explore"; applied.push(item.id); }
  });
  setMode("design");
  pending.resolve(comp("component:l3", "component:l2"));
  await task;

  assert.equal(mode, "design");
  assert.deepEqual(applied, []);
});

test("snapshot change clears stale manual expanded state while keeping active-path auto-expand", () => {
  const root = comp("component:root", "system", { path: "" });
  const a = comp("component:a", root.id);
  const b = comp("component:b", a.id);
  const c = comp("component:c", b.id, { has_children: false });

  // Within s1, manual toggle on `a` is kept across lazy child loads.
  const openState = { snapshot: "s1", map: new Map([[a.id, true]]) };
  assert.equal(snapshotOpenMap(openState, "s1").get(a.id), true);

  // On rescan to s2, stale manual expand flags from s1 are cleared so unloaded `a` is NOT open & empty.
  const s2Unloaded = { ...buildTree(system, [[root], [a]]), snapshot: "s2", loadedParents: new Set(["system", root.id]) };
  const s2Open = snapshotOpenMap(openState, "s2");
  assert.equal(s2Open.size, 0);
  const rowsUnloaded = visibleRows(s2Unloaded, s2Open, "", new Set([root.id, a.id]));
  assert.equal(rowsUnloaded.find(r => r.item.id === a.id)?.open, false);

  // Once active branch `a -> b -> c` finishes loading in s2, activeIds auto-expands even at level >= 3.
  const s2Loaded = {
    ...buildTree(system, [[root], [a], [b], [c]]),
    snapshot: "s2",
    loadedParents: new Set(["system", root.id, a.id, b.id]),
  };
  const rowsLoaded = visibleRows(s2Loaded, s2Open, "", new Set([root.id, a.id, b.id]));
  assert.equal(rowsLoaded.find(r => r.item.id === a.id)?.open, true);
  assert.equal(rowsLoaded.find(r => r.item.id === b.id)?.open, true);
  assert.equal(rowsLoaded.some(r => r.item.id === c.id), true);

  // Explicit manual collapse within s2 overrides active-path auto-expand.
  const collapsed = snapshotOpenMap({ snapshot: "s2", map: new Map([[b.id, false]]) }, "s2");
  const rowsCollapsed = visibleRows(s2Loaded, collapsed, "", new Set([root.id, a.id, b.id]));
  assert.equal(rowsCollapsed.find(r => r.item.id === b.id)?.open, false);
});

test("lazy child loads keep snapshot identity stable so rescan effect dependencies do not change", async () => {
  const fixture = makeLargeFixture("s2");
  const original = globalThis.fetch;
  let latest: LazyTreeSnapshot | null = null;
  const ctrl = createLazyTreeController(state => { latest = state; });
  try {
    globalThis.fetch = async (input) => fixture.serve(String(input)).response;
    await ctrl.loadRoot("1:0:Demo:lazy", "Demo", undefined, false);
    const snapBefore = latest!.tree?.snapshot ?? null;
    const treeBefore = latest!.tree;
    await ctrl.ensureChildren(fixture.l2[0].id);
    const snapAfter = latest!.tree?.snapshot ?? null;
    const treeAfter = latest!.tree;
    assert.notEqual(treeAfter, treeBefore);
    assert.equal(snapAfter, snapBefore);
    assert.equal(snapAfter, "s2");
  } finally {
    ctrl.dispose();
    globalThis.fetch = original;
  }
});

test("retrying a transiently failed ancestor resumes ensurePath and loads descendants B and C", async () => {
  const root = comp("component:root", "system", { path: "" });
  const a = comp("component:a", root.id);
  const b = comp("component:b", a.id);
  const c = comp("component:c", b.id, { has_children: false });
  const original = globalThis.fetch;
  let failA = true;
  let latest: LazyTreeSnapshot | null = null;
  const ctrl = createLazyTreeController(state => { latest = state; });
  try {
    globalThis.fetch = async (input) => {
      const parent = new URL(String(input), "http://localhost").searchParams.get("parent");
      if (parent === "system") return Response.json({ snapshot: "s1", items: [root], next_cursor: null });
      if (parent === root.id) return Response.json({ snapshot: "s1", items: [a], next_cursor: null });
      if (parent === a.id) {
        if (failA) return new Response("transient", { status: 500 });
        return Response.json({ snapshot: "s1", items: [b], next_cursor: null });
      }
      if (parent === b.id) return Response.json({ snapshot: "s1", items: [c], next_cursor: null });
      return Response.json({ snapshot: "s1", items: [], next_cursor: null });
    };
    await ctrl.loadRoot("0:0:Demo:lazy", "Demo", undefined, false);
    await ctrl.ensurePath(["system", root.id, a.id, b.id, c.id]);
    assert.equal(isParentLoaded(latest!.tree!, a.id), false);
    assert.equal(latest!.tree!.items.has(b.id), false);
    assert.equal(latest!.tree!.items.has(c.id), false);
    assert.ok(latest!.tree!.failedParents?.has(a.id));

    // Retrying A succeeds and automatically resumes ensurePath to load B and C.
    failA = false;
    await ctrl.ensureChildren(a.id);
    const recovered = latest!.tree!;
    assert.equal(isParentLoaded(recovered, a.id), true);
    assert.equal(isParentLoaded(recovered, b.id), true);
    assert.equal(recovered.items.has(b.id), true);
    assert.equal(recovered.items.has(c.id), true);
    assert.equal(recovered.failedParents, undefined);
  } finally {
    ctrl.dispose();
    globalThis.fetch = original;
  }
});

test("overlapping navigation retry drains pendingResume after earlier branch finishes", async () => {
  const root = comp("component:root", "system", { path: "" });
  const a = comp("component:a", root.id);
  const b = comp("component:b", a.id);
  const x = comp("component:x", root.id);
  const y = comp("component:y", x.id);
  const z = comp("component:z", y.id, { has_children: false });
  const slowB = deferred<Response>();
  const original = globalThis.fetch;
  let failX = true;
  let latest: LazyTreeSnapshot | null = null;
  const ctrl = createLazyTreeController(state => { latest = state; });
  try {
    globalThis.fetch = async (input) => {
      const parent = new URL(String(input), "http://localhost").searchParams.get("parent");
      if (parent === "system") return Response.json({ snapshot: "s1", items: [root], next_cursor: null });
      if (parent === root.id) return Response.json({ snapshot: "s1", items: [a, x], next_cursor: null });
      if (parent === a.id) return Response.json({ snapshot: "s1", items: [b], next_cursor: null });
      if (parent === b.id) return slowB.promise;
      if (parent === x.id) {
        if (failX) return new Response("transient", { status: 500 });
        return Response.json({ snapshot: "s1", items: [y], next_cursor: null });
      }
      if (parent === y.id) return Response.json({ snapshot: "s1", items: [z], next_cursor: null });
      return Response.json({ snapshot: "s1", items: [], next_cursor: null });
    };
    await ctrl.loadRoot("0:0:Demo:lazy", "Demo", undefined, false);

    // Start root -> A -> B where A finishes immediately and B stays pending inside resume.
    const firstPath = ctrl.ensurePath(["system", root.id, a.id, b.id]);
    await new Promise(resolve => setTimeout(resolve, 10));
    assert.equal(isParentLoaded(latest!.tree!, a.id), true);

    // Navigate to root -> X -> Y -> Z, fail X, then retry X BEFORE B resolves.
    await ctrl.ensurePath(["system", root.id, x.id, y.id, z.id]);
    assert.ok(latest!.tree!.failedParents?.has(x.id));
    failX = false;
    await ctrl.ensureChildren(x.id);
    assert.equal(isParentLoaded(latest!.tree!, x.id), true);

    // Once B resolves, the drain loop resumes lastPath (root -> X -> Y -> Z) and loads Y and Z.
    slowB.resolve(Response.json({ snapshot: "s1", items: [], next_cursor: null }));
    await firstPath;
    const finalTree = latest!.tree!;
    assert.equal(isParentLoaded(finalTree, b.id), true);
    assert.equal(isParentLoaded(finalTree, y.id), true);
    assert.equal(finalTree.items.has(y.id), true);
    assert.equal(finalTree.items.has(z.id), true);
    assert.equal(finalTree.failedParents, undefined);
  } finally {
    ctrl.dispose();
    globalThis.fetch = original;
  }
});

test("previous snapshot pending path resume cannot suppress or clear replacement snapshot retry", async () => {
  const root = comp("component:root", "system", { path: "" });
  const a = comp("component:a", root.id);
  const b = comp("component:b", a.id);
  const x = comp("component:x", root.id);
  const y = comp("component:y", x.id);
  const z = comp("component:z", y.id, { has_children: false });
  const slowB = deferred<Response>();
  const slowY = deferred<Response>();
  const original = globalThis.fetch;
  let currentSnap = "s1";
  let failX = true;
  let latest: LazyTreeSnapshot | null = null;
  const ctrl = createLazyTreeController(state => { latest = state; });
  try {
    globalThis.fetch = async (input) => {
      const url = new URL(String(input), "http://localhost");
      const parent = url.searchParams.get("parent");
      const snap = currentSnap;
      if (snap === "s1") {
        if (parent === "system") return Response.json({ snapshot: "s1", items: [root], next_cursor: null });
        if (parent === root.id) return Response.json({ snapshot: "s1", items: [a], next_cursor: null });
        if (parent === a.id) return Response.json({ snapshot: "s1", items: [b], next_cursor: null });
        if (parent === b.id) return slowB.promise;
      } else {
        if (parent === "system") return Response.json({ snapshot: "s2", items: [root], next_cursor: null });
        if (parent === root.id) return Response.json({ snapshot: "s2", items: [x], next_cursor: null });
        if (parent === x.id) {
          if (failX) return new Response("transient", { status: 500 });
          return Response.json({ snapshot: "s2", items: [y], next_cursor: null });
        }
        if (parent === y.id) return slowY.promise;
      }
      return Response.json({ snapshot: snap, items: [], next_cursor: null });
    };

    // Start S1 path root -> A -> B so A finishes and B stays pending inside S1's resume.
    await ctrl.loadRoot("0:0:Demo:lazy", "Demo", undefined, false);
    const s1Path = ctrl.ensurePath(["system", root.id, a.id, b.id]);
    await new Promise(resolve => setTimeout(resolve, 10));
    assert.equal(isParentLoaded(latest!.tree!, a.id), true);

    // Rescan to S2 while S1's B is still in flight; fail X, then retry X BEFORE B resolves.
    currentSnap = "s2";
    await ctrl.loadRoot("1:0:Demo:lazy", "Demo", undefined, false);
    await ctrl.ensurePath(["system", root.id, x.id, y.id, z.id]);
    assert.ok(latest!.tree!.failedParents?.has(x.id));
    failX = false;
    const retryX = ctrl.ensureChildren(x.id);
    await new Promise(resolve => setTimeout(resolve, 10));
    assert.equal(isParentLoaded(latest!.tree!, x.id), true);
    assert.equal(latest!.tree!.items.has(y.id), true);

    // Resolving stale S1's B must not interfere with S2's active resume waiting on Y.
    slowB.resolve(Response.json({ snapshot: "s1", items: [], next_cursor: null }));
    await s1Path;

    // Resolving S2's Y finishes loading Z.
    slowY.resolve(Response.json({ snapshot: "s2", items: [z], next_cursor: null }));
    await retryX;
    const finalTree = latest!.tree!;
    assert.equal(finalTree.snapshot, "s2");
    assert.equal(isParentLoaded(finalTree, x.id), true);
    assert.equal(isParentLoaded(finalTree, y.id), true);
    assert.equal(finalTree.items.has(z.id), true);
    assert.equal(finalTree.failedParents, undefined);
  } finally {
    ctrl.dispose();
    globalThis.fetch = original;
  }
});

test("changed selection during deferred rescan lookup stays unverified instead of falsely deleted", async () => {
  const root = comp("component:root", "system", { path: "" });
  const a = comp("component:a", root.id);
  const b = comp("component:b", a.id, { has_children: false });
  const c = comp("component:c", a.id, { has_children: false });
  const lazyS2 = {
    ...buildTree(system, [[root]]),
    snapshot: "s2",
    loadedParents: new Set(["system"]),
  };
  const scopeMapS2: MapResponse = {
    snapshot: "s2", parent: root.id, view: "contents",
    items: [], groups: [], scope_chain: [system, root], stubs: [], edges: [],
    scope_counts: {
      internal: { drawn: 0, underlying: 0, not_drawn: 0 }, boundary: { drawn: 0, underlying: 0, not_drawn: 0 },
      external: { drawn: 0, underlying: 0, not_drawn: 0 }, untargeted: { drawn: 0, underlying: 0, not_drawn: 0 },
    },
    next_cursor: null, total: 0, module_total: 0, group_total: 0, stub_total: 0, edge_total: 0, scope_complete: true,
  };
  const lookupB = deferred<StudioItem | undefined>();
  const resolvedPromise = resolveRescanSelection(b, scopeMapS2, lazyS2, "s2", () => lookupB.promise);
  lookupB.resolve(b);
  const resolvedForB = await resolvedPromise;

  // Unchanged B uses the lookup result and is preserved cleanly.
  const keptB = reconcileExploreState({
    response: scopeMapS2, tree: lazyS2, scope: [system, root], selection: b,
    edge: null, bundle: null, entity: null,
    resolvedSelection: rescanLookupFor(b, b, resolvedForB),
  });
  assert.equal(keptB.selection?.id, b.id);
  assert.equal(keptB.notice, null);

  // User switches selection to surviving deep C while B's lookup is pending -> C stays unverified, never deleted.
  const keptC = reconcileExploreState({
    response: scopeMapS2, tree: lazyS2, scope: [system, root], selection: c,
    edge: null, bundle: null, entity: null,
    resolvedSelection: rescanLookupFor(c, b, resolvedForB),
  });
  assert.equal(keptC.selection?.id, c.id);
  assert.match(keptC.notice ?? "", /Could not verify whether/);
  assert.doesNotMatch(keptC.notice ?? "", /no longer exists/);

  // If C is already present in the replacement map, it refreshes cleanly even with the mismatched lookup.
  const withC = { ...scopeMapS2, items: [c], total: 1, module_total: 1 };
  const refreshedC = reconcileExploreState({
    response: withC, tree: lazyS2, scope: [system, root], selection: c,
    edge: null, bundle: null, entity: null,
    resolvedSelection: rescanLookupFor(c, b, resolvedForB),
  });
  assert.equal(refreshedC.selection?.id, c.id);
  assert.equal(refreshedC.notice, null);
});

test("reload/rescan at root scope with deep selection B loads ancestry A so B has a row and highlight", async () => {
  const root = comp("component:root", "system", { path: "" });
  const a = comp("component:a", root.id);
  const b = comp("component:b", a.id, { has_children: false });
  const byId = new Map([root, a, b].map(item => [item.id, item]));
  const original = globalThis.fetch;
  const childrenFetched: string[] = [];
  let latest: LazyTreeSnapshot | null = null;
  const ctrl = createLazyTreeController(state => { latest = state; });
  try {
    globalThis.fetch = async (input) => {
      const url = new URL(String(input), "http://localhost");
      if (url.pathname === "/api/v1/search") {
        const id = url.searchParams.get("id") ?? "";
        const found = byId.get(id);
        return Response.json({ snapshot: "s2", items: found ? [found] : [], next_cursor: null, total: found ? 1 : 0 });
      }
      const parent = url.searchParams.get("parent") ?? "";
      childrenFetched.push(parent);
      if (parent === "system") return Response.json({ snapshot: "s2", items: [root], next_cursor: null });
      if (parent === root.id) return Response.json({ snapshot: "s2", items: [a], next_cursor: null });
      if (parent === a.id) return Response.json({ snapshot: "s2", items: [b], next_cursor: null });
      return Response.json({ snapshot: "s2", items: [], next_cursor: null });
    };

    await ctrl.loadRoot("1:0:Demo:lazy", "Demo", undefined, false);
    assert.equal(latest!.tree!.items.has(a.id), true);
    assert.equal(latest!.tree!.items.has(b.id), false);

    // Passing [root, B] (when B is missing from the lazy tree) resolves B's parent A and loads A.
    await ctrl.ensurePath([system.id, root.id, b.id]);
    const tree = latest!.tree!;
    assert.equal(isParentLoaded(tree, a.id), true);
    assert.equal(tree.items.has(b.id), true);
    assert.deepEqual(childrenFetched, ["system", root.id, a.id]);

    const activeIds = treeActiveIds([system, root], tree, b);
    const rows = visibleRows(tree, snapshotOpenMap({ snapshot: "s2", map: new Map() }, "s2"), "", activeIds);
    assert.equal(rows.find(row => row.item.id === a.id)?.open, true);
    assert.equal(rows.some(row => row.item.id === b.id), true);
  } finally {
    ctrl.dispose();
    globalThis.fetch = original;
  }
});

test("depth-4 selection at root scope resolves A -> M, resumes on retry, and expands level-3 M", async () => {
  const root = comp("component:root", "system", { path: "" });
  const a = comp("component:a", root.id);
  const m = comp("component:m", a.id);
  const b = comp("component:b", m.id, { has_children: true });
  const byId = new Map([root, a, m, b].map(item => [item.id, item]));
  const original = globalThis.fetch;
  const childrenFetched: string[] = [];
  let failA = true;
  let latest: LazyTreeSnapshot | null = null;
  const ctrl = createLazyTreeController(state => { latest = state; });
  try {
    globalThis.fetch = async (input) => {
      const url = new URL(String(input), "http://localhost");
      if (url.pathname === "/api/v1/search") {
        const id = url.searchParams.get("id") ?? "";
        const found = byId.get(id);
        return Response.json({ snapshot: "s2", items: found ? [found] : [], next_cursor: null, total: found ? 1 : 0 });
      }
      const parent = url.searchParams.get("parent") ?? "";
      childrenFetched.push(parent);
      if (parent === "system") return Response.json({ snapshot: "s2", items: [root], next_cursor: null });
      if (parent === root.id) return Response.json({ snapshot: "s2", items: [a], next_cursor: null });
      if (parent === a.id) {
        if (failA) return new Response("transient", { status: 500 });
        return Response.json({ snapshot: "s2", items: [m], next_cursor: null });
      }
      if (parent === m.id) return Response.json({ snapshot: "s2", items: [b], next_cursor: null });
      return Response.json({ snapshot: "s2", items: [], next_cursor: null });
    };

    await ctrl.loadRoot("1:0:Demo:lazy", "Demo", undefined, false);
    // Workspace passes B.parent (M.id) as ensureOwner so B's own children are not fetched needlessly.
    await ctrl.ensurePath([system.id, root.id, m.id]);
    assert.equal(isParentLoaded(latest!.tree!, a.id), false);
    assert.ok(latest!.tree!.failedParents?.has(a.id));

    // Retrying A resumes loading M and materializes B without fetching B's children.
    failA = false;
    await ctrl.ensureChildren(a.id);
    const tree = latest!.tree!;
    assert.equal(isParentLoaded(tree, a.id), true);
    assert.equal(isParentLoaded(tree, m.id), true);
    assert.equal(isParentLoaded(tree, b.id), false);
    assert.equal(tree.items.has(b.id), true);
    assert.equal(childrenFetched.includes(b.id), false);

    // M is level 3; treeActiveIds includes M via selection chain so M auto-expands and B is visible.
    const activeIds = treeActiveIds([system, root], tree, b);
    assert.equal(activeIds.has(m.id), true);
    const rows = visibleRows(tree, new Map(), "", activeIds);
    assert.equal(rows.find(row => row.item.id === a.id)?.open, true);
    assert.equal(rows.find(row => row.item.id === m.id)?.open, true);
    assert.equal(rows.some(row => row.item.id === b.id), true);
  } finally {
    ctrl.dispose();
    globalThis.fetch = original;
  }
});

test("multi-root selection auto-expands level-3 parent A and handles missing/cyclic ancestors safely", async () => {
  const root = comp("component:root", "system");
  const other = comp("component:other", "system", { has_children: false });
  const a = comp("component:a", root.id);
  const b = comp("component:b", a.id, { has_children: false });
  const multiTree = {
    ...buildTree(system, [[root, other], [a], [b]]),
    snapshot: "s1",
    loadedParents: new Set(["system", root.id, a.id]),
  };
  const activeIds = treeActiveIds([system], multiTree, b);
  assert.equal(activeIds.has(root.id), true);
  assert.equal(activeIds.has(a.id), true);
  const rows = visibleRows(multiTree, new Map(), "", activeIds);
  assert.equal(rows.find(row => row.item.id === a.id)?.open, true);
  assert.equal(rows.some(row => row.item.id === b.id), true);

  // Cyclic parent pointers and lookup errors terminate safely without fabricating nodes.
  const cyc1 = comp("component:cyc1", "component:cyc2");
  const cyc2 = comp("component:cyc2", "component:cyc1");
  const byId = new Map([cyc1, cyc2].map(item => [item.id, item]));
  const original = globalThis.fetch;
  let latest: LazyTreeSnapshot | null = null;
  const ctrl = createLazyTreeController(state => { latest = state; });
  try {
    globalThis.fetch = async (input) => {
      const url = new URL(String(input), "http://localhost");
      if (url.pathname === "/api/v1/search") {
        const id = url.searchParams.get("id") ?? "";
        if (id === "component:boom") return new Response("offline", { status: 500 });
        const found = byId.get(id);
        return Response.json({ snapshot: "s1", items: found ? [found] : [], next_cursor: null, total: found ? 1 : 0 });
      }
      return Response.json({ snapshot: "s1", items: [root, other], next_cursor: null });
    };
    await ctrl.loadRoot("0:0:Multi:lazy", "Multi", undefined, false);
    await ctrl.ensurePath(["system", "component:cyc1", "component:boom", "component:missing"]);
    assert.equal(latest!.tree!.items.has("component:cyc1"), false);
    assert.equal(latest!.tree!.items.has("component:boom"), false);
    assert.equal(latest!.tree!.items.has("component:missing"), false);
  } finally {
    ctrl.dispose();
    globalThis.fetch = original;
  }
});
