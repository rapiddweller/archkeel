import assert from "node:assert/strict";
import { test } from "node:test";
import { fixtureScope } from "../explorer_uml_scope.js";
import { buildUmlLayout, publicSurface } from "../../studio/src/uml/uml-layout.js";

test("test_design_layout_uses_published_records", () => {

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
  const model = publicSurface(scope);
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
  const api = [...changed.cards.values()].find(card => card.kind === "surface");
  assert.equal(api.item.id, scope.provider.id);
  assert.deepEqual(api.operations.map(({ name }) => name), ["assemble", "owner_of"]);
  assert.ok(api.operations.every(operation =>
    !("type" in operation) && !("parameters" in operation)));
  assert.equal(changed.lines.find(line => line.dependency === noOps).label,
    "no operation list published");
  assert.equal(changed.lines.find(line => line.dependency === unlisted).label, "unpublished");
  assert.equal(changed.lines.find(line => line.kind === "surface-link").target, api.id);
  // The public names are no interface: no classifier, no joint and no realization are drawn for them.
  assert.equal([...changed.cards.values()].some(card => card.kind === "classifier" || card.kind === "joint"), false);
  assert.equal(changed.lines.some(line => line.kind === "realization"), false);
  assert.equal(changed.lines.some(line => line.dependency === wrongProvider), false);
  assert.equal(changed.note, undefined);
  const nonTarget = buildUmlLayout({ ...scope, contracts: new Map() });
  assert.equal(nonTarget.note, undefined);
  const noPublicNames = publicSurface({
    ...scope,
    provider: { ...scope.provider, public_names: undefined, public: ["not published as a name"] },
  });
  assert.deepEqual(noPublicNames.operations, []);
});
