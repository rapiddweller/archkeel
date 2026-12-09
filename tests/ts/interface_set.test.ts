import assert from "node:assert/strict";
import { test } from "node:test";
import { interfaceItems, interfaceNotice, type DesignScope } from "../../studio/src/design-model/contracts.js";
import { interfacesForScope, scopeFromPublished } from "../../studio/src/design-interface/design-scope.js";
import { CORE, components, declaredUml, item } from "../design_inspector_scope.js";

const idOnly = (contracts: DesignScope["contracts"]): DesignScope["contracts"] => new Map([...contracts].map(([key, view]) => {
  const id = typeof view.node === "object" && view.node !== null && !Array.isArray(view.node) ? view.node.id : null;
  return [key, { path: view.path, node: typeof id === "string" ? { id } : null }];
}));
const loaded = (): DesignScope => ({ ...CORE(), contracts: idOnly(CORE().contracts), dependencies: [] });

test("a scope that the contract nodes have not reached is not-loaded, not empty", () => {
  const owner = item("component:core");
  const scope = scopeFromPublished("components", owner, [], new Map(), [], new Map());
  assert.deepEqual(scope.scope.interfaces, { state: "not-loaded" });
  assert.deepEqual(interfaceItems(scope.scope.interfaces), []);
  assert.match(interfaceNotice(scope.scope.interfaces) ?? "", /not loaded/);
});

test("a measured snapshot without contract documents is unknown and names the reason", () => {
  const set = interfacesForScope({ ...loaded(), contracts: new Map() }, undefined, components).interfaces;
  assert.deepEqual(set, { state: "unknown", reason: "The artifact publishes no contract documents." });
  assert.match(interfaceNotice(set) ?? "", /not published.*no contract documents/);
});

test("v6 contract documents without provides entries produce empty and ignore legacy declared_uml", () => {
  const set = interfacesForScope(loaded(), declaredUml, components).interfaces;
  assert.deepEqual(set, { state: "empty" });
  assert.deepEqual(interfaceItems(set), []);
});

test("a refused marker-6 entry makes the set partial and names the cause", () => {
  const scope = loaded();
  const contracts = new Map(scope.contracts);
  contracts.set("component:core", { path: ".archkeel.json", node: { id: "core", provides: "bad" } });
  const set = interfacesForScope({ ...scope, contracts }, undefined, components).interfaces;
  assert.equal(set.state, "partial");
  assert.match(set.state === "partial" ? set.reason : "", /component:core: provides is not a list/);
});

test("v6 contract documents with valid provides produce a complete set", () => {
  const scope = loaded();
  const contracts = new Map(scope.contracts);
  contracts.set("component:core", {
    path: ".archkeel.json",
    node: {
      id: "core",
      provides: [{
        id: "evaluation",
        operations: [{ name: "evaluate", binding: "core.eval:evaluate" }],
      }],
    },
  });
  const set = interfacesForScope({ ...scope, contracts }, undefined, components).interfaces;
  assert.equal(set.state, "complete");
  assert.ok(interfaceItems(set).some(entry => entry.name === "evaluation"));
  assert.equal(interfaceNotice(set), null);
});
