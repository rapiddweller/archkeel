import type { ContractNodeView, DesignDependency } from "../design-model/contracts.js";
import type { MapEdge, MapResponse, StudioEdge, StudioItem } from "../model/studio-model.js";
import type { ArchitectureTree, EdgeBundle, RelationshipContext, RelationshipSelection } from "./contracts.js";

export function knownItemsMap(
  tree: ArchitectureTree | null,
  response: MapResponse | null,
): ReadonlyMap<string, StudioItem> {
  const combined = new Map<string, StudioItem>(tree?.items ?? []);
  if (response) {
    for (const item of [...response.scope_chain, ...response.groups, ...response.stubs, ...response.items]) {
      combined.set(item.id, item);
    }
  }
  return combined;
}

function contractIdFromNode(contract: ContractNodeView | undefined): string | null {
  const body = contract?.node;
  if (typeof body !== "object" || body === null || Array.isArray(body)) return null;
  const record = body as { readonly id?: unknown };
  return typeof record.id === "string" && record.id.trim() ? record.id.trim() : null;
}

export function componentKeyOf(
  item: Pick<StudioItem, "id" | "name" | "kind"> | undefined,
  contracts?: ReadonlyMap<string, ContractNodeView>,
): string | null {
  if (!item) return null;
  const fromContract = contractIdFromNode(contracts?.get(item.id));
  if (fromContract) return fromContract;
  if (item.id.startsWith("component:")) return item.id.slice("component:".length);
  if (item.id.startsWith("part:")) return item.id.slice("part:".length);
  return item.name || item.id;
}

// Resolve owning component element ID and published contract key without matching by display name.
export function resolveComponentOwner(
  elementId: string | null,
  items: ReadonlyMap<string, StudioItem>,
  contracts?: ReadonlyMap<string, ContractNodeView>,
): { elementId: string | null; key: string | null } {
  if (!elementId) return { elementId: null, key: null };
  const seen = new Set<string>();
  let current = items.get(elementId);
  while (current && !seen.has(current.id)) {
    if (current.kind === "component" || current.kind === "part") {
      return { elementId: current.id, key: componentKeyOf(current, contracts) };
    }
    seen.add(current.id);
    current = current.parent ? items.get(current.parent) : undefined;
  }
  if (elementId.startsWith("component:")) {
    return { elementId, key: elementId.slice("component:".length) };
  }
  if (elementId.startsWith("part:")) {
    return { elementId, key: elementId.slice("part:".length) };
  }
  return { elementId: null, key: null };
}

function findComponentByKey(
  key: string,
  items: ReadonlyMap<string, StudioItem>,
  contracts?: ReadonlyMap<string, ContractNodeView>,
): StudioItem | null {
  if (!key) return null;
  const direct = items.get(`component:${key}`) ?? items.get(`part:${key}`);
  if (direct) return direct;
  for (const item of items.values()) {
    if ((item.kind === "component" || item.kind === "part") && componentKeyOf(item, contracts) === key) {
      return item;
    }
  }
  return null;
}

export function relationshipContextFromEdge(
  edge: Pick<StudioEdge, "id" | "source" | "target" | "kind" | "source_name" | "target_name">,
  items: ReadonlyMap<string, StudioItem>,
  contracts?: ReadonlyMap<string, ContractNodeView>,
  scopeId?: string | null,
): RelationshipContext {
  const srcOwner = resolveComponentOwner(edge.source, items, contracts);
  const dstOwner = resolveComponentOwner(edge.target, items, contracts);
  return {
    sourceId: edge.source,
    targetId: edge.target,
    sourceComponentId: srcOwner.elementId,
    targetComponentId: dstOwner.elementId,
    consumer: srcOwner.key ?? edge.source_name ?? "",
    provider: dstOwner.key ?? edge.target_name ?? "",
    relationId: edge.id,
    kind: edge.kind,
    scopeId: scopeId ?? null,
  };
}

export function relationshipContextFromBundle(
  bundle: EdgeBundle,
  items: ReadonlyMap<string, StudioItem>,
  contracts?: ReadonlyMap<string, ContractNodeView>,
  scopeId?: string | null,
): RelationshipContext {
  const srcOwner = resolveComponentOwner(bundle.source.id, items, contracts);
  const dstOwner = resolveComponentOwner(bundle.target.id, items, contracts);
  return {
    sourceId: bundle.source.id,
    targetId: bundle.target.id,
    sourceComponentId: srcOwner.elementId,
    targetComponentId: dstOwner.elementId,
    consumer: srcOwner.key ?? bundle.source.name,
    provider: dstOwner.key ?? bundle.target.name,
    relationId: bundle.relations[0]?.id ?? null,
    kind: bundle.relations[0]?.kind ?? null,
    scopeId: scopeId ?? null,
  };
}

export function relationshipContextFromPair(
  input: RelationshipSelection,
  items: ReadonlyMap<string, StudioItem>,
  contracts?: ReadonlyMap<string, ContractNodeView>,
  scopeId?: string | null,
): RelationshipContext {
  const consumer = input.finding ? input.finding.source_component ?? "" : input.consumer;
  const provider = input.finding ? input.finding.target_component ?? "" : input.provider;
  const sourceElementId = input.finding?.source_element;
  const targetElementId = input.finding?.target_element;
  const srcComp = (sourceElementId ? items.get(sourceElementId) : null) ?? findComponentByKey(consumer, items, contracts);
  const dstComp = (targetElementId ? items.get(targetElementId) : null) ?? findComponentByKey(provider, items, contracts);
  return {
    focus: input.finding ? input : undefined,
    sourceId: sourceElementId ?? srcComp?.id ?? (consumer ? `component:${consumer}` : ""),
    targetId: targetElementId ?? dstComp?.id ?? (provider ? `component:${provider}` : null),
    sourceComponentId: srcComp?.id ?? (consumer ? `component:${consumer}` : null),
    targetComponentId: dstComp?.id ?? (provider ? `component:${provider}` : null),
    consumer,
    provider,
    relationId: null,
    kind: null,
    scopeId: scopeId ?? null,
  };
}

// Strict directional matching (`source -> target` only, never reversed, never by display_name).
export function matchesRelationship(
  edge: Pick<MapEdge, "id" | "source" | "target" | "kind">,
  context: RelationshipContext,
  items: ReadonlyMap<string, StudioItem>,
  contracts?: ReadonlyMap<string, ContractNodeView>,
): boolean {
  if (edge.target === null && context.targetId === null) {
    return edge.source === context.sourceId;
  }
  if (edge.source === context.sourceId && edge.target === context.targetId) return true;
  const srcOwner = resolveComponentOwner(edge.source, items, contracts);
  const dstOwner = resolveComponentOwner(edge.target, items, contracts);
  if (
    context.sourceComponentId &&
    context.targetComponentId &&
    srcOwner.elementId === context.sourceComponentId &&
    dstOwner.elementId === context.targetComponentId
  ) {
    return true;
  }
  return (
    Boolean(context.consumer) &&
    Boolean(context.provider) &&
    srcOwner.key === context.consumer &&
    dstOwner.key === context.provider
  );
}

export function findMatchingDependency(
  dependencies: readonly DesignDependency[],
  context: RelationshipContext,
  items: ReadonlyMap<string, StudioItem>,
  contracts?: ReadonlyMap<string, ContractNodeView>,
): DesignDependency | null {
  return (
    dependencies.find(dep => matchesRelationship(dep.edge, context, items, contracts)) ?? null
  );
}

export function findMatchingMapEdge(
  edges: readonly MapEdge[],
  context: RelationshipContext,
  items: ReadonlyMap<string, StudioItem>,
  contracts?: ReadonlyMap<string, ContractNodeView>,
  kinds?: readonly string[],
): MapEdge | null {
  const pool = kinds && kinds.length > 0 ? edges.filter(edge => kinds.includes(edge.kind)) : edges;
  return (
    pool.find(edge => edge.id === context.relationId) ??
    pool.find(edge => matchesRelationship(edge, context, items, contracts)) ??
    null
  );
}

export function designTargetForMode(
  currentTarget: StudioItem,
  designTree: ArchitectureTree | null,
  fallbackRoot: StudioItem,
  currentScope: readonly StudioItem[] = [],
  selection: StudioItem | null = null,
): { target: StudioItem; view: "system" | "components"; select: StudioItem | null } {
  const selected = selection ? designTree?.items.get(selection.id) ?? null : null;
  for (const candidate of [currentTarget, ...currentScope.slice().reverse()]) {
    if (candidate.id === "system" || candidate.id === fallbackRoot.id) continue;
    const found = designTree?.items.get(candidate.id);
    if (!found) continue;
    if ((designTree?.children.get(found.id)?.length ?? 0) > 0) {
      return { target: found, view: "components", select: selected && selected.id !== found.id ? selected : null };
    }
    const parent = found.parent ? designTree?.items.get(found.parent) : undefined;
    if (parent && parent.id !== fallbackRoot.id && (designTree?.children.get(parent.id)?.length ?? 0) > 0) {
      return { target: parent, view: "components", select: found };
    }
    return { target: fallbackRoot, view: "system", select: found };
  }
  return { target: fallbackRoot, view: "system", select: selected };
}

export function exploreTargetForMode(
  currentTarget: StudioItem,
  exploreTree: ArchitectureTree | null,
  systemRoot: StudioItem,
  currentScope: readonly StudioItem[] = [],
): StudioItem {
  if (!exploreTree) return systemRoot;
  for (const candidate of [currentTarget, ...currentScope.slice().reverse()]) {
    if (candidate.id === exploreTree.root.id || candidate.id === systemRoot.id) return systemRoot;
    const found = exploreTree.items.get(candidate.id);
    if (found) return found;
  }
  return systemRoot;
}

export function exploreScopeForMode(
  nextTarget: StudioItem,
  exploreTree: ArchitectureTree | null,
  systemRoot: StudioItem,
): readonly StudioItem[] {
  const exploreRoot = exploreTree?.root ?? systemRoot;
  if (nextTarget.id === systemRoot.id) return [exploreRoot];
  return exploreTree?.items.has(nextTarget.id) ? exploreTree.chain(nextTarget.id) : [exploreRoot, nextTarget];
}
