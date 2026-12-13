import assert from "node:assert/strict";
import { test } from "node:test";
import type { DesignScope } from "../../src/studio/src/design-model/contracts.js";
import { typeKindExplanation, type CardPositions, type MapEdge, type MapResponse, type StudioItem } from "../../src/studio/src/model/studio-model.js";
import { buildTree } from "../../src/studio/src/workspace/architecture-tree.js";
import {
  collectDeclaredLayoutPositions, reconcileDesignState, reconcileExploreState,
} from "../../src/studio/src/workspace/context-persistence.js";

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
