import { useCallback, useEffect, useEffectEvent, useMemo, useRef, useState } from "react";
import type { ScopeExpansion } from "./contracts.js";
import type { ArtifactKind, MapResponse, StudioItem } from "../model/studio-model.js";
import { collectSubtreeIds, mergeCoverage, mergeExpandedScopes, pruneExpandedSubtree } from "./expand-scopes-merge.js";

export { collectSubtreeIds, mergeCoverage, mergeExpandedScopes, pruneExpandedSubtree };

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
