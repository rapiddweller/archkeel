import { interfacesFromDocuments, type V6Skipped } from "./declared-v6.js";
import type {
  ContractNodeView, DesignDependency, DesignInterface, DesignScope, InterfaceSet, JsonValue, UmlView,
} from "../design-model/contracts.js";
import type { ProjectionSkipped } from "./declared-interface.js";
import type { DeclaredUml, StudioEdge, StudioItem } from "../model/studio-model.js";

export interface PublishedScope {
  scope: DesignScope;
  dropped: number;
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
  for (const relation of relations) {
    if (seen.has(relation.id)) continue;
    seen.add(relation.id);
    const source = drawn.get(relation.source) ?? items.get(relation.source);
    const target = relation.target === null ? undefined : drawn.get(relation.target) ?? items.get(relation.target);
    if (!source || !target) {
      dropped++;
      continue;
    }
    if (!drawn.has(source.id)) context.set(source.id, source);
    if (!drawn.has(target.id)) context.set(target.id, target);
    // The relations query preserves individual grants; the map can group them.
    const edge = {
      ...relation, drawn: true, origin: "declared",
      scope_class: drawn.has(source.id) && drawn.has(target.id) ? "internal" : "boundary",
    } satisfies DesignDependency["edge"];
    dependencies.push({ edge, source, target, through: relation.through ?? [], rationale: relation.rationale ?? null });
  }
  return {
    scope: { view, owner, members, context: [...context.values()], dependencies,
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

interface ScopedInterfaces {
  interfaces: InterfaceSet;
  skipped: ProjectionSkipped;
}

// Decides the state from published v6 contract documents only. A reason names what the records leave out,
// so an empty list is `empty` only when the records are complete.
function interfaceSetOf(
  items: readonly DesignInterface[], documents: V6Skipped | null,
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

// The interfaces of one scope, projected solely from v6 contract documents.
// The Interface view keeps the interfaces of its provider only.
export function interfacesForScope(
  scope: DesignScope, _uml?: DeclaredUml | null | undefined, _components?: readonly StudioItem[],
): ScopedInterfaces {
  const drawn = new Map([scope.owner, ...scope.members, ...scope.context].map(item => [item.id, item]));
  const hasDocuments = [...scope.contracts.values()].some(view => view.node !== null);
  const v6 = interfacesFromDocuments(scope.contracts);
  const items = v6.interfaces.filter(entry => entry.providerId !== null &&
    (scope.view === "interface" ? entry.providerId === scope.owner.id : drawn.has(entry.providerId)));
  return {
    interfaces: interfaceSetOf(items, hasDocuments ? v6.skipped : null),
    skipped: { unresolvedComponents: [], unknownReferenceTargets: [] },
  };
}
