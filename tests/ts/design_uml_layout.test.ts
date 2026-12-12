import assert from "node:assert/strict";
import { test } from "node:test";
import { fixtureScope } from "../explorer_uml_scope.js";
import { buildUmlLayout, connectionsOf, dependencyLabel, ownerCoordinates, publicSurface } from "../../src/studio/src/uml/uml-layout.js";
import { UML_CARD_METRICS, classifierSize, conciseSummary, dataTypeSize } from "../../src/studio/src/uml/uml-geometry.js";
import { moduleLabels } from "../../src/studio/src/whiteboard/card-details.js";

test("Design groups only direct members with a layer in their contract document", () => {
  const scope = fixtureScope("components", "core");
  const [a, b, ...rest] = scope.members;
  const contracts = new Map([
    [a.id, { path: "a", node: { id: a.id, layer: "foundation" } }],
    [b.id, { path: "b", node: { id: b.id, layer: "foundation" } }],
    [scope.context[0].id, { path: "external", node: { layer: "foundation" } }],
  ]);
  const model = { ...scope, contracts, members: [a, b, ...rest.map(item => ({ ...item, layer: "unverified" }))] };
  const drawing = buildUmlLayout(model);
  const frames = [...drawing.cards.values()].filter(card => card.kind === "layer");
  assert.deepEqual(frames.map(card => card.name), ["foundation"]);
  const frame = drawing.graph.children.find(node => node.id === frames[0].id);
  assert.deepEqual(frame.children.map(node => drawing.cards.get(node.id).item.id), [a.id, b.id]);
  assert.deepEqual(drawing.lines, buildUmlLayout({ ...model, contracts: new Map() }).lines);
  const nested = buildUmlLayout({ ...model, view: "internal" });
  const owner = nested.graph.children.find(node => nested.cards.get(node.id).kind === "package");
  assert.ok(owner.children.some(node => node.id === frame.id));
  assert.ok(nested.graph.children.some(node => nested.cards.get(node.id).context));
});

test("saved component coordinates remain relative to the owner across a new layer frame", () => {
  const cards = new Map([["layer-id", { id: "layer-id", name: "domain", kind: "layer" }]]);
  const nodes = [
    { id: "layer-id", parentId: "package-id", position: { x: 120, y: 80 }, width: 280, height: 190 },
    { id: "member", parentId: "layer-id", position: { x: 18, y: 40 }, width: 224, height: 96 },
  ];
  const [original, inside] = ownerCoordinates(nodes, cards, new Map());
  assert.deepEqual(original, nodes[0]);
  assert.equal(inside.parentId, "package-id");
  assert.deepEqual(inside.position, { x: 138, y: 120 });
  const saved = new Map([["member", { x: 450, y: 240 }]]);
  const [frame, child] = ownerCoordinates(nodes, cards, saved);
  assert.deepEqual(child, inside);
  assert.ok(frame.position.x < 450 && frame.position.x + frame.width >= 450 + child.width);
  assert.ok(frame.position.y < 240 && frame.position.y + frame.height >= 240 + child.height);
  assert.deepEqual(ownerCoordinates(nodes, cards, new Map())[0], original);
});

test("the enclosing package grows at all four saved-position boundaries", () => {
  const id = "package-id";
  const cards = new Map([[id, { kind: "package" }], ["layer", { kind: "layer" }]]);
  const nodes = [
    { id, position: { x: 200, y: 120 }, width: 430, height: 190 },
    { id: "layer", parentId: id, position: { x: 30, y: 50 }, width: 270, height: 135 },
    { id: "child", parentId: "layer", position: { x: 18, y: 40 }, width: 210, height: 80 },
  ];
  for (const x of [0, 220]) for (const y of [0, 110]) {
    const [owner, frame, child] = ownerCoordinates(nodes, cards, new Map([["child", { x, y }]]));
    const offset = child.ownerOffset;
    assert.ok(frame.position.x >= 0 && frame.position.y >= 0);
    assert.ok(owner.width >= frame.position.x + frame.width && owner.height >= frame.position.y + frame.height);
    assert.ok(frame.position.y + 40 <= y - offset.y);
    assert.equal(owner.position.x + x - offset.x, 200 + x);
    assert.equal(owner.position.y + y - offset.y, 120 + y);
  }
});

test("a component focus preserves each touching grant and counts a self edge once", () => {
  const lines = [["a", "b"], ["b", "a"], ["a", "a"], ["a", "b"], ["b", "c"]]
    .map(([source, target], id) => ({ id, source, target }));
  assert.deepEqual(connectionsOf(lines, "a"), lines.slice(0, 4));
  assert.deepEqual(connectionsOf(lines, "absent"), []);
});

test("test_design_layout_uses_published_records", () => {

  const system = fixtureScope("system", "system");
  const drawing = buildUmlLayout(system);
  assert.equal(drawing.graph.layoutOptions["elk.edgeRouting"], "ORTHOGONAL");
  assert.deepEqual([...drawing.cards.values()].map(({ item }) => item.name).sort(),
    ["core", "report-explorer", "shell", "studio"]);
  assert.deepEqual(drawing.lines.map(({ label }) => label).sort(),
    ["2 ops", "http", "published_frame"]);
  assert.deepEqual(drawing.lines[0].dependency.through, system.dependencies[0].through);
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

test("compact edge labels, shared card metrics, concise summaries, and scope-relative module labels", () => {
  assert.equal(dependencyLabel([], "dependency"), "");
  assert.equal(dependencyLabel([], "usage"), "no operation list published");
  assert.equal(dependencyLabel(["http"], "dependency"), "http");
  assert.equal(dependencyLabel(["public.sha256_hex"], "dependency"), "1 op");
  assert.equal(dependencyLabel(["a", "b", "c"], "dependency"), "3 ops");
  // Type bindings are never counted as operations.
  assert.equal(dependencyLabel([], "dependency", ["OrderId"]), "1 type");
  assert.equal(dependencyLabel([], "dependency", ["Envelope", "Status", "Record"]), "3 types");
  assert.equal(
    dependencyLabel(["public.sha256_hex", "public.stable_id"], "dependency", ["Envelope", "Status", "Record"]),
    "2 ops · 3 types",
  );

  const ops = Array.from({ length: 16 }, (_, i) => `+ operation_${i} · signature not declared`);
  const box = classifierSize(ops);
  const expectedHeight = UML_CARD_METRICS.border
    + UML_CARD_METRICS.classifierHeadHeight
    + UML_CARD_METRICS.classifierSigPadY * 2
    + ops.length * UML_CARD_METRICS.classifierSigRowHeight
    + (ops.length - 1) * UML_CARD_METRICS.classifierSigGap
    + 8;
  assert.equal(box.height, expectedHeight);
  assert.ok(box.width >= UML_CARD_METRICS.classifierMinWidth);
  assert.ok(box.width <= UML_CARD_METRICS.classifierMaxWidth);
  const withNote = classifierSize(ops, UML_CARD_METRICS.classifierMinWidth, true);
  assert.equal(withNote.height, expectedHeight + UML_CARD_METRICS.classifierSigGap + UML_CARD_METRICS.classifierNoteHeight);
  assert.ok(dataTypeSize("shop.Order", ["id: text", "total: integer"]).height >= 100);

  assert.equal(
    conciseSummary("Hold the Rust workspace of the core process: the collectors, the model, the evaluator, the report publication and the core."),
    "Hold the Rust workspace of the core process.",
  );
  assert.equal(conciseSummary("Use the api."), "Use the api.");
  assert.equal(conciseSummary("First sentence. Second sentence."), "First sentence.");

  const workspaceModules = [
    { id: "1", name: "studio.studio.src.workspace.contracts.ts", kind: "module" },
    { id: "2", name: "studio.studio.src.workspace.design-data.ts", kind: "module" },
    { id: "3", name: "studio.studio.src.workspace.architecture-tree.ts", kind: "module" },
  ];
  assert.deepEqual([...moduleLabels(workspaceModules)], [
    ["1", "contracts.ts"],
    ["2", "design-data.ts"],
    ["3", "architecture-tree.ts"],
  ]);
  const colliding = [
    { id: "a", name: "studio.studio.src.alpha.very.deep.nested.path.index.ts", kind: "module" },
    { id: "b", name: "studio.studio.src.beta.very.deep.nested.path.index.ts", kind: "module" },
  ];
  const disambiguated = [...moduleLabels(colliding).values()];
  assert.equal(new Set(disambiguated).size, 2);
});
