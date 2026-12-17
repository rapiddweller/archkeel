import { interfacesFromDocuments, type SkippedEntries } from "./declared-interfaces.js";
import type {
  ContractNodeView, DesignDependency, DesignInterface, DesignScope, InterfaceSet, ProjectedGrant, UmlView,
} from "../design-model/contracts.js";
import type { JsonValue, StudioEdge, StudioItem } from "../model/studio-model.js";

export interface PublishedScope {
  scope: DesignScope;
  dropped: number;
}

type JsonObject = { readonly [key: string]: JsonValue };

function isJsonObject(value: JsonValue | undefined): value is JsonObject {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function stringArray(value: JsonValue | undefined): string[] {
  return Array.isArray(value) ? value.filter((item): item is string => typeof item === "string") : [];
}

interface DeclaredGrant { component: string; rationale: string | null; through: string[]; constants: string[]; planned: boolean }

function readDeclaredGrants(node: JsonValue | null): DeclaredGrant[] {
  if (!isJsonObject(node) || !Array.isArray(node.requires)) return [];
  const grants: DeclaredGrant[] = [];
  for (const entry of node.requires) {
    if (!isJsonObject(entry) || typeof entry.component !== "string") continue;
    grants.push({
      component: entry.component,
      rationale: typeof entry.rationale === "string" && entry.rationale.trim() ? entry.rationale : null,
      through: stringArray(entry.through),
      constants: stringArray(entry.constants),
      planned: entry.lifecycle === "planned",
    });
  }
  return grants;
}

export function withDeclaredGrantConstants(
  dependencies: readonly DesignDependency[],
  contracts: ReadonlyMap<string, ContractNodeView>,
): DesignDependency[] {
  return dependencies.map(dependency => {
    const consumer = contracts.get(dependency.source.id)?.node;
    const provider = contracts.get(dependency.target.id)?.node;
    if (!consumer || !isJsonObject(provider) || typeof provider.id !== "string") return dependency;
    const grant = readDeclaredGrants(consumer).find(entry => entry.component === provider.id);
    return grant ? { ...dependency, ...(grant.constants.length ? { grantedConstants: grant.constants } : {}),
      ...(grant.planned ? { planned: true } : {}) } : dependency;
  });
}

// Build `requires` relations directly from authoritative v6 contract documents (used in Design mode on Verification).
export function relationsFromContracts(
  subjects: readonly StudioItem[],
  items: ReadonlyMap<string, StudioItem>,
  contracts: ReadonlyMap<string, ContractNodeView>,
): StudioEdge[] {
  const subjectIds = new Set(subjects.map(item => item.id));
  const byContractId = new Map<string, string>();
  for (const [componentId, view] of contracts) {
    if (isJsonObject(view.node) && typeof view.node.id === "string") {
      byContractId.set(view.node.id, componentId);
    }
  }
  const edges: StudioEdge[] = [];
  for (const [sourceId, view] of contracts) {
    for (const grant of readDeclaredGrants(view.node)) {
      const targetId = byContractId.get(grant.component) ?? `component:${grant.component}`;
      if (!subjectIds.has(sourceId) && !subjectIds.has(targetId)) continue;
      if (!items.has(sourceId) || !items.has(targetId)) continue;
      edges.push({
        id: `contract-requires:${sourceId}->${targetId}`,
        source: sourceId,
        target: targetId,
        kind: "requires",
        resolution: "declared",
        through: grant.through,
        type_bindings: [],
        ...(grant.rationale ? { rationale: grant.rationale } : {}),
      });
    }
  }
  return edges;
}

// Project real declared cross-container grants onto top-level System view strictly from v6 contract documents.
// Never invents edges: if no grant exists between descendants of two distinct containers, draws none.
export function projectSystemContainerDependencies(
  owner: StudioItem,
  members: readonly StudioItem[],
  items: ReadonlyMap<string, StudioItem>,
  contracts: ReadonlyMap<string, ContractNodeView>,
  existing: readonly DesignDependency[],
): DesignDependency[] {
  const memberById = new Map(members.map(item => [item.id, item]));
  const byContractId = new Map<string, string>();
  for (const [componentId, view] of contracts) {
    if (isJsonObject(view.node) && typeof view.node.id === "string") {
      byContractId.set(view.node.id, componentId);
    }
  }
  function topContainer(id: string): StudioItem | undefined {
    const seen = new Set<string>();
    let current = items.get(id);
    while (current && !seen.has(current.id)) {
      if (memberById.has(current.id)) return memberById.get(current.id);
      if (current.id === owner.id) return undefined;
      seen.add(current.id);
      current = current.parent ? items.get(current.parent) : undefined;
    }
    return undefined;
  }
  const directPairs = new Set(existing.map(dep => `${dep.source.id}\u0000${dep.target.id}`));
  const grouped = new Map<string, { source: StudioItem; target: StudioItem; grants: ProjectedGrant[] }>();
  for (const [sourceId, view] of contracts) {
    const sourceContainer = topContainer(sourceId);
    if (!sourceContainer) continue;
    const sourceItem = items.get(sourceId);
    for (const grant of readDeclaredGrants(view.node)) {
      const targetId = byContractId.get(grant.component) ?? `component:${grant.component}`;
      const targetContainer = topContainer(targetId);
      if (!targetContainer || sourceContainer.id === targetContainer.id) continue;
      const pairKey = `${sourceContainer.id}\u0000${targetContainer.id}`;
      if (directPairs.has(pairKey)) continue;
      const targetItem = items.get(targetId);
      const bucket = grouped.get(pairKey) ?? { source: sourceContainer, target: targetContainer, grants: [] };
      bucket.grants.push({
        sourceId,
        targetId,
        sourceName: sourceItem?.display_name ?? sourceItem?.name ?? sourceId,
        targetName: targetItem?.display_name ?? targetItem?.name ?? grant.component,
        through: grant.through,
        grantedConstants: grant.constants,
        typeBindings: [],
        rationale: grant.rationale,
        ...(grant.planned ? { planned: true } : {}),
      });
      grouped.set(pairKey, bucket);
    }
  }
  const projected: DesignDependency[] = [];
  for (const { source, target, grants } of grouped.values()) {
    const ops = [...new Set(grants.flatMap(entry => entry.through))];
    const rationale = grants.length === 1
      ? grants[0].rationale
      : `${grants.length} declared cross-container grants (${grants.map(g => `${g.sourceName} → ${g.targetName}`).join("; ")})`;
    const edge: DesignDependency["edge"] = {
      id: `projected-requires:${source.id}->${target.id}`,
      source: source.id,
      target: target.id,
      kind: "requires",
      resolution: "declared",
      through: ops,
      type_bindings: [],
      ...(rationale ? { rationale } : {}),
      drawn: true,
      origin: "declared",
      scope_class: "internal",
    };
    projected.push({
      edge,
      source,
      target,
      through: ops,
      typeBindings: [],
      projectedFrom: grants,
      rationale,
    });
  }
  return projected;
}

export function scopeFromPublished(
  view: UmlView, owner: StudioItem, members: readonly StudioItem[],
  items: ReadonlyMap<string, StudioItem>, relations: readonly StudioEdge[],
  contracts: ReadonlyMap<string, ContractNodeView>,
): PublishedScope {
  const drawn = new Map(members.map(item => [item.id, item]));
  drawn.set(owner.id, owner);
  const context = new Map<string, StudioItem>();
  const dependencies: DesignDependency[] = [];
  const seen = new Set<string>();
  let dropped = 0;
  const memberIds = new Set(members.map(item => item.id));
  function isDescendantOfMember(id: string): boolean {
    if (memberIds.has(id)) return false;
    const seen = new Set<string>();
    let current = items.get(id);
    while (current && !seen.has(current.id)) {
      seen.add(current.id);
      const parentId = current.parent ?? undefined;
      if (!parentId || parentId === owner.id) return false;
      if (memberIds.has(parentId)) return true;
      current = items.get(parentId);
    }
    return false;
  }
  for (const relation of relations) {
    if (relation.kind !== "requires" || typeof relation.binding === "object") {
      throw new Error("Expected a declared dependency on the Design board.");
    }
    if (seen.has(relation.id)) continue;
    seen.add(relation.id);
    const source = drawn.get(relation.source) ?? items.get(relation.source);
    const target = relation.target === null ? undefined : drawn.get(relation.target) ?? items.get(relation.target);
    if (!source || !target) {
      dropped++;
      continue;
    }
    // In System view, grants involving strict descendants of drawn top-level containers are projected
    // onto their owning containers by `projectSystemContainerDependencies` instead of floating as context cards.
    if (view === "system" && contracts.size > 0 && (isDescendantOfMember(source.id) || isDescendantOfMember(target.id))) {
      continue;
    }
    if (!drawn.has(source.id)) context.set(source.id, source);
    if (!drawn.has(target.id)) context.set(target.id, target);
    // The relations query preserves individual grants; the map can group them.
    const edge = {
      ...relation, binding: relation.binding, drawn: true, origin: "declared",
      scope_class: drawn.has(source.id) && drawn.has(target.id) ? "internal" : "boundary",
    } satisfies DesignDependency["edge"];
    // Consume P1's explicit semantic fields directly without heuristic re-derivation.
    const hasSplit = relation.granted_operations !== undefined || relation.type_bindings !== undefined;
    const grantedOperations = hasSplit ? (relation.granted_operations ?? []) : undefined;
    const typeBindings = relation.type_bindings ?? [];
    const through = relation.through ?? [];
    dependencies.push({
      edge, source, target, through,
      ...(grantedOperations !== undefined ? { grantedOperations } : {}),
      ...(typeBindings.length > 0 || hasSplit ? { typeBindings } : {}),
      rationale: relation.rationale ?? null,
    });
  }
  if (view === "system" && contracts.size > 0) {
    dependencies.push(...projectSystemContainerDependencies(owner, members, items, contracts, dependencies));
  }
  return {
    scope: { view, owner, members, context: [...context.values()], dependencies: withDeclaredGrantConstants(dependencies, contracts),
      provider: view === "interface" ? owner : null, contracts,
      interfaces: { state: "not-loaded" }, holds: [] },
    dropped,
  };
}

export function contractExport(
  contracts: ReadonlyMap<string, ContractNodeView>, components: readonly StudioItem[],
): string | null {
  if (!components.length) return null;
  const files = new Map<string, JsonValue>();
  for (const component of components) {
    const record = contracts.get(component.id);
    if (!record?.path || record.node === null || files.has(record.path)) return null;
    files.set(record.path, record.node);
  }
  const sorted = [...files].sort(([left], [right]) => left.localeCompare(right));
  return JSON.stringify(Object.fromEntries(sorted), null, 2) + "\n";
}

// Decides the state from published v6 contract documents only. A reason names what the records leave out,
// so an empty list is `empty` only when the records are complete.
function interfaceSetOf(
  items: readonly DesignInterface[], documents: SkippedEntries | null,
): InterfaceSet {
  if (documents === null) {
    return { state: "unknown", reason: "The artifact publishes no contract documents." };
  }
  if (documents.refused.length) {
    return {
      state: "partial",
      items,
      reason: `Marker-6 entries that the schema or the declared tree refused: ${documents.refused.join(", ")}.`,
    };
  }
  return items.length ? { state: "complete", items } : { state: "empty" };
}

// A new contract revision supplies a new immutable document map. Cache only the
// resolution of declarations and grants, never the choice of visible providers.
const resolvedInterfaces = new WeakMap<DesignScope["contracts"], InterfaceSet>();

export function interfacesForScope(
  scope: Pick<DesignScope, "owner" | "members" | "context" | "view" | "contracts">,
): InterfaceSet {
  const { contracts } = scope;
  let declarations = resolvedInterfaces.get(contracts);
  if (!declarations) {
    if (![...contracts.values()].some(view => view.node !== null)) return interfaceSetOf([], null);
    const { interfaces, skipped } = interfacesFromDocuments(contracts);
    declarations = interfaceSetOf(interfaces, skipped);
    resolvedInterfaces.set(contracts, declarations);
  }
  if (!("items" in declarations)) return declarations;
  const providers = new Set(scope.view === "interface" ? [scope.owner.id] :
    [scope.owner, ...scope.members, ...scope.context].map(item => item.id));
  const items = declarations.items.filter(entry => entry.providerId !== null && providers.has(entry.providerId));
  return items.length || declarations.state === "partial" ? { ...declarations, items } : { state: "empty" };
}
