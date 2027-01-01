import assert from "node:assert/strict";
import { test } from "node:test";
import { fetchItem } from "../../src/studio/src/api/studio-api.js";
import {
  applyReveal, beginScope, choose, failReveal, failScope, finishLookup, finishScope, initialScope,
  loadMapWithAncestorRecovery, readyScopeState, startLookup, system,
} from "../../src/studio/src/workspace/workspace-state.js";
import { buildTree, loadArchitectureTree, treeMatchesSnapshot } from "../../src/studio/src/workspace/architecture-tree.js";
import { relationshipContextFromPair } from "../../src/studio/src/workspace/relationship-context.js";
import { reconcileExploreState } from "../../src/studio/src/workspace/context-persistence.js";
import type { DeclaredEntity, MapEdge, MapResponse, StudioItem } from "../../src/studio/src/model/studio-model.js";

const item = (id: string): StudioItem => ({ id, name: id, kind: "component" });
test("exact navigation requires one complete match from the requested snapshot", async () => {
  const original = globalThis.fetch;
  const target = item("module:a/b");
  let reply: { snapshot: string; items: StudioItem[]; next_cursor: string | null } =
    { snapshot: "s1", items: [target], next_cursor: null };
  try {
    globalThis.fetch = async input => {
      const params = new URL(String(input), "http://localhost").searchParams;
      assert.equal(params.get("id"), target.id);
      assert.equal(params.has("text"), false);
      return Response.json(reply);
    };
    assert.deepEqual(await fetchItem(target.id, "s1"), target);
    await assert.rejects(fetchItem(target.id, "s2"), /Invalid item page/);
    reply.items = [];
    assert.equal(await fetchItem(target.id, "s1"), undefined);
    for (const invalid of [item("other"), { ...target, stub: true }]) {
      reply.items = [invalid];
      await assert.rejects(fetchItem(target.id, "s1"), /Invalid/);
    }
    reply = { snapshot: "s1", items: [target], next_cursor: target.id };
    await assert.rejects(fetchItem(target.id, "s1"), /Invalid/);
  } finally { globalThis.fetch = original; }
});
const relation: MapEdge = {
  id: "e1", source: "a", target: "b", kind: "requires", resolution: "declared",
  scope_class: "internal", origin: "declared", drawn: true,
};
const entity: DeclaredEntity = { id: "thing", kind: "class", qualified_name: "shop.Thing" };
const bundle = { source: item("a"), target: item("b"), kind: "requires", origin: "declared" as const, relations: [relation] };
const reply = (snapshot: string): MapResponse => ({
  snapshot, parent: "system", view: "components", items: [], groups: [], scope_chain: [], stubs: [], edges: [],
  scope_counts: {
    internal: { drawn: 0, underlying: 0, not_drawn: 0 }, boundary: { drawn: 0, underlying: 0, not_drawn: 0 },
    external: { drawn: 0, underlying: 0, not_drawn: 0 }, untargeted: { drawn: 0, underlying: 0, not_drawn: 0 },
  },
  next_cursor: null, total: 0, group_total: 0, stub_total: 0, edge_total: 0, scope_complete: true,
});

test("tree pages must all publish the same nonempty snapshot", async () => {
  const original = globalThis.fetch;
  try {
    for (const [first, second, accepted] of [
      ["s1", "s1", true], ["s1", "s2", false], [undefined, "s1", false], ["s1", "", false],
    ] as const) {
      globalThis.fetch = async (input) => {
        const parent = new URL(String(input), "http://localhost").searchParams.get("parent");
        const root = parent === "system";
        return new Response(JSON.stringify({
          ...(root ? first === undefined ? {} : { snapshot: first } : { snapshot: second }),
          items: root ? [{ ...item("shell"), parent: "system", has_children: true }] : [], next_cursor: null,
        }));
      };
      if (accepted) assert.equal((await loadArchitectureTree(() => true))?.snapshot, "s1");
      else await assert.rejects(() => loadArchitectureTree(() => true));
    }
  } finally { globalThis.fetch = original; }
});

test("rescan reconciliation needs the tree and map from the same snapshot", () => {
  const tree = { ...buildTree(system, []), snapshot: "s2" };
  assert.equal(treeMatchesSnapshot(tree, "s2"), true);
  assert.equal(treeMatchesSnapshot(tree, "s1"), false);
  assert.equal(treeMatchesSnapshot(buildTree(system, []), "s2"), false);
  assert.equal(treeMatchesSnapshot(null, "s2"), false);
});

test("a published file group opens under its owner only in the same snapshot", () => {
  const owner = item("owner");
  const group: StudioItem = { id: "group", name: "Files A–F", kind: "file_group", parent: owner.id };
  const ready = finishScope(beginScope(initialScope(), owner), 1, {
    ...reply("s1"), parent: owner.id, scope_chain: [owner], items: [group],
  });
  const open = beginScope(ready, group);
  const page = { ...reply("s1"), parent: group.id, scope_chain: [owner] };
  assert.deepEqual(finishScope(open, open.request, page).scope, [system, owner, group]);
  assert.equal(finishScope(open, open.request, { ...page, snapshot: "s2" }).status, "error");
  assert.equal(finishScope(open, open.request, { ...page, scope_chain: [item("other")] }).status, "error");
});

// One selection: an item, an edge, a bundle or a declared entity. A new choice replaces the old one completely.
test("a new choice replaces the previous selection in every slot", () => {
  const first = choose(initialScope(), item("a"));
  assert.equal(first.selection?.id, "a");
  const edge = choose(first, null, { edge: relation });
  assert.deepEqual([edge.selection, edge.edge?.id, edge.bundle, edge.entity], [null, "e1", null, null]);
  const picked = choose(edge, null, { entity });
  assert.deepEqual([picked.selection, picked.edge, picked.bundle, picked.entity?.id], [null, null, null, "thing"]);
  const lines = choose(picked, null, { bundle });
  assert.deepEqual([lines.selection, lines.edge, lines.entity, lines.bundle?.kind], [null, null, null, "requires"]);
  const second = choose(lines, item("b"));
  assert.deepEqual([second.selection?.id, second.edge, second.bundle, second.entity], ["b", null, null, null]);
});

test("clearing the selection clears every slot", () => {
  const full = choose(initialScope(), null, { entity });
  const cleared = choose(full, null);
  assert.deepEqual([cleared.selection, cleared.edge, cleared.bundle, cleared.entity, cleared.interfaceId], [null, null, null, null, null]);
});

test("finding selection is bound to the evidence snapshot across rescans and late clicks", () => {
  const first = finishScope(beginScope(initialScope(), system), 1, reply("s1"));
  const finding = {
    id: "F1", rule: "R", source_component: "a", target_component: null,
    source: "file", target: null, cause: "cause", evidence: [], locations: [],
  };
  const relationshipContext = relationshipContextFromPair({ snapshot: "s1", finding }, new Map());
  const empty = initialScope();
  assert.equal(choose(empty, null, { relationshipContext }), empty);
  const chosen = choose(first, null, { relationshipContext });
  assert.equal(chosen.relationshipContext?.focus?.finding, finding);
  const rescan = beginScope(chosen, system, undefined, null, true);
  assert.equal(finishScope(rescan, rescan.request, reply("s1")).relationshipContext, relationshipContext);
  const next = finishScope(rescan, rescan.request, reply("s2"));
  assert.equal(next.relationshipContext, null);
  const selected = choose(next, item("b"));
  assert.equal(choose(selected, null, { relationshipContext }), selected);
});

test("a choice keeps the scope and the loaded page", () => {
  const ready = finishScope(beginScope(initialScope(), system), 1, reply("s1"));
  const chosen = choose(ready, item("a"));
  assert.equal(chosen.response?.snapshot, "s1");
  assert.deepEqual(chosen.scope.map(entry => entry.id), [system.id]);
});

// Scope change: the selection is cleared when the new page arrives, and kept while it loads.
test("a scope change clears the selection when the new page arrives, not before", () => {
  const ready = finishScope(beginScope(initialScope(), system), 1, reply("s1"));
  const chosen = choose(ready, item("a"), { back: { from: item("z"), to: "a" } });
  const loading = beginScope(chosen, system);
  assert.equal(loading.selection?.id, "a");
  const arrived = finishScope(loading, loading.request, reply("s2"));
  assert.deepEqual([arrived.selection, arrived.edge, arrived.bundle, arrived.entity, arrived.back, arrived.reveal], [null, null, null, null, null, null]);
  assert.equal(arrived.response?.snapshot, "s2");
});

test("a history visit cannot select a file from a replaced snapshot", () => {
  const owner = item("owner");
  const ready = finishScope(beginScope(initialScope(), system), 1, reply("s1"));
  const selected = item("old");
  const restore = beginScope(ready, owner, undefined, selected, false, [system, owner]);
  const page = { ...reply("s1"), parent: owner.id, scope_chain: [owner] };
  assert.equal(finishScope(restore, restore.request, page).selection, selected);
  const next = finishScope(restore, restore.request, { ...page, snapshot: "s2" });
  assert.equal(next.response?.snapshot, "s2");
  assert.equal(next.selection, null);
});

test("a choice during loading survives only its own scope reply", () => {
  const first = beginScope(initialScope(), system);
  const selected = choose(first, item("shell"));
  assert.equal(readyScopeState(selected, first.request, system, [system]).selection?.id, "shell");
  assert.equal(finishScope(selected, first.request, reply("s1")).selection?.id, "shell");
  const other = item("other");
  const second = beginScope(selected, other);
  assert.equal(readyScopeState(second, first.request, system, [system]), second);
  assert.equal(finishScope(second, first.request, reply("old")), second);
  assert.equal(readyScopeState(second, second.request, other, [system, other]).selection, null);
  assert.equal(finishScope(second, second.request, { ...reply("new"), scope_chain: [other] }, other).selection, null);
});

test("a choice during rescan remains on the reconciliation path", () => {
  const ready = finishScope(beginScope(initialScope(), system), 1, reply("s1"));
  const scanning = beginScope(ready, system, undefined, null, true);
  const selected = choose(scanning, item("shell"));
  assert.equal(selected.after, null);
  assert.equal(selected.preserveSelection, true);
  const arrived = finishScope(selected, scanning.request, reply("s2"));
  assert.equal(arrived.selection?.id, "shell");
});

test("a rescan reconciles a choice made while its page loads", () => {
  const old = { ...item("shell"), parent: "system" };
  const ready = finishScope(beginScope(initialScope(), system), 1, reply("s1"));
  const scanning = beginScope(ready, system, undefined, null, true);
  const selected = choose(scanning, old);
  assert.equal(selected.after, null);
  const refreshed = { ...old, name: "renamed" };
  for (const [entries, expected] of [
    [[old], old],
    [[refreshed], refreshed],
    [[], null],
  ] as const) {
    const tree = buildTree(system, [entries]);
    const page = { ...reply("s2"), items: [...entries] };
    const finished = finishScope(selected, scanning.request, page);
    const result = reconcileExploreState({
      response: page, tree, scope: finished.scope, selection: selected.selection,
      edge: selected.edge, bundle: selected.bundle, entity: selected.entity,
    });
    assert.deepEqual(result.selection, expected);
  }
  const outside = { ...item("outside"), parent: "system" };
  const tree = buildTree(system, [[outside]]);
  const page = reply("s2");
  const result = reconcileExploreState({
    response: page, tree, scope: [system], selection: outside, edge: null, bundle: null, entity: null,
  });
  assert.deepEqual(result.selection, outside);
});

test("a later clear replaces a queued selection while loading", () => {
  const pending = beginScope(initialScope(), system, undefined, item("old"));
  const cleared = choose(pending, null);
  assert.equal(readyScopeState(cleared, pending.request, system, [system]).selection, null);
  assert.equal(finishScope(cleared, pending.request, reply("s1")).selection, null);
});

test("a map reply for an older request is dropped", () => {
  const first = beginScope(initialScope(), system);
  const second = beginScope(first, system);
  const stale = finishScope(second, first.request, reply("old"));
  assert.equal(stale, second);
  assert.equal(stale.response, null);
  assert.equal(finishScope(second, second.request, reply("new")).response?.snapshot, "new");
});

// A reply to a request to open an item applies only while that request is the pending one.
const pending = (state = choose(finishScope(beginScope(initialScope(), system), 1, reply("s1")), item("from"))) => {
  const reveal = { id: "target", from: item("from"), definition: true };
  return { reveal, state: { ...state, reveal } };
};

test("a reply to the pending request selects the found item and offers the way back", () => {
  const { reveal, state } = pending();
  const done = applyReveal(state, reveal, item("target"), { from: reveal.from, to: "target" });
  assert.equal(done.selection?.id, "target");
  assert.equal(done.back?.to, "target");
  assert.equal(done.reveal, null);
});

test("chained reveal navigation preserves back history for going back step by step", () => {
  const first = pending();
  const secondItem = applyReveal(first.state, first.reveal, item("middle"), { from: first.reveal.from, to: "middle" });
  const secondReveal = { id: "leaf", from: item("middle"), definition: false };
  const thirdItem = applyReveal({ ...secondItem, reveal: secondReveal }, secondReveal, item("leaf"), {
    from: secondReveal.from,
    to: "leaf",
  });
  assert.equal(thirdItem.back?.from.id, "middle");
  assert.equal(thirdItem.back?.previous?.from.id, "from");
  const backToMiddle = choose(thirdItem, thirdItem.back!.from, { back: thirdItem.back?.previous ?? null });
  assert.equal(backToMiddle.selection?.id, "middle");
  assert.equal(backToMiddle.back?.from.id, "from");
  const backToFrom = choose(backToMiddle, backToMiddle.back!.from, { back: backToMiddle.back?.previous ?? null });
  assert.equal(backToFrom.selection?.id, "from");
  assert.equal(backToFrom.back, null);
});

test("self-loop reveal preserves existing back history without wiping it", () => {
  const first = pending();
  const atMiddle = applyReveal(first.state, first.reveal, item("middle"), { from: first.reveal.from, to: "middle" });
  const selfLoop = { id: "middle", from: item("middle"), definition: true };
  const stayed = applyReveal({ ...atMiddle, reveal: selfLoop }, selfLoop, item("middle"), null);
  assert.equal(stayed.selection?.id, "middle");
  assert.equal(stayed.back?.from.id, "from");
  assert.equal(stayed.back?.to, "middle");
  assert.equal(stayed.back?.previous, null);
});

test("a reply for an older selection is dropped", () => {
  const { reveal, state } = pending();
  const moved = choose(state, item("other"));
  assert.equal(applyReveal(moved, reveal, item("target"), null), moved);
  assert.equal(failReveal(moved, reveal, "late failure"), moved);
  assert.equal(moved.selection?.id, "other");
});

test("a reply for an older snapshot is dropped", () => {
  const { reveal, state } = pending();
  const loading = beginScope(state, system);
  const arrived = finishScope(loading, loading.request, reply("s2"));
  assert.equal(applyReveal(arrived, reveal, item("target"), null), arrived);
  assert.equal(arrived.selection, null);
});

test("a newer request replaces the older one, and only the newer reply applies", () => {
  const { reveal: older, state } = pending();
  const newer = { id: "newer", from: item("from"), definition: false };
  const replaced = { ...state, reveal: newer };
  assert.equal(applyReveal(replaced, older, item("target"), null), replaced);
  assert.equal(applyReveal(replaced, newer, item("newer"), null).selection?.id, "newer");
});

test("a failure of the pending request shows its error for the item it started from", () => {
  const { reveal, state } = pending();
  const failed = failReveal(state, reveal, "Could not load the related item.");
  assert.deepEqual(failed.revealError, { item: "from", text: "Could not load the related item." });
  assert.equal(failed.reveal, null);
});

test("a reply that arrives while the next scope loads is dropped", () => {
  const { reveal, state } = pending();
  const loading = beginScope(state, system);
  assert.equal(loading.reveal, null);
  assert.equal(applyReveal(loading, reveal, item("target"), null), loading);
  assert.equal(failReveal(loading, reveal, "late failure"), loading);
  assert.equal(loading.selection?.id, "from");
});

test("a reply that arrives after the scope change failed is dropped", () => {
  const { reveal, state } = pending();
  const loading = beginScope(state, system);
  const failed = failScope(loading, loading.request, "no scope");
  assert.equal(failed.status, "error");
  assert.equal(applyReveal(failed, reveal, item("target"), null), failed);
  assert.equal(failed.selection?.id, "from");
  assert.equal(failed.revealError, null);
});

// A search result with no scope of its own opens its owner first and is selected when that scope has loaded.
test("the item to select waits for the scope that was asked for", () => {
  const owner = item("owner");
  const loading = beginScope(initialScope(), owner, undefined, item("result"));
  assert.equal(loading.selection, null);
  assert.equal(loading.after?.id, "result");
  const done = finishScope(loading, loading.request, { ...reply("s1"), scope_chain: [owner] }, owner);
  assert.equal(done.selection?.id, "result");
  assert.equal(done.after, null);
});

test("a newer scope request drops the item that an older one wanted selected", () => {
  const owner = item("owner");
  const first = beginScope(initialScope(), owner, undefined, item("result"));
  const second = beginScope(first, system);
  assert.equal(second.after, null);
  assert.equal(finishScope(second, first.request, reply("old")), second);
});

// A search result with no scope of its own needs the item of its owner. The lookup runs while the person goes on.
test("a late owner reply does not override a newer choice", () => {
  const ready = finishScope(beginScope(initialScope(), system), 1, reply("s1"));
  const started = startLookup(ready);
  const asked = started.lookup;
  const chosen = choose(started, item("B"));
  const late = finishLookup(chosen, asked, item("owner"), item("A"));
  assert.equal(late, chosen);
  assert.equal(late.selection?.id, "B");
  assert.equal(late.status, "ready");
});

test("a late owner reply does not override a newer scope", () => {
  const ready = finishScope(beginScope(initialScope(), system), 1, reply("s1"));
  const started = startLookup(ready);
  const moved = beginScope(started, item("elsewhere"));
  assert.equal(finishLookup(moved, started.lookup, item("owner"), item("A")), moved);
});

test("an owner reply that is still current opens the owner and keeps the result for selection", () => {
  const started = startLookup(finishScope(beginScope(initialScope(), system), 1, reply("s1")));
  const opened = finishLookup(started, started.lookup, item("owner"), item("A"));
  assert.equal(opened.target.id, "owner");
  assert.equal(opened.after?.id, "A");
  assert.equal(finishLookup(started, started.lookup, undefined, item("A")).selection?.id, "A");
});

test("loadMapWithAncestorRecovery walks to the nearest included ancestor only when hiding tests excludes the scope", async () => {
  const srcDir: StudioItem = { id: '["directory","system","src"]', name: "src", kind: "directory", parent: "system" };
  const testsDir: StudioItem = { id: '["directory","system","src/tests"]', name: "tests", kind: "directory", parent: srcDir.id };
  const testMod: StudioItem = { id: 'module:["app","src.tests.test_a"]', name: "test_a", kind: "module", parent: testsDir.id };
  const testCls: StudioItem = { id: 'definition:["app","cls-test"]', name: "TestA", kind: "class", parent: testMod.id };
  const scope = [system, srcDir, testsDir, testMod, testCls];
  const excluded = new Set([testCls.id, testMod.id, testsDir.id]);
  const visited: string[] = [];

  // 1. Disabling Show tests on a nested test class walks up through excluded test module & test dir to included `src`.
  const recovered = await loadMapWithAncestorRecovery(testCls, scope, true, async candidate => {
    visited.push(candidate.id);
    if (excluded.has(candidate.id)) throw new Error("Explorer map: unknown map parent.");
    return { ...reply("s1"), parent: candidate.id, scope_chain: [system, candidate] };
  });
  assert.deepEqual(visited, [testCls.id, testMod.id, testsDir.id, srcDir.id]);
  assert.equal(recovered.recovered, true);
  assert.equal(recovered.owner.id, srcDir.id);
  assert.equal(recovered.page?.parent, srcDir.id);
  assert.match(recovered.notice ?? "", /TestA.*excluded.*src/);

  // 2. When the current scope remains included, it is preserved untouched without touching ancestors.
  const prodMod: StudioItem = { id: 'module:["app","src.app"]', name: "app", kind: "module", parent: srcDir.id };
  const keptVisited: string[] = [];
  const kept = await loadMapWithAncestorRecovery(prodMod, [system, srcDir, prodMod], true, async candidate => {
    keptVisited.push(candidate.id);
    return { ...reply("s1"), parent: candidate.id, scope_chain: [system, srcDir, candidate] };
  });
  assert.deepEqual(keptVisited, [prodMod.id]);
  assert.equal(kept.recovered, false);
  assert.equal(kept.owner.id, prodMod.id);
  assert.equal(kept.notice, null);

  // 3. Unrelated errors or disabled recovery propagate instead of silently falling back.
  await assert.rejects(
    loadMapWithAncestorRecovery(testMod, [system, testMod], true, async () => {
      throw new Error("HTTP 500 Internal Server Error");
    }),
    /HTTP 500/,
  );
  await assert.rejects(
    loadMapWithAncestorRecovery(testMod, [system, testMod], false, async () => {
      throw new Error("Explorer map: unknown map parent.");
    }),
    /unknown map parent/,
  );
});
