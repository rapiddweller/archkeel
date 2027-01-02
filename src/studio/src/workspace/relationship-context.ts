import type { ContractNodeView, DesignDependency, DesignScope } from "../design-model/contracts.js";
import type { MapEdge, MapResponse, StudioEdge, StudioItem } from "../model/studio-model.js";
import type { ArchitectureTree, EdgeBundle, FacetId, RelationshipContext, RelationshipSelection } from "./contracts.js";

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
  return body && typeof body === "object" && "id" in body && typeof body.id === "string"
    ? body.id.trim() || null : null;
}

function ownerKey(id: string): string | null {
  if (id.startsWith("component:")) return id.slice("component:".length);
  if (id.startsWith("part:")) return id.slice("part:".length);
  return null;
}

export function componentKeyOf(
  item: Pick<StudioItem, "id" | "name" | "kind"> | undefined,
  contracts?: ReadonlyMap<string, ContractNodeView>,
): string | null {
  if (!item) return null;
  return contractIdFromNode(contracts?.get(item.id)) ?? ownerKey(item.id) ?? (item.name || item.id);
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
  const key = ownerKey(elementId);
  return { elementId: key === null ? null : elementId, key };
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
    provider: edge.target === null ? "" : (dstOwner.key ?? edge.target_name ?? ""),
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
  const focus = input.finding ? { snapshot: input.snapshot, finding: input.finding } : undefined;
  const hasPair = input.consumer !== undefined && input.provider !== undefined;
  const consumer = hasPair ? input.consumer : (focus?.finding.source_component ?? "");
  const provider = hasPair ? input.provider : (focus?.finding.target_component ?? "");
  // Keep finding element IDs only for matching endpoints so a step hop never pairs the wrong element.
  const sourceElementId =
    focus && (!hasPair || consumer === focus.finding.source_component)
      ? focus.finding.source_element
      : undefined;
  const targetElementId =
    focus && (!hasPair || provider === focus.finding.target_component)
      ? focus.finding.target_element
      : undefined;
  const srcComp = (sourceElementId ? items.get(sourceElementId) : null) ?? findComponentByKey(consumer, items, contracts);
  const dstComp = (targetElementId ? items.get(targetElementId) : null) ?? findComponentByKey(provider, items, contracts);
  return {
    focus,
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

// Reconcile Explore selection only on an actual workspace facet transition (or when no explicit
// edge/bundle is selected yet), so Whiteboard-local kind overrides are preserved.
export function reconcileFacetSelection(
  edges: readonly MapEdge[],
  context: RelationshipContext,
  edge: MapEdge | null,
  bundle: EdgeBundle | null,
  items: ReadonlyMap<string, StudioItem>,
  contracts: ReadonlyMap<string, ContractNodeView> | undefined,
  kinds: readonly string[],
  facetChanged = true,
): { edge: MapEdge | null; bundle: EdgeBundle | null; context: RelationshipContext } {
  if (!facetChanged && (edge !== null || bundle !== null)) {
    return { edge, bundle, context };
  }
  if (kinds.length === 0) {
    if (bundle) return { edge: null, bundle: null, context };
    if (edge && context.relationId && edge.id === context.relationId) return { edge, bundle: null, context };
    return { edge: null, bundle: null, context };
  }
  if (bundle && bundle.relations.some(rel => kinds.includes(rel.kind))) {
    return { edge, bundle, context };
  }
  const nextEdge = findMatchingMapEdge(edges, context, items, contracts, kinds);
  const nextContext = nextEdge && (nextEdge.id !== context.relationId || nextEdge.kind !== context.kind)
    ? { ...context, relationId: nextEdge.id, kind: nextEdge.kind }
    : context;
  return { edge: nextEdge, bundle: null, context: nextContext };
}

export function reconcileWorkspaceRelationship(input: {
  mode: "design" | "explore";
  activeFacet: FacetId;
  facetChanged: boolean;
  facets: readonly { readonly id: FacetId; readonly kinds: readonly string[] }[];
  response: MapResponse | null;
  designScope: DesignScope | null;
  designLoading: boolean;
  relationshipContext: RelationshipContext;
  edge: MapEdge | null;
  bundle: EdgeBundle | null;
  items: ReadonlyMap<string, StudioItem>;
}): { edge: MapEdge | null; bundle: EdgeBundle | null; relationshipContext: RelationshipContext } | null {
  const { mode, activeFacet, facetChanged, facets, response, designScope, designLoading, relationshipContext, edge, bundle, items } = input;
  if (mode === "design" && designScope && !designLoading) {
    const dep = findMatchingDependency(designScope.dependencies, relationshipContext, items, designScope.contracts);
    return dep && edge?.id !== dep.edge.id ? { edge: dep.edge, bundle: null, relationshipContext } : null;
  }
  if (mode === "explore" && response) {
    const kinds = facets.find(entry => entry.id === activeFacet)?.kinds ?? [];
    const next = reconcileFacetSelection(
      response.edges, relationshipContext, edge, bundle, items, designScope?.contracts, kinds, facetChanged,
    );
    if (next.edge !== edge || next.bundle !== bundle || next.context !== relationshipContext) {
      return { edge: next.edge, bundle: next.bundle, relationshipContext: next.context };
    }
  }
  return null;
}

function hasComponentChildren(tree: ArchitectureTree | null, item: StudioItem): boolean {
  if (!tree) return false;
  if ((tree.children.get(item.id)?.length ?? 0) > 0) return true;
  // On a lazy tree (Explore -> Design with contractFailed), do not classify an unloaded parent as a leaf.
  return tree.loadedParents !== undefined && !tree.loadedParents.has(item.id) && item.has_children !== false;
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
    if (hasComponentChildren(designTree, found)) {
      return { target: found, view: "components", select: selected && selected.id !== found.id ? selected : null };
    }
    const parent = found.parent ? designTree?.items.get(found.parent) : undefined;
    if (parent && parent.id !== fallbackRoot.id && hasComponentChildren(designTree, parent)) {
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

/** Return the Explore target synchronously when no lazy lookup is needed, else null. */
export function exploreModeTargetSync(
  tree: ArchitectureTree | null,
  currentTarget: StudioItem,
  currentScope: readonly StudioItem[],
  systemRoot: StudioItem,
): StudioItem | null {
  if (!tree || tree.loadedParents === undefined || currentTarget.id === systemRoot.id ||
      currentTarget.id === tree.root.id || tree.items.has(currentTarget.id)) {
    return exploreTargetForMode(currentTarget, tree, systemRoot, currentScope);
  }
  return null;
}

/** Resolve a Design -> Explore target across lazy trees without bouncing loaded-but-unexpanded depth >= 3 components. */
export async function resolveExploreModeTarget(
  currentTarget: StudioItem,
  exploreTree: ArchitectureTree | null,
  systemRoot: StudioItem,
  currentScope: readonly StudioItem[],
  snapshotId: string | null,
  lookup: (id: string, snapshot?: string | null) => Promise<StudioItem | undefined>,
): Promise<StudioItem> {
  if (!exploreTree || exploreTree.loadedParents === undefined) {
    return exploreTargetForMode(currentTarget, exploreTree, systemRoot, currentScope);
  }
  for (const candidate of [currentTarget, ...currentScope.slice().reverse()]) {
    if (candidate.id === exploreTree.root.id || candidate.id === systemRoot.id) return systemRoot;
    const loaded = exploreTree.items.get(candidate.id);
    if (loaded) return loaded;
    if (candidate.is_planned === true) continue;
    try {
      const found = await lookup(candidate.id, snapshotId);
      if (found) return found;
    } catch {
      return exploreTargetForMode(currentTarget, exploreTree, systemRoot, currentScope);
    }
  }
  return systemRoot;
}
