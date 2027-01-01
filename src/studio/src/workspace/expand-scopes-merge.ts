import type { MapEdge, MapResponse, StudioCoverage } from "../model/studio-model.js";

function mergeUniqueStrings(
  a: readonly string[] | null | undefined,
  b: readonly string[] | null | undefined,
): string[] | null | undefined {
  if (!a?.length && !b?.length) {
    if (a) return [...a];
    if (b) return [...b];
    return a ?? b;
  }
  const seen = new Set<string>();
  const result: string[] = [];
  for (const list of [a, b]) {
    if (!list) continue;
    for (const entry of list) {
      if (!seen.has(entry)) {
        seen.add(entry);
        result.push(entry);
      }
    }
  }
  return result;
}

/** Merge base and child coverage conservatively so an incomplete or unknown child never appears complete. */
export function mergeCoverage(
  base: StudioCoverage | null,
  child: StudioCoverage | null,
): StudioCoverage | null {
  if (!base && !child) return null;
  const complete =
    base?.complete === false || child?.complete === false
      ? false
      : base?.complete === true && child?.complete === true
        ? true
        : null;
  const truncated =
    base?.truncated === true || child?.truncated === true
      ? true
      : base?.truncated === false && child?.truncated === false
        ? false
        : null;
  const callCoveragePartial =
    base?.call_coverage_partial === true || child?.call_coverage_partial === true
      ? true
      : base?.call_coverage_partial ?? child?.call_coverage_partial;
  const observedOnly =
    base?.observed_only === true || child?.observed_only === true
      ? true
      : base?.observed_only ?? child?.observed_only;
  const gaps = mergeUniqueStrings(base?.gaps, child?.gaps);
  const limitations = mergeUniqueStrings(base?.call_coverage_limitations, child?.call_coverage_limitations);
  const source = base ?? child!;
  return {
    ...source,
    complete,
    truncated,
    ...(callCoveragePartial !== undefined ? { call_coverage_partial: callCoveragePartial } : {}),
    ...(observedOnly !== undefined ? { observed_only: observedOnly } : {}),
    ...(gaps !== undefined ? { gaps } : {}),
    ...(limitations ? { call_coverage_limitations: limitations } : {}),
  };
}

/** Return the set of `collapsedId` and any expanded descendants hosted under it. */
export function collectSubtreeIds(
  collapsedId: string,
  expandedIds: readonly string[],
  loaded: ReadonlyMap<string, MapResponse>,
): Set<string> {
  const removed = new Set<string>([collapsedId]);
  const queue = [collapsedId];
  while (queue.length > 0) {
    const current = queue.shift()!;
    const child = loaded.get(current);
    if (!child) continue;
    for (const entry of [...child.items, ...child.groups]) {
      if (!removed.has(entry.id)) {
        removed.add(entry.id);
        queue.push(entry.id);
      }
    }
  }
  for (const id of expandedIds) {
    if (removed.has(id)) continue;
    const cached = loaded.get(id);
    if (cached?.scope_chain.some(ancestor => removed.has(ancestor.id))) {
      removed.add(id);
    }
  }
  return removed;
}

/** Remove `collapsedId` and all expanded descendants under it so re-expanding the parent starts clean. */
export function pruneExpandedSubtree(
  expandedIds: readonly string[],
  collapsedId: string,
  loaded: ReadonlyMap<string, MapResponse>,
): string[] {
  const removed = collectSubtreeIds(collapsedId, expandedIds, loaded);
  return expandedIds.filter(id => !removed.has(id));
}

function edgeWeight(edge: MapEdge): number {
  return edge.count ?? 1;
}

function edgeProjectionKey(edge: MapEdge): string {
  return JSON.stringify([edge.id, edge.source, edge.target, edge.kind, edge.resolution, edge.origin]);
}

function edgeBoundaryKey(dir: "out" | "in", other: string, kind: MapEdge["kind"], resolution: string): string {
  return JSON.stringify([dir, other, kind, resolution]);
}

function edgeDirKindKey(dir: "out" | "in", kind: MapEdge["kind"], resolution: string): string {
  return JSON.stringify([dir, kind, resolution]);
}

// Reconcile parent-level rolled-up projections against the finer projections published by an expanded child scope.
function reconcileChildEdges(
  edges: readonly MapEdge[],
  hostId: string,
  child: MapResponse,
  visibleNodes: ReadonlySet<string>,
  priorStubIds: ReadonlySet<string>,
): { edges: MapEdge[]; referencedEndpoints: Set<string> } {
  const childInterior = new Set<string>([hostId, ...child.items.map(i => i.id), ...child.groups.map(g => g.id)]);
  const childComplete = child.scope_complete && child.scope_truncated !== true;
  const childInternal: MapEdge[] = [];
  const childUntargeted: MapEdge[] = [];
  const childResolvedBoundary = new Map<string, MapEdge[]>();
  const childUnresolvedBoundary: { edge: MapEdge; dir: "out" | "in" }[] = [];
  for (const edge of child.edges) {
    const srcIn = childInterior.has(edge.source);
    const dstIn = edge.target !== null && childInterior.has(edge.target);
    if (srcIn && dstIn) {
      childInternal.push(edge);
    } else if (edge.target === null || edge.scope_class === "external" || edge.scope_class === "untargeted") {
      childUntargeted.push(edge);
    } else if (srcIn !== dstIn && edge.target !== null) {
      const dir: "out" | "in" = srcIn ? "out" : "in";
      const other = srcIn ? edge.target : edge.source;
      if (visibleNodes.has(other) || priorStubIds.has(other)) {
        const key = edgeBoundaryKey(dir, other, edge.kind, edge.resolution);
        const list = childResolvedBoundary.get(key) ?? [];
        list.push(edge);
        childResolvedBoundary.set(key, list);
      } else {
        childUnresolvedBoundary.push({ edge, dir });
      }
    } else {
      childInternal.push(edge);
    }
  }
  const dropped = new Set<number>();
  const added: MapEdge[] = [];
  const internalIds = new Set(childInternal.flatMap(e => (e.relation_id ? [e.id, e.relation_id] : [e.id])));
  const untargetedIds = new Set(childUntargeted.flatMap(e => (e.relation_id ? [e.id, e.relation_id] : [e.id])));
  const existingBoundary = new Map<string, { indices: number[]; weight: number }>();
  const existingSiblingDirKinds = new Set<string>();
  const existingIds = new Set<string>();
  for (let idx = 0; idx < edges.length; idx++) {
    const existing = edges[idx];
    existingIds.add(existing.id);
    if (existing.relation_id) existingIds.add(existing.relation_id);
    if (existing.source === hostId && existing.target === hostId) {
      if (childComplete || internalIds.has(existing.id) || (existing.relation_id != null && internalIds.has(existing.relation_id))) {
        dropped.add(idx);
      }
      continue;
    }
    if (existing.source === hostId && (existing.target === null || existing.scope_class === "external" || existing.scope_class === "untargeted")) {
      if (childComplete || untargetedIds.has(existing.id) || (existing.relation_id != null && untargetedIds.has(existing.relation_id))) {
        dropped.add(idx);
      }
      continue;
    }
    if (existing.target !== null && (existing.source === hostId) !== (existing.target === hostId)) {
      const dir: "out" | "in" = existing.source === hostId ? "out" : "in";
      const other = dir === "out" ? existing.target : existing.source;
      const key = edgeBoundaryKey(dir, other, existing.kind, existing.resolution);
      const entry = existingBoundary.get(key) ?? { indices: [], weight: 0 };
      entry.indices.push(idx);
      entry.weight += edgeWeight(existing);
      existingBoundary.set(key, entry);
      if (visibleNodes.has(other)) existingSiblingDirKinds.add(edgeDirKindKey(dir, existing.kind, existing.resolution));
    }
  }
  added.push(...childInternal, ...childUntargeted);
  for (const [key, group] of childResolvedBoundary) {
    const prior = existingBoundary.get(key);
    if (!prior) {
      added.push(...group);
      continue;
    }
    const childWeight = group.reduce((sum, edge) => sum + edgeWeight(edge), 0);
    const refinesEndpoint = group.some(edge => edge.source !== hostId && edge.target !== hostId);
    const priorDrawn = prior.indices.some(idx => edges[idx].drawn);
    const childDrawn = group.some(edge => edge.drawn);
    if (childComplete && childWeight === prior.weight && refinesEndpoint && (!priorDrawn || childDrawn)) {
      for (const idx of prior.indices) dropped.add(idx);
      added.push(...group);
    }
  }
  for (const { edge, dir } of childUnresolvedBoundary) {
    const shadowedBySibling = existingSiblingDirKinds.has(edgeDirKindKey(dir, edge.kind, edge.resolution))
      || existingIds.has(edge.id)
      || (edge.relation_id != null && existingIds.has(edge.relation_id));
    if (!shadowedBySibling) added.push(edge);
  }
  const nextEdges = edges.filter((_, idx) => !dropped.has(idx));
  const seen = new Set(nextEdges.map(edgeProjectionKey));
  const referencedEndpoints = new Set<string>();
  for (const edge of added) {
    const key = edgeProjectionKey(edge);
    if (seen.has(key)) continue;
    seen.add(key);
    nextEdges.push(edge);
    referencedEndpoints.add(edge.source);
    if (edge.target) referencedEndpoints.add(edge.target);
  }
  return { edges: nextEdges, referencedEndpoints };
}

export function mergeExpandedScopes(
  base: MapResponse,
  expandedIds: readonly string[],
  loaded: ReadonlyMap<string, MapResponse>,
): MapResponse {
  if (!expandedIds.length) return base;
  const groups = [...base.groups];
  const groupIds = new Set(groups.map(group => group.id));
  const itemMap = new Map(base.items.map(item => [item.id, item]));
  const stubCandidates = new Map(base.stubs.map(stub => [stub.id, stub]));
  let edges: MapEdge[] = [...base.edges];
  let scopeComplete = base.scope_complete;
  let scopeTruncated = base.scope_truncated === true;
  let coverage = base.coverage;
  let mergedAny = false;

  const mergeChild = (id: string, child: MapResponse) => {
    const host = itemMap.get(id);
    if (!host && !groupIds.has(id)) return false;
    const priorStubIds = new Set(stubCandidates.keys());
    if (host) {
      itemMap.delete(id);
      groups.push(host);
      groupIds.add(id);
    }
    const parentFor = (candidate: string | null | undefined) =>
      candidate && (groupIds.has(candidate) || candidate === id) ? candidate : id;
    for (const subGroup of child.groups) {
      if (groupIds.has(subGroup.id)) continue;
      itemMap.delete(subGroup.id);
      groups.push({ ...subGroup, parent: parentFor(subGroup.parent) });
      groupIds.add(subGroup.id);
    }
    for (const item of child.items) {
      if (!groupIds.has(item.id) && !itemMap.has(item.id)) {
        itemMap.set(item.id, { ...item, parent: parentFor(item.parent) });
      }
    }
    const visibleNodes = new Set<string>([...groupIds, ...itemMap.keys()]);
    const reconciled = reconcileChildEdges(edges, id, child, visibleNodes, priorStubIds);
    edges = reconciled.edges;
    for (const stub of child.stubs) {
      if (reconciled.referencedEndpoints.has(stub.id) && !stubCandidates.has(stub.id)) {
        stubCandidates.set(stub.id, stub);
      }
    }
    scopeComplete = scopeComplete && child.scope_complete;
    scopeTruncated = scopeTruncated || child.scope_truncated === true;
    coverage = mergeCoverage(coverage, child.coverage);
    return true;
  };

  // Fixed-point merge so out-of-order async restores still attach child scopes once their parent arrives.
  const pending = new Set(expandedIds);
  let progressed = true;
  while (progressed && pending.size > 0) {
    progressed = false;
    for (const id of [...pending]) {
      const child = loaded.get(id);
      if (child && child.snapshot === base.snapshot && mergeChild(id, child)) {
        pending.delete(id);
        mergedAny = true;
        progressed = true;
      }
    }
  }
  if (!mergedAny) return base;
  const finalStubs = [...stubCandidates.values()].filter(stub => !groupIds.has(stub.id) && !itemMap.has(stub.id));
  return {
    ...base,
    groups,
    items: [...itemMap.values()],
    stubs: finalStubs,
    edges,
    scope_complete: scopeComplete,
    scope_truncated: scopeTruncated,
    coverage,
  };
}
