import assert from "node:assert/strict";
import { test } from "node:test";
import { interfaceItems, interfaceNotice, type DesignScope } from "../../src/studio/src/design-model/contracts.js";
import { interfacesForScope, scopeFromPublished } from "../../src/studio/src/design-interface/design-scope.js";
import { resolveSelection } from "../../src/studio/src/inspector/design/view-model.js";
import { CORE, item } from "../design_inspector_scope.js";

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
  const set = interfacesForScope({ ...loaded(), contracts: new Map() });
  assert.deepEqual(set, { state: "unknown", reason: "The artifact publishes no contract documents." });
  assert.match(interfaceNotice(set) ?? "", /not published.*no contract documents/);
});

test("v6 contract documents without provides entries produce empty and ignore legacy declared_uml", () => {
  const set = interfacesForScope(loaded());
  assert.deepEqual(set, { state: "empty" });
  assert.deepEqual(interfaceItems(set), []);
});

test("a refused marker-6 entry makes the set partial and names the cause", () => {
  const scope = loaded();
  const contracts = new Map(scope.contracts);
  contracts.set("component:core", { path: ".archkeel.json", node: { id: "core", provides: "bad" } });
  const set = interfacesForScope({ ...scope, contracts });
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
  const set = interfacesForScope({ ...scope, contracts });
  assert.equal(set.state, "complete");
  assert.ok(interfaceItems(set).some(entry => entry.name === "evaluation"));
  assert.equal(interfaceNotice(set), null);
});

test("opening a valid interface keeps the refused consumer grant visible", () => {
  const scope = loaded();
  const contracts = new Map(scope.contracts);
  contracts.set("component:core", { path: "core/.archkeel.json", node: {
    id: "core", provides: [{ id: "evaluation", operations: [{ name: "evaluate", binding: "core:run" }] }],
  } });
  contracts.set("component:client", { path: "client/.archkeel.json", node: {
    id: "client", requires: [{ component: "core", rationale: "Use the API.", through: ["evaluation.missing"] }],
  } });
  const interfaces = interfacesForScope({ ...scope, contracts });
  const [api] = interfaceItems(interfaces);
  assert.equal(interfaces.state, "partial");
  const detail = resolveSelection({ ...scope, contracts, interfaces }, null, null, api.id);
  assert.equal(detail.kind, "interface");
  if (detail.kind !== "interface") return;
  assert.equal(detail.model.operations[0].operation.name, "evaluate");
  assert.deepEqual(detail.model.consumers, []);
  assert.match(detail.model.incompleteNotice ?? "", /client.*evaluation.missing/);
});
