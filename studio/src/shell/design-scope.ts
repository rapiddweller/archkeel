import type { ContractNodeView, DesignDependency, DesignScope, JsonValue, UmlView } from "../design/contracts.js";
import { interfacesFromPublished, type ProjectionSkipped } from "../design/declared-interface.js";
import type { DeclaredUml, StudioEdge, StudioItem } from "../studio-model.js";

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
      provider: view === "interface" ? owner : null, contracts },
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

// A UML relationship names a component by the id of its contract node. The published node says that id,
// so the lookup reads the node and never the shape of the component item id.
function isJsonObject(value: JsonValue | null): value is { readonly [key: string]: JsonValue } {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function contractIdOf(node: JsonValue | null): string | null {
  const id = isJsonObject(node) ? node.id : null;
  return typeof id === "string" ? id : null;
}

export interface ScopedInterfaces {
  interfaces: NonNullable<DesignScope["interfaces"]>;
  skipped: ProjectionSkipped;
}

// The interfaces of one scope. `components` are all published components: a declared call can name one
// that the scope does not draw. The Interface view keeps the interfaces of its provider only.
export function interfacesForScope(
  scope: DesignScope, uml: DeclaredUml | null | undefined, components: readonly StudioItem[],
): ScopedInterfaces {
  const byContractId = new Map<string, StudioItem>();
  for (const component of components) {
    const id = contractIdOf(scope.contracts.get(component.id)?.node ?? null);
    if (id !== null) byContractId.set(id, component);
  }
  const drawn = new Map([scope.owner, ...scope.members, ...scope.context].map(item => [item.id, item]));
  const projection = interfacesFromPublished({
    uml,
    resolveComponent: contractId => byContractId.get(contractId) ?? null,
    components: [...drawn.values()].filter(item => item.kind === "component"),
    dependencies: scope.dependencies,
  });
  const interfaces = projection.interfaces.filter(entry => entry.providerId !== null &&
    (scope.view === "interface" ? entry.providerId === scope.owner.id : drawn.has(entry.providerId)));
  return { interfaces, skipped: projection.skipped };
}
