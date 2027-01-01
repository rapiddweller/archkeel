import { useCallback, useEffect, useEffectEvent, useMemo, useRef, useState } from "react";
import type { ScopeExpansion } from "./contracts.js";
import type { ArtifactKind, MapEdge, MapResponse, StudioCoverage, StudioItem } from "../model/studio-model.js";

interface ScopeExpandRecord {
  scopeKey: string;
  expanded: string[];
  loading: string[];
  errors: Record<string, string>;
  version: number;
}

const EMPTY_RECORD = (scopeKey: string): ScopeExpandRecord => ({
  scopeKey,
  expanded: [],
  loading: [],
  errors: {},
  version: 0,
});

function withoutErrors(errors: Record<string, string>, removed: ReadonlySet<string>): Record<string, string> {
  let changed = false;
  const next: Record<string, string> = {};
  for (const [key, value] of Object.entries(errors)) {
    if (removed.has(key)) changed = true;
    else next[key] = value;
  }
  return changed ? next : errors;
}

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
  const edges: MapEdge[] = [...base.edges];
  const edgeIds = new Set(edges.map(edge => edge.id));
  let scopeComplete = base.scope_complete;
  let scopeTruncated = base.scope_truncated === true;
  let coverage = base.coverage;
  let mergedAny = false;

  const mergeChild = (id: string, child: MapResponse) => {
    const host = itemMap.get(id);
    if (!host && !groupIds.has(id)) return false;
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
    for (const stub of child.stubs) {
      if (!stubCandidates.has(stub.id)) stubCandidates.set(stub.id, stub);
    }
    for (const edge of child.edges) {
      if (!edgeIds.has(edge.id)) {
        edges.push(edge);
        edgeIds.add(edge.id);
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

type LoadScopeFn = (
  current: StudioItem,
  active: () => boolean,
  discovery?: boolean,
  hideTests?: boolean,
) => Promise<MapResponse | null>;

function fallbackItemForId(id: string): StudioItem {
  const kind = id.startsWith("part:") ? "part" : id.startsWith("directory:") ? "directory" : "component";
  return { id, name: id, kind };
}

export function useExpandedScopes(
  page: MapResponse | null,
  kind: ArtifactKind,
  hideTests: boolean,
  loadScope: LoadScopeFn,
): { merged: MapResponse | null; expansion: ScopeExpansion } {
  const snapshot = page?.snapshot ?? "";
  const scopeKey = page ? `${page.snapshot}:${page.parent}:${hideTests}` : "";
  const cacheRef = useRef<Map<string, MapResponse>>(new Map());
  const activeLoadsRef = useRef<Set<string>>(new Set());
  const knownItemsRef = useRef<Map<string, StudioItem>>(new Map());
  const snapshotRef = useRef(snapshot);
  const [state, setState] = useState<ScopeExpandRecord>(() => EMPTY_RECORD(""));
  const fallback = useMemo(() => EMPTY_RECORD(scopeKey), [scopeKey]);
  const current = state.scopeKey === scopeKey ? state : fallback;

  // Clear cached child scopes on snapshot change so memory does not grow across rescans.
  useEffect(() => {
    if (snapshotRef.current !== snapshot) {
      snapshotRef.current = snapshot;
      cacheRef.current.clear();
      activeLoadsRef.current.clear();
      knownItemsRef.current.clear();
    }
  }, [snapshot]);

  // Reset active expansion state when navigating to a different scope while keeping cache warm.
  useEffect(() => {
    setState(prev => (prev.scopeKey === scopeKey ? prev : EMPTY_RECORD(scopeKey)));
  }, [scopeKey]);

  useEffect(() => {
    if (!page) return;
    for (const item of [...page.items, ...page.groups]) {
      knownItemsRef.current.set(item.id, item);
    }
  }, [page]);

  const update = useCallback((key: string, fn: (base: ScopeExpandRecord) => ScopeExpandRecord) => {
    setState(prev => fn(prev.scopeKey === key ? prev : EMPTY_RECORD(key)));
  }, []);

  const loadChild = useEffectEvent((item: StudioItem, activeKey: string, snap: string) => {
    const cacheKey = `${snap}:${hideTests}:${item.id}`;
    knownItemsRef.current.set(item.id, item);
    if (cacheRef.current.has(cacheKey)) {
      update(activeKey, base => ({
        ...base,
        errors: withoutErrors(base.errors, new Set([item.id])),
        expanded: base.expanded.includes(item.id) ? base.expanded : [...base.expanded, item.id],
        loading: base.loading.filter(id => id !== item.id),
        version: base.version + 1,
      }));
      return;
    }
    if (activeLoadsRef.current.has(cacheKey)) return;
    activeLoadsRef.current.add(cacheKey);
    update(activeKey, base => ({
      ...base,
      errors: withoutErrors(base.errors, new Set([item.id])),
      expanded: base.expanded.includes(item.id) ? base.expanded : [...base.expanded, item.id],
      loading: base.loading.includes(item.id) ? base.loading : [...base.loading, item.id],
    }));
    void loadScope(item, () => snapshotRef.current === snap, kind === "discovery", hideTests).then(
      child => {
        activeLoadsRef.current.delete(cacheKey);
        if (!child || child.snapshot !== snap) {
          // Never leave Expand stuck in Loading on a snapshot mismatch or aborted load.
          const msg = "The snapshot changed while loading child items. Rescan or reload to expand.";
          setState(prev => (prev.scopeKey === activeKey ? {
            ...prev,
            expanded: prev.expanded.filter(id => id !== item.id),
            loading: prev.loading.filter(id => id !== item.id),
            errors: snapshotRef.current === snap ? { ...prev.errors, [item.id]: msg } : prev.errors,
            version: prev.version + 1,
          } : prev));
          return;
        }
        cacheRef.current.set(cacheKey, child);
        for (const entry of [...child.items, ...child.groups]) {
          knownItemsRef.current.set(entry.id, entry);
        }
        setState(prev => (prev.scopeKey === activeKey ? {
          ...prev,
          loading: prev.loading.filter(id => id !== item.id),
          version: prev.version + 1,
        } : prev));
      },
      error => {
        activeLoadsRef.current.delete(cacheKey);
        const msg = error instanceof Error ? error.message : "Could not load child items.";
        setState(prev => (prev.scopeKey === activeKey ? {
          ...prev,
          expanded: prev.expanded.filter(id => id !== item.id),
          loading: prev.loading.filter(id => id !== item.id),
          errors: { ...prev.errors, [item.id]: msg },
          version: prev.version + 1,
        } : prev));
      },
    );
  });

  const expand = useEffectEvent((item: StudioItem) => {
    if (!page) return;
    loadChild(item, scopeKey, page.snapshot);
  });

  const collapse = useEffectEvent((id: string) => {
    if (!page) return;
    const prefix = `${page.snapshot}:${hideTests}:`;
    const loadedForCollapse = new Map<string, MapResponse>();
    for (const [key, value] of cacheRef.current.entries()) {
      if (key.startsWith(prefix)) loadedForCollapse.set(key.slice(prefix.length), value);
    }
    update(scopeKey, base => {
      const removed = collectSubtreeIds(id, base.expanded, loadedForCollapse);
      return {
        ...base,
        expanded: base.expanded.filter(entry => !removed.has(entry)),
        loading: base.loading.filter(entry => !removed.has(entry)),
        errors: withoutErrors(base.errors, removed),
        version: base.version + 1,
      };
    });
  });

  const collapseAll = useEffectEvent(() => {
    if (!page) return;
    setState(EMPTY_RECORD(scopeKey));
  });

  const restore = useEffectEvent((ids: readonly string[]) => {
    if (!page) return;
    const prefix = `${page.snapshot}:${hideTests}:`;
    const uniqueIds = [...new Set(ids)];
    const missing = uniqueIds.filter(id => !cacheRef.current.has(prefix + id));
    update(scopeKey, base => ({
      ...base,
      expanded: uniqueIds,
      loading: missing.filter(id => activeLoadsRef.current.has(prefix + id)),
      errors: {},
      version: base.version + 1,
    }));
    for (const id of missing) {
      const item =
        knownItemsRef.current.get(id)
        ?? page.items.find(entry => entry.id === id)
        ?? page.groups.find(entry => entry.id === id)
        ?? fallbackItemForId(id);
      loadChild(item, scopeKey, page.snapshot);
    }
  });

  const merged = useMemo(() => {
    if (!page || !current.expanded.length) return page;
    const loaded = new Map<string, MapResponse>();
    const prefix = `${page.snapshot}:${hideTests}:`;
    for (const id of current.expanded) {
      const cached = cacheRef.current.get(prefix + id);
      if (cached) loaded.set(id, cached);
    }
    return loaded.size ? mergeExpandedScopes(page, current.expanded, loaded) : page;
  }, [page, hideTests, current.expanded, current.version]);

  const expansion = useMemo<ScopeExpansion>(() => ({
    expanded: current.expanded,
    loading: current.loading,
    errors: current.errors,
    expand,
    collapse,
    collapseAll,
    restore,
  }), [current.expanded, current.loading, current.errors]);

  return { merged, expansion };
}
