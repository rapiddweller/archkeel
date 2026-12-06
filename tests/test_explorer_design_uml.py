# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check the layout input and label geometry of the Studio Design board."""

from test_explorer_whiteboard import check_javascript


def test_design_layout_uses_published_records() -> None:
    check_javascript(
        r"""
import assert from "node:assert/strict";
import { fixtureScope } from "./tests/explorer-uml-scope.mjs";
import { buildUmlLayout, interfaceModel } from "./src/archkeel/cli/assets/design/uml-layout.js";

const system = fixtureScope("system", "system");
const drawing = buildUmlLayout(system);
assert.equal(drawing.graph.layoutOptions["elk.edgeRouting"], "ORTHOGONAL");
assert.deepEqual([...drawing.cards.values()].map(({ item }) => item.name).sort(),
  ["core", "report-explorer", "shell", "studio"]);
assert.deepEqual(drawing.lines.map(({ label }) => label).sort(),
  ["contract, verify", "http", "published_frame"]);
assert.equal(drawing.lines[0].dependency, system.dependencies[0]);
assert.equal(drawing.dropped, 0);
assert.equal(drawing.note, undefined);
const absent = { ...system.dependencies[0], target: { id: "absent", name: "Absent" } };
const incomplete = buildUmlLayout({ ...system, dependencies: [...system.dependencies, absent] });
assert.deepEqual(incomplete.lines, drawing.lines);
assert.equal(incomplete.dropped, 1);
assert.deepEqual(incomplete.graph.children, drawing.graph.children);

const components = buildUmlLayout(fixtureScope("components", "core"));
const contextNames = [...components.cards.values()].filter(card => card.context)
  .map(({ item }) => item.name);
assert.deepEqual(contextNames, ["assembly", "coverage", "inventory"]);
const internal = buildUmlLayout(fixtureScope("internal", "model"));
const frame = internal.graph.children.find(node => node.children);
assert.equal(internal.cards.get(frame.id).kind, "package");
assert.deepEqual(frame.children.map(({ id }) => internal.cards.get(id).item.name),
  ["assembly", "coverage", "inventory"]);
assert.deepEqual(internal.graph.children.filter(node => node !== frame).map(({ id }) =>
  internal.cards.get(id).item.name).sort(), ["contract", "facts"]);

const scope = fixtureScope("interface", "model");
const model = interfaceModel(scope);
const grouped = model.operations.map(({ name, consumers }) =>
  [name, consumers.map(d => d.source.name).sort()]);
assert.deepEqual(grouped, [
  ["assemble", ["orchestration"]], ["owner_of", ["eval", "publisher"]],
]);
const [usage, ...otherUses] = scope.dependencies;
const noOps = { ...usage, through: [] };
const unlisted = { ...otherUses[0], through: ["unpublished"] };
const wrongProvider = system.dependencies[0];
const changed = buildUmlLayout({
  ...scope, dependencies: [noOps, unlisted, wrongProvider, ...otherUses.slice(1)],
});
const api = [...changed.cards.values()].find(card => card.kind === "interface");
assert.equal(api.item.id, scope.provider.id);
assert.deepEqual(api.operations.map(({ name }) => name), ["assemble", "owner_of"]);
assert.ok(api.operations.every(operation =>
  !("type" in operation) && !("parameters" in operation)));
assert.equal(changed.lines.find(line => line.dependency === noOps).label,
  "no operation list published");
assert.equal(changed.lines.find(line => line.dependency === unlisted).label, "unpublished");
assert.equal(changed.lines.find(line => line.kind === "realization").target, api.id);
assert.equal(changed.lines.some(line => line.dependency === wrongProvider), false);
assert.equal(changed.note, undefined);
const nonTarget = buildUmlLayout({ ...scope, contracts: new Map() });
assert.equal(nonTarget.note, undefined);
const noPublicNames = interfaceModel({
  ...scope,
  provider: { ...scope.provider, public_names: undefined, public: ["not published as a name"] },
});
assert.deepEqual(noPublicNames.operations, []);
"""
    )


def test_design_labels_keep_clear_of_cards_and_other_labels() -> None:
    check_javascript(
        r"""
import assert from "node:assert/strict";
import {
  placeEdgeLabel, shiftRoute, routeHitsCard, routesShareSegment,
} from "./src/archkeel/cli/assets/design/uml-geometry.js";

const route = [[{ x: 0, y: 40 }, { x: 200, y: 40 }, { x: 200, y: 80 }, { x: 240, y: 80 }]];
const label = placeEdgeLabel("owner_of", route, []);
assert.equal(label.x + label.width / 2, 100);
assert.equal(label.y + label.height / 2, 40);
const other = placeEdgeLabel("owner_of", route, [label]);
assert.ok(other.x + other.width <= label.x || other.x >= label.x + label.width);
const full = { x: 0, y: 0, width: 250, height: 100 };
assert.equal(placeEdgeLabel("owner_of", route, [full]), undefined);
assert.equal(placeEdgeLabel("", route, []), undefined);
const vertical = placeEdgeLabel("read", [[{ x: 20, y: 20 }, { x: 20, y: 100 }]], []);
assert.equal(vertical.x + vertical.width / 2, 20);
assert.equal(vertical.y + vertical.height / 2, 60);
const shifted = shiftRoute(route, { x: 10, y: 20 }, { x: 20, y: 30 });
assert.deepEqual(shifted[0][0], { x: 10, y: 60 });
assert.deepEqual(shifted[0].at(-1), { x: 260, y: 110 });
assert.ok(shifted.every(section => section.every((point, index) =>
  index === 0 || point.x === section[index - 1].x || point.y === section[index - 1].y)));
assert.equal(routeHitsCard(shifted, { x: 22, y: 57, width: 6, height: 6 }), true);
assert.equal(routeHitsCard(shifted, { x: 0, y: 50, width: 10, height: 20 }), false);
assert.equal(routesShareSegment(route, [[{ x: 210, y: 80 }, { x: 250, y: 80 }]]), true);
assert.equal(routesShareSegment(route, [[{ x: 210, y: 81 }, { x: 250, y: 81 }]]), false);
assert.equal(routesShareSegment(route, [[{ x: 240, y: 80 }, { x: 250, y: 80 }]]), false);
"""
    )


def test_named_interface_draws_only_the_published_signature_and_types() -> None:
    check_javascript(
        r"""
import assert from "node:assert/strict";
import {
  buildInterfaceLayout, signatureLine,
} from "./src/archkeel/cli/assets/design/uml-layout.js";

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
  id: "evaluation", name: "Evaluation", providerId: evalItem.id, origin: "declared",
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
const derivedDefinition = { ...definition, origin: "derived" };
const derived = buildInterfaceLayout({ ...scope, interfaces: [derivedDefinition] });
assert.equal([...derived.cards.values()].find(card => card.kind === "classifier").operations[0],
  "+ evaluate()");
assert.equal([...derived.cards.values()].some(card => card.kind === "type"), false);
const secondCaller = { id: "component:second", name: "second" };
const secondConsumer = { componentId: secondCaller.id, basis: "calls", operationIds: [] };
const duplicates = [...definition.consumers, secondConsumer, secondConsumer];
const multiple = buildInterfaceLayout({ ...scope, context: [caller, secondCaller],
  interfaces: [{ ...definition, consumers: duplicates }] });
const joint = [...multiple.cards.values()].find(card => card.kind === "joint");
assert.equal(joint.sockets.length, 2);
assert.notEqual(joint.sockets[0].y, joint.sockets[1].y);
assert.equal(multiple.lines.filter(line => line.kind === "provided").length, 1);
"""
    )
