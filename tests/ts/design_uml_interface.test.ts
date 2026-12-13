import assert from "node:assert/strict";
import { test } from "node:test";
import { signatureLine } from "../../src/studio/src/design-model/contracts.js";
import { buildInterfaceLayout } from "../../src/studio/src/uml/uml-layout.js";

test("test_named_interface_draws_only_the_published_signature_and_types", () => {

  const evalItem = { id: "component:eval", name: "eval" };
  const caller = { id: "component:orchestration", name: "orchestration" };
  const operation = {
    id: "evaluate", name: "evaluate", visibility: "public",
    parameters: [
      { name: "model", type: "&Model" },
      { name: "hold", type: "Option<&Reason>" },
    ],
    returns: "Vec<Outcome>",
  };
  const types = ["Model", "Reason", "Outcome", "Unused"].map((name, index) => ({
    id: name, name, kind: "class", qualifiedName: `fixture.${name}`,
    referencedBy: index < 3 ? [operation.id] : [],
  }));
  const definition = {
    id: "evaluation", name: "Evaluation", providerId: evalItem.id,
    proposal: true, operations: [operation], dataTypes: types,
    consumers: [{ componentId: caller.id, basis: "calls", operationIds: [operation.id] }],
  };
  const scope = {
    view: "interface", owner: evalItem, members: [evalItem], context: [caller],
    provider: evalItem, dependencies: [], interfaces: [definition],
  };
  assert.equal(signatureLine(operation),
    "+ evaluate(model: &Model, hold: Option<&Reason>): Vec<Outcome>");
  assert.equal(signatureLine({ ...operation, parameters: [], returns: null }), "+ evaluate()");
  const withoutTypes = { ...operation, parameters: [{ name: "model", type: null }], returns: null };
  assert.equal(signatureLine(withoutTypes), "+ evaluate(model)");
  assert.equal(signatureLine({ ...operation, parameters: [] }), "+ evaluate(): Vec<Outcome>");
  assert.equal(signatureLine({ name: "evaluate", parameters: [] }), "+ evaluate()");
  const named = buildInterfaceLayout(scope);
  const cards = [...named.cards.values()];
  assert.deepEqual(cards.filter(card => card.kind === "type").map(card => card.dataType), types);
  assert.deepEqual(cards.filter(card => card.kind === "component").map(card => card.item),
    [caller, evalItem]);
  assert.equal(named.lines.filter(line => line.kind === "socket").length, 1);
  assert.equal(named.lines.filter(line => line.kind === "provided").length, 1);
  assert.equal(named.lines.filter(line => line.kind === "type-reference").length, types.length);
  const noTypes = { ...definition, dataTypes: [] };
  const omitTypes = buildInterfaceLayout({ ...scope, interfaces: [noTypes] });
  assert.equal([...omitTypes.cards.values()].some(card => card.kind === "type"), false);
  assert.equal(omitTypes.lines.some(line => line.kind === "type-reference"), false);
  const missingCaller = buildInterfaceLayout({ ...scope, context: [] });
  assert.equal(missingCaller.dropped, 1);
  assert.equal(missingCaller.lines.some(line => line.kind === "socket"), false);
  // Guarantee kept: a definition with no declared data type draws names and signatures only, and no type card.
  const bare = buildInterfaceLayout({ ...scope, interfaces: [{ ...definition, dataTypes: [], operations: [{ ...operation, parameters: [], returns: null }] }] });
  assert.equal([...bare.cards.values()].find(card => card.kind === "classifier").operations[0], "+ evaluate()");
  assert.equal([...bare.cards.values()].some(card => card.kind === "type"), false);
  const secondCaller = { id: "component:second", name: "second" };
  const secondConsumer = { componentId: secondCaller.id, basis: "calls", operationIds: [] };
  const duplicates = [...definition.consumers, secondConsumer, secondConsumer];
  const multiple = buildInterfaceLayout({ ...scope, context: [caller, secondCaller],
    interfaces: [{ ...definition, consumers: duplicates }] });
  const joint = [...multiple.cards.values()].find(card => card.kind === "joint");
  assert.equal(joint.sockets.length, 2);
  assert.notEqual(joint.sockets[0].y, joint.sockets[1].y);
  assert.equal(multiple.lines.filter(line => line.kind === "provided").length, 1);
});
