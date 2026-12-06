import type { DeclaredEntity, DeclaredRelationship, DeclaredUml, StudioItem } from "../studio-model.js";
import type {
  DesignConsumer, DesignDataType, DesignDependency, DesignInterface, DesignOperation, DesignParameter,
} from "./contracts.js";

// Pure projection of the published declared UML, the published components and the published `requires`
// edges into the typed interface model. It adds no operation, type or consumer that the input lacks.

export interface InterfaceProjectionInput {
  /** `MapResponse.declared_uml`. */
  uml: DeclaredUml | null | undefined;
  /**
   * Maps the raw contract id of a UML relationship (for example `eval`) to the published component item.
   * The caller owns this lookup: the id convention belongs to the Shared Query.
   */
  resolveComponent(contractId: string): StudioItem | null;
  /** The published components. Only they can provide a derived interface. */
  components: readonly StudioItem[];
  /** The published `requires` edges with their `through` list. */
  dependencies: readonly DesignDependency[];
}

// What the projection left out. The caller shows a note when a list is not empty.
export interface ProjectionSkipped {
  /** Raw contract ids that `resolveComponent` could not map. Each id appears once. */
  unresolvedComponents: readonly string[];
  /** Targets of a `references` relationship that are no UML entity. Each id appears once. */
  unknownReferenceTargets: readonly string[];
}

export interface InterfaceProjection {
  interfaces: readonly DesignInterface[];
  skipped: ProjectionSkipped;
}

export type DerivedInterfaceId = `derived-interface:${string}`;

// The one place that builds the id of a derived interface from its provider id.
export function derivedInterfaceId(providerId: string): DerivedInterfaceId {
  return `derived-interface:${providerId}`;
}

type RelationKind = "publishes" | "calls" | "references";

interface Skips {
  components: Set<string>;
  references: Set<string>;
}

interface DeclaredContext {
  entities: readonly DeclaredEntity[];
  byId: ReadonlyMap<string, DeclaredEntity>;
  relationships: readonly DeclaredRelationship[];
  input: InterfaceProjectionInput;
  skips: Skips;
}

// Display text only: the last dot-separated segment of a qualified name. A `requires` entry names
// operations as text, so an operation also matches a `through` entry by this name.
function shortName(qualifiedName: string): string {
  return qualifiedName.slice(qualifiedName.lastIndexOf(".") + 1);
}

function isOperation(entity: DeclaredEntity): boolean {
  return entity.kind === "method" || entity.kind === "function";
}

function relationsOfKind(context: DeclaredContext, kind: RelationKind): DeclaredRelationship[] {
  return context.relationships.filter(relationship => relationship.kind === kind);
}

function resolve(context: DeclaredContext, contractId: string): StudioItem | null {
  const item = context.input.resolveComponent(contractId);
  if (item === null) context.skips.components.add(contractId);
  return item;
}

function parameterOf(parameter: { name: string; annotation?: string | null }): DesignParameter {
  return { name: parameter.name, type: parameter.annotation ?? null };
}

function operationOf(entity: DeclaredEntity): DesignOperation {
  return {
    id: entity.id,
    name: shortName(entity.qualified_name),
    visibility: entity.visibility?.kind ?? null,
    parameters: (entity.signature?.parameters ?? []).map(parameterOf),
    returns: entity.signature?.returns ?? null,
  };
}

function providerOf(interfaceId: string, context: DeclaredContext): StudioItem | null {
  const publisher = relationsOfKind(context, "publishes").find(relationship => relationship.target_id === interfaceId);
  return publisher === undefined ? null : resolve(context, publisher.source_id);
}

function dataTypesOf(operationIds: ReadonlySet<string>, context: DeclaredContext): DesignDataType[] {
  const referencedBy = new Map<string, string[]>();
  for (const relationship of relationsOfKind(context, "references")) {
    const target = relationship.target_id;
    if (!operationIds.has(relationship.source_id) || target === undefined || target === null) continue;
    if (!context.byId.has(target)) {
      context.skips.references.add(target);
      continue;
    }
    const operations = referencedBy.get(target) ?? [];
    if (!operations.includes(relationship.source_id)) operations.push(relationship.source_id);
    referencedBy.set(target, operations);
  }
  const dataTypes: DesignDataType[] = [];
  for (const [id, operations] of referencedBy) {
    const entity = context.byId.get(id);
    if (entity === undefined) continue;
    dataTypes.push({
      id, name: shortName(entity.qualified_name), kind: entity.kind,
      qualifiedName: entity.qualified_name, referencedBy: operations,
    });
  }
  return dataTypes;
}

function callConsumers(operationIds: ReadonlySet<string>, context: DeclaredContext): DesignConsumer[] {
  const calledBy = new Map<string, string[]>();
  for (const relationship of relationsOfKind(context, "calls")) {
    const target = relationship.target_id;
    if (target === undefined || target === null || !operationIds.has(target)) continue;
    const caller = resolve(context, relationship.source_id);
    if (caller === null) continue;
    const operations = calledBy.get(caller.id) ?? [];
    if (!operations.includes(target)) operations.push(target);
    calledBy.set(caller.id, operations);
  }
  return [...calledBy].map(([componentId, operationIds]) => ({ componentId, basis: "calls", operationIds }));
}

// One consumer for each source of a `requires` edge into the provider. An operation counts when the
// `through` list of any of the edges of that source names it. A name that matches no operation is ignored.
function throughConsumers(
  operations: readonly DesignOperation[], providerId: string, dependencies: readonly DesignDependency[],
): DesignConsumer[] {
  const named = new Map<string, Set<string>>();
  for (const dependency of dependencies) {
    if (dependency.target.id !== providerId) continue;
    const names = named.get(dependency.source.id) ?? new Set<string>();
    for (const name of dependency.through) names.add(name);
    named.set(dependency.source.id, names);
  }
  return [...named].map(([componentId, names]) => ({
    componentId, basis: "requires-through",
    operationIds: operations.filter(operation => names.has(operation.name)).map(operation => operation.id),
  }));
}

function declaredInterface(entity: DeclaredEntity, context: DeclaredContext): DesignInterface {
  const operations = context.entities
    .filter(candidate => candidate.parent_id === entity.id && isOperation(candidate)).map(operationOf);
  const operationIds = new Set(operations.map(operation => operation.id));
  const provider = providerOf(entity.id, context);
  const calls = callConsumers(operationIds, context);
  const viaRequires = provider === null ? [] : throughConsumers(operations, provider.id, context.input.dependencies)
    .filter(consumer => consumer.operationIds.length > 0)
    .filter(consumer => !calls.some(call => call.componentId === consumer.componentId));
  return {
    id: entity.id,
    name: shortName(entity.qualified_name),
    origin: "declared",
    providerId: provider === null ? null : provider.id,
    consumers: [...calls, ...viaRequires],
    operations,
    dataTypes: dataTypesOf(operationIds, context),
    proposal: entity.presence === "planned",
  };
}

function declaredInterfaces(input: InterfaceProjectionInput, skips: Skips): DesignInterface[] {
  const entities = input.uml?.entities ?? [];
  const byId = new Map<string, DeclaredEntity>();
  for (const entity of entities) byId.set(entity.id, entity);
  const context: DeclaredContext = { entities, byId, relationships: input.uml?.relationships ?? [], input, skips };
  return entities.filter(entity => entity.kind === "interface").map(entity => declaredInterface(entity, context));
}

// Only a provider that has a consumer gets a derived interface: the Interface view needs it for nothing else.
function derivedInterface(provider: StudioItem, dependencies: readonly DesignDependency[]): DesignInterface | null {
  const names = provider.public_names ?? [];
  if (names.length === 0 || !dependencies.some(dependency => dependency.target.id === provider.id)) return null;
  const id = derivedInterfaceId(provider.id);
  // `through` names the published identity of a public name, so the identity is the operation name.
  const operations: DesignOperation[] = names.map(name => ({
    id: `${id}/${name.identity}`, name: name.identity, visibility: null, parameters: [], returns: null,
  }));
  return {
    id,
    name: `${provider.display_name ?? provider.name} API`,
    origin: "derived",
    providerId: provider.id,
    consumers: throughConsumers(operations, provider.id, dependencies),
    operations,
    dataTypes: [],
    proposal: false,
  };
}

export function interfacesFromPublished(input: InterfaceProjectionInput): InterfaceProjection {
  const skips: Skips = { components: new Set(), references: new Set() };
  const declared = declaredInterfaces(input, skips);
  const declaredProviders = new Set(declared.map(declaredOne => declaredOne.providerId));
  const derived: DesignInterface[] = [];
  for (const component of input.components) {
    if (declaredProviders.has(component.id)) continue;
    const projected = derivedInterface(component, input.dependencies);
    if (projected !== null) derived.push(projected);
  }
  return {
    interfaces: [...declared, ...derived],
    skipped: { unresolvedComponents: [...skips.components], unknownReferenceTargets: [...skips.references] },
  };
}
