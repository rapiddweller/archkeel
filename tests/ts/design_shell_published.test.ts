import assert from "node:assert/strict";
import { test } from "node:test";
import { buildTree } from "../../studio/src/workspace/architecture-tree.js";
import { modeFor, modeRefusal, viewOwner } from "../../studio/src/workspace/design-navigation.js";
import { contractExport, scopeFromPublished } from "../../studio/src/design-interface/design-scope.js";

// The design shell uses only the published records. This ran as an inline probe on the unbundled generated
// modules, which cannot load the standard AJV validator (it uses `require`). It runs on the bundle now.
test("the design shell uses only published records", () => {
  const item = (id, parent, fields = {}) => ({ id, parent, name: id, kind: "component", ...fields });
  const system = item("system", null, { kind: "system" });
  const root = item("component:system", system.id, { path: "" });
  const core = item("component:core", root.id);
  const model = item("component:model", core.id, { public: ["read"] });
  const leaf = item("leaf", model.id);
  const other = item("other", root.id);
  const tree = buildTree(system, [[root, core], [model, leaf, other]]);
  assert.equal(tree.root, root);
  assert.deepEqual(tree.children.get(core.id), [model]);
  assert.deepEqual(tree.chain(leaf.id), [root, core, model, leaf]);
  assert.throws(() => buildTree(system, [[model]]), /parent/);
  assert.throws(() => buildTree(system, [[root, root]]), /repeats/);
  assert.throws(() => buildTree(system, [[item("a", "b"), item("b", "a")]]), /cycle/);

  assert.equal(modeFor("target"), "design");
  assert.equal(modeFor("discovery"), "explore");
  assert.equal(modeFor("verification"), "explore");
  assert.match(modeRefusal("explore", "target"), /No measured scan/);
  assert.match(modeRefusal("design", "verification"), /--target/);
  assert.equal(modeRefusal("design", "target"), null);
  assert.equal(viewOwner("system", tree, model, leaf), root);
  assert.equal(viewOwner("components", tree, root, leaf), core);
  assert.equal(viewOwner("internal", tree, root, model), model);
  assert.equal(viewOwner("interface", tree, root, leaf), null);
  assert.equal(viewOwner("interface", tree, root, model), model);

  const requires = (id, source, target, extra = {}) => ({
    id, source, target, kind: "requires", resolution: "declared", ...extra,
  });
  const first = requires("first", model.id, other.id, {
    through: ["read"], rationale: "Read a record.",
  });
  const second = requires("second", other.id, model.id);
  const missing = requires("missing", model.id, "unpublished");
  const noTarget = requires("no-target", model.id, null);
  const raw = { id: "system", public: [], scan: null };
  const contracts = new Map([
    [root.id, { path: ".archkeel.json", node: raw }],
    [core.id, { path: "core/.archkeel.json", node: { id: "core" } }],
  ]);
  const result = scopeFromPublished("components", core, [model], tree.items, [
    first, second, first, missing, noTarget,
  ], contracts);
  assert.deepEqual(result.scope.members, [model]);
  assert.deepEqual(result.scope.context, [other]);
  assert.deepEqual(result.scope.dependencies.map(dep => dep.edge.id), ["first", "second"]);
  assert.equal(result.scope.dependencies[0].source, model);
  assert.equal(result.scope.dependencies[0].target, other);
  assert.equal(result.scope.dependencies[0].through, first.through);
  assert.equal(result.scope.dependencies[0].rationale, first.rationale);
  assert.equal(result.scope.dependencies[0].edge.scope_class, "boundary");
  assert.equal(result.dropped, 2);
  assert.equal(result.scope.contracts, contracts);
  const provider = scopeFromPublished("interface", model, [model], tree.items, [first], contracts);
  assert.equal(provider.scope.provider, model);
  assert.equal(provider.scope.dependencies[0].edge.target, other.id);

  assert.deepEqual(JSON.parse(contractExport(contracts, [root, core])), {
    ".archkeel.json": raw, "core/.archkeel.json": { id: "core" },
  });
  assert.equal(contractExport(contracts, [root, model]), null);
  assert.equal(contractExport(contracts, []), null);
  assert.equal(contractExport(new Map([
    [root.id, { path: "same", node: raw }], [core.id, { path: "same", node: raw }],
  ]), [root, core]), null);
});
