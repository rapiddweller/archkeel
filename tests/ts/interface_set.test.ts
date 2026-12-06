import assert from "node:assert/strict";
import { test } from "node:test";
import { interfaceItems, interfaceNotice, type DesignScope } from "../../studio/src/design/contracts.js";
import { interfacesForScope, scopeFromPublished } from "../../studio/src/design/design-scope.js";
import type { DeclaredUml } from "../../studio/src/studio-model.js";
import { CORE, components, declaredUml, item } from "../design_inspector_scope.js";

// The scope of the fixture holds the published contract nodes, so the lookup of UML component ids works.
const loaded = (): DesignScope => ({ ...CORE(), dependencies: [] });
const noInterface: DeclaredUml = { schema_version: "test", entities: [], relationships: [] };

function interfacesOf(scope: DesignScope, uml: DeclaredUml | null | undefined) {
  return interfacesForScope(scope, uml, components).interfaces;
}

test("a scope that the contract nodes have not reached is not-loaded, not empty", () => {
  const owner = item("component:core");
  const scope = scopeFromPublished("components", owner, [], new Map(), [], new Map());
  assert.deepEqual(scope.scope.interfaces, { state: "not-loaded" });
  assert.deepEqual(interfaceItems(scope.scope.interfaces), []);
  assert.match(interfaceNotice(scope.scope.interfaces) ?? "", /not loaded/);
});

test("a measured snapshot without declared UML is unknown and names the reason", () => {
  const set = interfacesOf(loaded(), undefined);
  assert.deepEqual(set, { state: "unknown", reason: "The artifact publishes no declared UML." });
  assert.match(interfaceNotice(set) ?? "", /not published.*no declared UML/);
});

test("declared UML with no entity list is unknown, not empty", () => {
  const set = interfacesOf(loaded(), { schema_version: "test" });
  assert.equal(set.state, "unknown");
});

test("a Target contract that declares no UML is empty", () => {
  assert.deepEqual(interfacesOf(loaded(), null), { state: "empty" });
});

test("an empty entity array is empty and never complete", () => {
  const set = interfacesOf(loaded(), noInterface);
  assert.deepEqual(set, { state: "empty" });
  assert.notEqual(set.state, "complete");
  assert.deepEqual(interfaceItems(set), []);
});

test("an unpublished component makes the set partial even when no interface remains", () => {
  const uml: DeclaredUml = {
    ...noInterface,
    relationships: [{ id: "ghost-call", kind: "calls", source_id: "ghost", target_id: "evaluation-evaluate" }],
    entities: [{ id: "evaluation-evaluate", kind: "method", qualified_name: "x.evaluate", parent_id: "evaluation" },
      { id: "evaluation", kind: "interface", qualified_name: "x.Evaluation" }],
  };
  const set = interfacesOf(loaded(), uml);
  assert.equal(set.state, "partial");
  assert.match(set.state === "partial" ? set.reason : "", /ghost/);
  assert.notEqual(set.state, "empty");
});

test("a declared interface without a provider component is a gap, not a silent drop", () => {
  const uml: DeclaredUml = { ...noInterface, entities: [{ id: "orphan", kind: "interface", qualified_name: "x.Orphan" }] };
  const set = interfacesOf(loaded(), uml);
  assert.equal(set.state, "partial");
  assert.match(set.state === "partial" ? set.reason : "", /1 declared interface names no provider/);
});

// Guarantee kept: no declared UML never turns public names into interfaces. The set is unknown and has no item.
test("without declared UML, no interface is invented from public names", () => {
  const set = interfacesOf({ ...CORE() }, undefined);
  assert.equal(set.state, "unknown");
  assert.deepEqual(interfaceItems(set), []);
});

test("the full published UML gives a complete set with its items", () => {
  const set = interfacesOf(CORE(), declaredUml);
  assert.equal(set.state, "complete");
  assert.ok(interfaceItems(set).some(entry => entry.id === "evaluation"));
  assert.equal(interfaceNotice(set), null);
});
