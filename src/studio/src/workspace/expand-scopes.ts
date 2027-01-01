import { useEffect, useEffectEvent, useMemo, useRef, useState } from "react";
import type { ScopeExpansion } from "./contracts.js";
import type { ArtifactKind, MapResponse, StudioItem } from "../model/studio-model.js";

/** Return `collapsedId` and every descendant id reachable from it in the active map layout. */
export function collectSubtreeIds(
  collapsedId: string,
  page: Pick<MapResponse, "items" | "groups"> | null,
): Set<string> {
  const removed = new Set<string>([collapsedId]);
  if (!page) return removed;
  const childrenByParent = new Map<string, string[]>();
  for (const entry of [...page.groups, ...page.items]) {
    for (const parent of [entry.parent, entry.layer_group]) {
      if (!parent) continue;
      const list = childrenByParent.get(parent) ?? [];
      list.push(entry.id);
      childrenByParent.set(parent, list);
    }
  }
  const queue = [collapsedId];
  while (queue.length > 0) {
    const current = queue.shift()!;
    for (const childId of childrenByParent.get(current) ?? []) {
      if (!removed.has(childId)) {
        removed.add(childId);
        queue.push(childId);
      }
    }
  }
  return removed;
}

/** Remove `collapsedId` and all expanded descendants under it so re-expanding starts clean. */
export function pruneExpandedSubtree(
  expandedIds: readonly string[],
  collapsedId: string,
  page: Pick<MapResponse, "items" | "groups"> | null,
): string[] {
  const removed = collectSubtreeIds(collapsedId, page);
  return expandedIds.filter(id => !removed.has(id));
}

export type LoadExpandedScopeFn = (
  current: StudioItem,
  active: () => boolean,
  discovery?: boolean,
  hideTests?: boolean,
  expanded?: readonly string[],
  viewOverride?: MapResponse["view"],
) => Promise<MapResponse | null>;

export interface ScopeExpandRecord {
  scopeKey: string;
  expanded: string[];
  loading: string[];
  errors: Record<string, string>;
  response: MapResponse | null;
}

const EMPTY_RECORD = (scopeKey: string): ScopeExpandRecord => ({
  scopeKey,
  expanded: [],
  loading: [],
  errors: {},
  response: null,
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

function ownerItemFor(page: MapResponse): StudioItem {
  const found = page.scope_chain.find(entry => entry.id === page.parent);
  if (found) return found;
  const kind = page.parent === "system"
    ? "system"
    : page.parent.startsWith("part:")
      ? "part"
      : page.parent.startsWith('["directory",')
        ? "directory"
        : "component";
  return { id: page.parent, name: page.parent, kind };
}

function cacheKeyFor(page: MapResponse, hideTests: boolean, ids: readonly string[]): string {
  return `${page.snapshot}:${page.parent}:${page.view}:${hideTests}:${ids.join("\0")}`;
}

export interface ExpansionController {
  getState(): ScopeExpandRecord;
  syncScope(page: MapResponse | null, kind: ArtifactKind, hideTests: boolean, files?: boolean): void;
  expand(item: StudioItem): void;
  collapse(id: string): void;
  collapseAll(): void;
  restore(ids: readonly string[]): void;
}

/**
 * Own the lazy expanded-scope request lifecycle against authoritative server projections.
 * Every mutation advances a monotonic token so superseded in-flight requests cannot overwrite
 * newer expansion intent (including Expand -> Collapse all -> Expand while in-flight).
 */
export function createExpansionController(
  loadScope: LoadExpandedScopeFn,
  onChange: (state: ScopeExpandRecord) => void,
): ExpansionController {
  let page: MapResponse | null = null;
  let kind: ArtifactKind = "verification";
  let hideTests = false;
  let snapshot = "";
  let scopeKey = "";
  let state: ScopeExpandRecord = EMPTY_RECORD("");
  let committed: string[] = [];
  let token = 0;
  const cache = new Map<string, MapResponse>();

  function emit(next: ScopeExpandRecord) {
    state = next;
    onChange(next);
  }

  function requestProjection(nextExpanded: readonly string[], loadingIds: string[], errorTargets: string[]) {
    if (!page) return;
    const activePage = page;
    const activeKey = scopeKey;
    const snap = activePage.snapshot;
    const unique = [...new Set(nextExpanded)];
    token += 1;
    const reqToken = token;

    if (!unique.length) {
      committed = [];
      emit(EMPTY_RECORD(activeKey));
      return;
    }

    const cached = cache.get(cacheKeyFor(activePage, hideTests, unique));
    if (cached) {
      committed = unique;
      emit({
        scopeKey: activeKey,
        expanded: unique,
        loading: [],
        errors: withoutErrors(state.errors, new Set(unique)),
        response: cached,
      });
      return;
    }

    emit({
      ...state,
      scopeKey: activeKey,
      expanded: unique,
      loading: loadingIds,
      errors: withoutErrors(state.errors, new Set(loadingIds)),
    });

    const owner = ownerItemFor(activePage);
    void loadScope(
      owner,
      () => snapshot === snap && token === reqToken,
      kind === "discovery",
      hideTests,
      unique,
      activePage.view,
    ).then(
      result => {
        if (token !== reqToken || scopeKey !== activeKey) return;
        if (!result || result.snapshot !== snap) {
          // Never leave Expand stuck in Loading on a snapshot mismatch or aborted load.
          const msg = "The snapshot changed while loading child items. Rescan or reload to expand.";
          const nextErrors = snapshot === snap ? { ...state.errors } : state.errors;
          if (snapshot === snap) {
            for (const id of errorTargets) nextErrors[id] = msg;
          }
          emit({ ...state, expanded: [...committed], loading: [], errors: nextErrors });
          return;
        }
        cache.set(cacheKeyFor(activePage, hideTests, unique), result);
        committed = unique;
        emit({
          scopeKey: activeKey,
          expanded: unique,
          loading: [],
          errors: withoutErrors(state.errors, new Set(unique)),
          response: result,
        });
      },
      error => {
        if (token !== reqToken || scopeKey !== activeKey) return;
        const msg = error instanceof Error ? error.message : "Could not load child items.";
        const nextErrors = { ...state.errors };
        for (const id of errorTargets) nextErrors[id] = msg;
        emit({ ...state, expanded: [...committed], loading: [], errors: nextErrors });
      },
    );
  }

  return {
    getState: () => state,
    syncScope(nextPage, nextKind, nextHideTests, nextFiles = false) {
      const nextSnap = nextPage?.snapshot ?? "";
      const nextKey = nextPage
        ? `${nextPage.snapshot}:${nextPage.parent}:${nextPage.view}:${nextHideTests}:${nextFiles}`
        : "";
      if (nextSnap !== snapshot) {
        snapshot = nextSnap;
        cache.clear();
      }
      page = nextPage;
      kind = nextKind;
      hideTests = nextHideTests;
      if (nextKey !== scopeKey) {
        scopeKey = nextKey;
        token += 1;
        committed = [];
        emit(EMPTY_RECORD(nextKey));
      }
    },
    expand(item) {
      if (!page) return;
      if (state.expanded.includes(item.id) && !state.errors[item.id]) return;
      const nextExpanded = state.expanded.includes(item.id) ? state.expanded : [...state.expanded, item.id];
      const committedSet = new Set(committed);
      const pending = nextExpanded.filter(id => !committedSet.has(id));
      requestProjection(nextExpanded, pending.length ? pending : [item.id], [item.id]);
    },
    collapse(id) {
      if (!page) return;
      const activePage = state.response ?? page;
      const nextExpanded = pruneExpandedSubtree(state.expanded, id, activePage);
      requestProjection(nextExpanded, nextExpanded.length ? [id] : [], [id]);
    },
    collapseAll() {
      if (!page) return;
      requestProjection([], [], []);
    },
    restore(ids) {
      if (!page) return;
      const unique = [...new Set(ids)];
      requestProjection(unique, unique, unique);
    },
  };
}

export function useExpandedScopes(
  page: MapResponse | null,
  kind: ArtifactKind,
  hideTests: boolean,
  loadScope: LoadExpandedScopeFn,
  files = false,
): { merged: MapResponse | null; expansion: ScopeExpansion } {
  const scopeKey = page
    ? `${page.snapshot}:${page.parent}:${page.view}:${hideTests}:${files}`
    : "";
  const [state, setState] = useState<ScopeExpandRecord>(() => EMPTY_RECORD(scopeKey));
  const loadRef = useRef(loadScope);
  loadRef.current = loadScope;
  const controllerRef = useRef<ExpansionController | null>(null);
  if (!controllerRef.current) {
    controllerRef.current = createExpansionController(
      (...args) => loadRef.current(...args),
      next => setState(next),
    );
  }
  const controller = controllerRef.current;

  useEffect(() => {
    controller.syncScope(page, kind, hideTests, files);
  }, [controller, page, kind, hideTests, files]);

  const current = state.scopeKey === scopeKey ? state : EMPTY_RECORD(scopeKey);
  const expand = useEffectEvent((item: StudioItem) => controller.expand(item));
  const collapse = useEffectEvent((id: string) => controller.collapse(id));
  const collapseAll = useEffectEvent(() => controller.collapseAll());
  const restore = useEffectEvent((ids: readonly string[]) => controller.restore(ids));

  const expansion = useMemo<ScopeExpansion>(() => ({
    expanded: current.expanded,
    loading: current.loading,
    errors: current.errors,
    expand,
    collapse,
    collapseAll,
    restore,
  }), [current.expanded, current.loading, current.errors]);

  return { merged: current.response ?? page, expansion };
}
