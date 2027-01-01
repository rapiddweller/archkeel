import assert from "node:assert/strict";
import { test } from "node:test";
import { buildTree } from "../../src/studio/src/workspace/architecture-tree.js";
import { contractsFromSnapshot, treeFromContract } from "../../src/studio/src/workspace/contract-tree.js";
import { designOpenView, modeFor, modeRefusal, viewOwner } from "../../src/studio/src/workspace/design-navigation.js";
import { contractExport, projectSystemContainerDependencies, relationsFromContracts, scopeFromPublished } from "../../src/studio/src/design-interface/design-scope.js";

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
  assert.equal(modeRefusal("design", "verification"), null);
  assert.match(modeRefusal("design", "discovery"), /verified contract/);
  assert.equal(modeRefusal("design", "target"), null);
  assert.equal(viewOwner("system", tree, model, leaf), root);
  assert.equal(viewOwner("components", tree, root, leaf), core);
  assert.equal(viewOwner("internal", tree, root, model), model);
  assert.equal(viewOwner("interface", tree, root, leaf), null);
  assert.equal(viewOwner("interface", tree, root, model), model);
  assert.equal(viewOwner("interface", tree, model, leaf), model);
  assert.equal(viewOwner("interface", tree, model, null), model);
  assert.equal(designOpenView(tree, "system", root), "system");
  assert.equal(designOpenView(tree, "system", core), "components");
  assert.equal(designOpenView(tree, "interface", core), "internal");
  assert.equal(designOpenView(tree, "components", model), "internal");
  assert.equal(designOpenView(tree, "system", leaf), null);
  const soloProvider = item("component:solo", root.id, { public: ["serve"] });
  const soloTree = buildTree(system, [[root, core, soloProvider], [model, leaf, other]]);
  assert.equal(designOpenView(soloTree, "system", soloProvider), "interface");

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

test("live contract snapshot builds hierarchy with contract identity and cross-container projection", () => {
  const snapshot = {
    revision: "rev1234567890",
    architectureRevision: "arch1234567890",
    documents: {
      ".archkeel.json": { id: "archkeel", responsibilities: ["Own the system."] },
      "native/.archkeel.json": { id: "native", responsibilities: ["Rust core."] },
      "native/core/.archkeel.json": {
        id: "native-core",
        responsibilities: ["Run scans."],
        provides: [{ id: "core-api", operations: [{ name: "scan" }] }],
      },
      "src/archkeel/.archkeel.json": {
        id: "shell",
        responsibilities: ["CLI and HTTP."],
        provides: [{ id: "studio-http", operations: [{ name: "map" }] }],
        requires: [{ component: "native-core", rationale: "Run core scans.", through: ["core-api.scan"] }],
      },
      "src/studio/src/.archkeel.json": { id: "studio", responsibilities: ["Browser UI."] },
      "src/studio/src/api/.archkeel.json": {
        id: "api",
        responsibilities: ["Fetch Studio API."],
        requires: [{ component: "shell", rationale: "Read map over HTTP.", through: ["studio-http.map"] }],
      },
    },
  };
  const tree = treeFromContract(snapshot, null);
  assert.ok(tree);
  assert.equal(tree.root.id, "component:archkeel");
  assert.equal(tree.root.name, "archkeel");
  assert.deepEqual(
    (tree.children.get("component:archkeel") ?? []).map(item => item.id).sort(),
    ["component:native", "component:shell", "component:studio"],
  );
  assert.deepEqual(
    (tree.children.get("component:studio") ?? []).map(item => item.id),
    ["component:api"],
  );
  const contracts = contractsFromSnapshot(snapshot);
  const members = tree.children.get(tree.root.id) ?? [];
  const relations = relationsFromContracts([tree.root, ...members], tree.items, contracts);
  const projected = scopeFromPublished("system", tree.root, members, tree.items, relations, contracts);
  const pairs = projected.scope.dependencies.map(dep => `${dep.source.id}->${dep.target.id}`).sort();
  assert.deepEqual(pairs, ["component:shell->component:native", "component:studio->component:shell"]);
  const studioToShell = projected.scope.dependencies.find(
    dep => dep.source.id === "component:studio" && dep.target.id === "component:shell",
  );
  assert.ok(studioToShell);
  assert.deepEqual(studioToShell.through, ["studio-http.map"]);
  assert.equal(studioToShell.projectedFrom?.length, 1);
  assert.equal(studioToShell.projectedFrom?.[0].sourceId, "component:api");
  assert.equal(studioToShell.projectedFrom?.[0].targetId, "component:shell");
  assert.deepEqual(studioToShell.projectedFrom?.[0].through, ["studio-http.map"]);
  assert.equal(studioToShell.grantedOperations, undefined);

  // Never invent edges when no cross-container grant exists.
  const noGrants = projectSystemContainerDependencies(tree.root, members, tree.items, new Map(), []);
  assert.deepEqual(noGrants, []);
});

test("scopeFromPublished separates granted_operations and type_bindings directly", () => {
  const item = (id: string, parent: string | null) => ({ id, parent, name: id, kind: "component" });
  const root = item("component:sys", "system");
  const consumer = item("component:collect", root.id);
  const provider = item("component:facts", root.id);
  const items = new Map([root, consumer, provider].map(entry => [entry.id, entry]));
  const edge = {
    id: "r1",
    source: consumer.id,
    target: provider.id,
    kind: "requires" as const,
    resolution: "declared" as const,
    through: ["facts:sha256_hex", "facts:stable_id"],
    granted_operations: ["public.sha256_hex", "public.stable_id"],
    type_bindings: ["facts:Envelope", "facts:Status", "facts:Record"],
    rationale: "Read digests and ids.",
  };
  const { scope } = scopeFromPublished("components", root, [consumer, provider], items, [edge], new Map());
  assert.equal(scope.dependencies.length, 1);
  assert.deepEqual(scope.dependencies[0].through, ["facts:sha256_hex", "facts:stable_id"]);
  assert.deepEqual(scope.dependencies[0].grantedOperations, ["public.sha256_hex", "public.stable_id"]);
  assert.deepEqual(scope.dependencies[0].typeBindings, ["facts:Envelope", "facts:Status", "facts:Record"]);
});
