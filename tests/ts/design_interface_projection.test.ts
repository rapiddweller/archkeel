import assert from "node:assert/strict";
import { test } from "node:test";
import published from "../design_interface_published.json";
import type { DeclaredEntity, DeclaredRelationship, DeclaredUml, MapEdge, RelationOrigin, StudioItem } from "../../studio/src/studio-model.js";
import type { DesignDependency, DesignInterface } from "../../studio/src/design/contracts.js";
import {
  interfacesFromPublished,
  type InterfaceProjection, type InterfaceProjectionInput,
} from "../../studio/src/design/declared-interface.js";

// The fixture is the real reply of `studio --target` on fixtures/archkeel-target: the `map` reply of the
// `core` scope and the `relations` replies of `eval` and `model`.

function openTargetOf(value: string): "map" | "source" {
  switch (value) {
    case "map": case "source": return value;
    default: throw new Error("unexpected open target " + value);
  }
}

const items: readonly StudioItem[] = published.map.items.map(raw => ({ ...raw, open_target: openTargetOf(raw.open_target) }));
const uml: DeclaredUml = published.map.declared_uml;

type ScopeClass = MapEdge["scope_class"];

function scopeClassOf(value: string): ScopeClass {
  switch (value) {
    case "internal": case "boundary": case "external": case "untargeted": return value;
    default: throw new Error("unexpected scope class " + value);
  }
}

function originOf(value: string): RelationOrigin {
  switch (value) {
    case "declared": case "observed_static": case "runtime_observed": case "unknown": return value;
    default: throw new Error("unexpected origin " + value);
  }
}

function item(name: string): StudioItem {
  const found = items.find(candidate => candidate.name === name);
  if (found === undefined) throw new Error("no published component " + name);
  return found;
}

// The map holds one edge for each declared `requires`, and an aggregate edge for the rollup of inner edges.
// An aggregate is no `requires` entry, so it is no dependency.
function publishedDependencies(): DesignDependency[] {
  const result: DesignDependency[] = [];
  for (const raw of published.map.edges) {
    const source = items.find(candidate => candidate.id === raw.source);
    const target = items.find(candidate => candidate.id === raw.target);
    if (raw.kind !== "requires" || raw.aggregate === true || source === undefined || target === undefined) continue;
    const edge: MapEdge = {
      id: raw.id, source: raw.source, target: raw.target, kind: raw.kind, resolution: raw.resolution,
      scope_class: scopeClassOf(raw.scope_class), origin: originOf(raw.origin), drawn: raw.drawn,
    };
    result.push({ edge, source, target, through: raw.through ?? [], rationale: raw.rationale ?? null });
  }
  return result;
}

function dependency(sourceName: string, targetName: string, through: readonly string[]): DesignDependency {
  const source = item(sourceName);
  const target = item(targetName);
  const edge: MapEdge = {
    id: `test:${sourceName}:${targetName}`, source: source.id, target: target.id, kind: "requires",
    resolution: "declared", scope_class: "internal", origin: "declared", drawn: true,
  };
  return { edge, source, target, through, rationale: null };
}

// The caller owns this lookup in the application. The test looks a component up by its name.
function resolveByName(contractId: string): StudioItem | null {
  return items.find(candidate => candidate.name === contractId) ?? null;
}

function project(overrides: Partial<InterfaceProjectionInput> = {}): InterfaceProjection {
  return interfacesFromPublished({
    uml, resolveComponent: resolveByName, dependencies: publishedDependencies(), ...overrides,
  });
}

function withUml(entities: DeclaredEntity[], relationships: DeclaredRelationship[]): DeclaredUml {
  return {
    ...uml,
    entities: [...(uml.entities ?? []), ...entities],
    relationships: [...(uml.relationships ?? []), ...relationships],
  };
}

function interfaceOf(projection: InterfaceProjection, id: string): DesignInterface {
  const found = projection.interfaces.find(candidate => candidate.id === id);
  if (found === undefined) throw new Error("no interface " + id);
  return found;
}

const evaluation = (projection: InterfaceProjection) => interfaceOf(projection, "evaluation");

test("the Evaluation interface carries provider, operation, signature and data types", () => {
  const evaluated = evaluation(project());
  assert.equal(evaluated.name, "Evaluation");
  assert.equal(evaluated.proposal, true);
  assert.equal(evaluated.providerId, "component:eval");
  assert.deepEqual(evaluated.operations, [{
    id: "evaluation-evaluate", name: "evaluate", visibility: "public",
    parameters: [{ name: "model", type: "&Model" }, { name: "hold", type: "Option<&Reason>" }],
    returns: "Vec<Outcome>",
  }]);
  assert.deepEqual(evaluated.dataTypes.map(type => [type.name, type.kind, type.referencedBy]), [
    ["Model", "class", ["evaluation-evaluate"]],
    ["Reason", "class", ["evaluation-evaluate"]],
    ["Outcome", "class", ["evaluation-evaluate"]],
  ]);
  assert.equal(evaluated.dataTypes[0]?.qualifiedName, "native.archkeel_model.model.Model");
});

test("a call is the basis of a consumer that the requires entry names too", () => {
  const consumers = evaluation(project()).consumers;
  const orchestration = consumers.filter(consumer => consumer.componentId === "component:orchestration");
  assert.deepEqual(orchestration, [
    { componentId: "component:orchestration", basis: "calls", operationIds: ["evaluation-evaluate"] },
  ]);
  assert.deepEqual(consumers.filter(consumer => consumer.componentId === "component:publisher"), [
    { componentId: "component:publisher", basis: "requires-through", operationIds: ["evaluation-evaluate"] },
  ]);
  assert.equal(consumers.length, 2);
});

test("a requires entry of another provider or with no matching name adds no consumer", () => {
  const extra = [
    dependency("store", "eval", ["no_such_operation"]),
    dependency("collect", "eval", []),
    dependency("collect", "model", ["owner_of"]),
  ];
  const consumers = evaluation(project({ dependencies: [...publishedDependencies(), ...extra] })).consumers;
  assert.deepEqual(consumers.map(consumer => consumer.componentId), ["component:orchestration", "component:publisher"]);
});

// Guarantee kept: a component with public names but no declared interface shows no interface. Its public names
// stay visible through the component (see design_inspector_checks.ts), never as a projected interface.
test("a provider with public names and consumers but no declared interface gets no interface", () => {
  const declaredProviders = new Set(project().interfaces.map(candidate => candidate.providerId));
  const dependencies = publishedDependencies();
  const plain = items.filter(candidate => (candidate.public_names ?? []).length > 0 &&
    dependencies.some(dependency => dependency.target.id === candidate.id) && !declaredProviders.has(candidate.id));
  // The fixture holds such components (model, collect, publisher, facts, store, contract).
  assert.ok(plain.length >= 6);
  for (const component of plain) {
    assert.ok(!project().interfaces.some(candidate => candidate.providerId === component.id), component.id);
  }
});

// Guarantee kept: an empty `through` list claims no operation. The consumer of such an edge is a requires edge
// with an empty list, and no interface carries it.
test("an empty through list claims no operation and no interface", () => {
  const empty = publishedDependencies().filter(dependency => dependency.through.length === 0);
  assert.ok(empty.length > 0);
  const ids = project().interfaces.flatMap(candidate => candidate.consumers.flatMap(consumer => consumer.operationIds));
  assert.ok(!ids.some(id => id.startsWith("derived-interface:")));
  assert.deepEqual(project().interfaces.map(candidate => candidate.id).sort(), ["evaluation"]);
});

// Guarantee kept: a through name that matches no operation never becomes an operation.
test("a through entry that names no operation is ignored by the declared interface", () => {
  const consumers = evaluation(project({
    dependencies: [...publishedDependencies(), dependency("store", "eval", ["no_such_operation"])],
  })).consumers;
  // The edge names no operation, so it adds neither an operation nor a consumer.
  assert.equal(consumers.some(consumer => consumer.componentId === "component:store"), false);
  assert.ok(evaluation(project()).operations.every(operation => operation.name !== "no_such_operation"));
});

// Guarantee kept: nothing is invented. Each interface of the projection is a declared UML interface.
test("the projection holds exactly the declared interfaces", () => {
  const declared = (uml.entities ?? []).filter(entity => entity.kind === "interface").map(entity => entity.id);
  const ids = project().interfaces.map(candidate => candidate.id);
  assert.deepEqual(ids.sort(), declared.sort());
  assert.equal(new Set(ids).size, ids.length);
});

test("a component that does not resolve is reported, not drawn", () => {
  const unresolvedCaller = project({ resolveComponent: id => (id === "orchestration" ? null : resolveByName(id)) });
  assert.deepEqual(unresolvedCaller.skipped.unresolvedComponents, ["orchestration"]);
  // The `calls` consumer is gone. The published `requires` entry does not use the UML lookup, so it stays.
  assert.deepEqual(evaluation(unresolvedCaller).consumers.map(consumer => [consumer.componentId, consumer.basis]), [
    ["component:orchestration", "requires-through"],
    ["component:publisher", "requires-through"],
  ]);
  assert.deepEqual(project().skipped.unresolvedComponents, []);
});

test("a provider that does not resolve gives a null provider and no requires consumer", () => {
  const without = project({
    resolveComponent: id => (id === "eval" ? null : resolveByName(id)),
  });
  assert.equal(evaluation(without).providerId, null);
  assert.deepEqual(evaluation(without).consumers.map(consumer => consumer.componentId), ["component:orchestration"]);
  assert.deepEqual(without.skipped.unresolvedComponents, ["eval"]);
});

test("a relationship of an unknown kind is ignored", () => {
  const unknown: DeclaredRelationship[] = [
    { id: "x1", kind: "implements", source_id: "orchestration", target_id: "evaluation-evaluate" },
    { id: "x2", kind: "owns", source_id: "model", target_id: "evaluation" },
    { id: "x3", kind: "extends", source_id: "evaluation-evaluate", target_id: "type-model" },
  ];
  assert.deepEqual(project({ uml: withUml([], unknown) }), project());
});

// Guarantee kept: without declared UML nothing is invented. There is no interface, and nothing is skipped.
test("no declared UML gives no interface", () => {
  for (const absent of [null, undefined, { schema_version: uml.schema_version }]) {
    const projection = project({ uml: absent });
    assert.deepEqual(projection.interfaces, []);
    assert.deepEqual(projection.skipped, { unresolvedComponents: [], unknownReferenceTargets: [] });
  }
});

test("an operation without signature has no parameter, no return type and no visibility", () => {
  const bare: DeclaredEntity = {
    id: "evaluation-describe", kind: "function", qualified_name: "native.archkeel_eval.Evaluation.describe",
    parent_id: "evaluation",
  };
  const operation = evaluation(project({ uml: withUml([bare], []) })).operations.find(candidate => candidate.id === bare.id);
  assert.deepEqual(operation, {
    id: "evaluation-describe", name: "describe", visibility: null, parameters: [], returns: null,
  });
});

test("an entity that is no operation of the interface is not an operation", () => {
  const other: DeclaredEntity = {
    id: "other-field", kind: "property", qualified_name: "native.archkeel_eval.Evaluation.field", parent_id: "evaluation",
  };
  const stray: DeclaredEntity = {
    id: "stray-method", kind: "method", qualified_name: "native.archkeel_eval.Other.stray", parent_id: "type-model",
  };
  const operations = evaluation(project({ uml: withUml([other, stray], []) })).operations;
  assert.deepEqual(operations.map(operation => operation.id), ["evaluation-evaluate"]);
});

test("a type that two operations reference appears once with both operations in published order", () => {
  const explain: DeclaredEntity = {
    id: "evaluation-explain", kind: "method", qualified_name: "native.archkeel_eval.Evaluation.explain",
    parent_id: "evaluation",
  };
  const relations: DeclaredRelationship[] = [
    { id: "r1", kind: "references", source_id: "evaluation-explain", target_id: "type-model" },
    { id: "r2", kind: "references", source_id: "evaluation-explain", target_id: "type-model" },
  ];
  const model = evaluation(project({ uml: withUml([explain], relations) })).dataTypes.filter(type => type.id === "type-model");
  assert.equal(model.length, 1);
  assert.deepEqual(model[0]?.referencedBy, ["evaluation-evaluate", "evaluation-explain"]);
});

test("a reference to a target that is no entity is reported and draws no type", () => {
  const ghost: DeclaredRelationship = {
    id: "r-ghost", kind: "references", source_id: "evaluation-evaluate", target_id: "type-ghost",
  };
  const projection = project({ uml: withUml([], [ghost, ghost]) });
  assert.deepEqual(projection.skipped.unknownReferenceTargets, ["type-ghost"]);
  assert.deepEqual(evaluation(projection).dataTypes.map(type => type.name), ["Model", "Reason", "Outcome"]);
});

test("an interface that the contract does not mark as planned is no proposal", () => {
  const entities = (uml.entities ?? []).map(entity => (entity.id === "evaluation" ? { ...entity, presence: undefined } : entity));
  assert.equal(evaluation(project({ uml: { ...uml, entities } })).proposal, false);
});

test("the published relations replies state the same through lists as the map", () => {
  // An aggregate edge shares no `through` with a relation of the same id: it rolls up inner edges.
  const throughOf = new Map(published.map.edges.filter(edge => edge.aggregate !== true).map(edge => [edge.id, edge.through]));
  let compared = 0;
  for (const reply of Object.values(published.relations)) {
    for (const relation of reply.items) {
      if (!throughOf.has(relation.id)) continue;
      assert.deepEqual(relation.through, throughOf.get(relation.id));
      compared += 1;
    }
  }
  assert.ok(compared >= 5);
});

test("the projection does not change its input", () => {
  const before = JSON.stringify(uml);
  project();
  assert.equal(JSON.stringify(uml), before);
});

// Guarantee kept: Studio builds no operation, no consumer and no type of its own. Each one traces to a published
// UML entity or a published component.
test("every interface, operation, consumer and type traces to a published record", () => {
  const entityIds = new Set((uml.entities ?? []).map(entity => entity.id));
  const componentIds = new Set(items.map(candidate => candidate.id));
  const projected = project().interfaces;
  assert.ok(projected.length > 0);
  for (const entry of projected) {
    assert.ok(entityIds.has(entry.id));
    for (const operation of entry.operations) assert.ok(entityIds.has(operation.id), operation.id);
    for (const type of entry.dataTypes) assert.ok(entityIds.has(type.id), type.id);
    for (const consumer of entry.consumers) assert.ok(componentIds.has(consumer.componentId), consumer.componentId);
    if (entry.providerId !== null) assert.ok(componentIds.has(entry.providerId));
  }
});

// Negative control of the same guarantee: a consumer that no published edge or call names is absent.
test("a consumer that no published edge or call names does not appear", () => {
  const lonely = project({ dependencies: [] }).interfaces.flatMap(entry => entry.consumers);
  assert.ok(lonely.every(consumer => consumer.basis === "calls"));
});
