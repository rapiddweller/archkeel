import { useEffect, useEffectEvent, useMemo, useRef, useState } from "react";
import type { FacetId, NeighborFocus, WhiteboardProps, Workspace } from "./contracts.js";
import { fetchMapPage } from "../api/studio-api.js";
import type { ArtifactKind, MapEdge, MapResponse, StudioItem } from "../model/studio-model.js";
import { facets, mapScope, relationshipOptions, system } from "./workspace-state.js";

type Presentation = NonNullable<WhiteboardProps["presentation"]>["mode"];
type DiagramOrientation = "auto" | "lr" | "tb";
interface ViewportState { readonly x: number; readonly y: number; readonly zoom: number }
interface DiagramPrefs { readonly orientation: DiagramOrientation; readonly search: string; readonly collapsedGroups: readonly string[] }
interface ExpandRequest { readonly snapshot: string; readonly parent: string; readonly action: "expand" | "collapse" | "collapse-all" | "restore"; readonly item?: StudioItem; readonly ids?: readonly string[] }
interface ExpandState { readonly snapshot: string; readonly parent: string; readonly expanded: readonly string[]; readonly loading: readonly string[]; readonly errors: Readonly<Record<string, string>> }
interface DiagramPrefsEvent extends DiagramPrefs { readonly snapshot: string; readonly parent: string }
interface ScopeExpandRecord { scopeKey: string; expanded: string[]; loading: string[]; errors: Record<string, string>; version: number }

interface Visit<T> {
  hideTests: boolean;
  scope: Workspace["scope"];
  selection: Workspace["selection"];
  facet: FacetId;
  focus: string | null;
  mode: Presentation;
  atlas: T | null;
  expanded: readonly string[];
  viewport: ViewportState | null;
  prefs: DiagramPrefs;
  focusSelector: string | null;
}

const DEFAULT_PREFS: DiagramPrefs = { orientation: "auto", search: "", collapsedGroups: [] };
const viewportKeyFor = (parent: string | undefined, facet: FacetId, files: boolean) =>
  `explore:${parent}:${facet}${files ? ":modules" : ""}`;
const sameIds = (a: readonly string[], b: readonly string[]) =>
  a.length === b.length && a.every((v, i) => v === b[i]);

function withoutError(errors: Record<string, string>, id: string): Record<string, string> {
  if (!(id in errors)) return errors;
  const { [id]: _, ...rest } = errors;
  return rest;
}

function captureFocusSelector(): string | null {
  if (typeof document === "undefined" || !(document.activeElement instanceof HTMLElement)) return null;
  const active = document.activeElement;
  const node = active.closest<HTMLElement>(".react-flow__node[data-id]");
  if (node?.dataset.id) {
    const role = active.classList.contains("ak-card-open") ? ".ak-card-open"
      : active.classList.contains("ak-card-expand") || active.classList.contains("ak-group-toggle") ? ".ak-card-expand, .ak-group-toggle"
      : active.classList.contains("ak-wb-group-name") ? ".ak-wb-group-name" : ".ak-wb-card-button, .ak-wb-group-name";
    return `.react-flow__node[data-id="${CSS.escape(node.dataset.id)}"] :is(${role})`;
  }
  const tile = active.closest<HTMLElement>(".ak-folder-tile[data-id]");
  if (tile?.dataset.id) return `.ak-folder-tile[data-id="${CSS.escape(tile.dataset.id)}"]`;
  const folder = active.closest<HTMLElement>("details.ak-folder[data-path]");
  if (folder?.dataset.path && active.tagName === "SUMMARY") return `details.ak-folder[data-path="${CSS.escape(folder.dataset.path)}"] > summary`;
  const label = active.getAttribute("aria-label");
  if (!label || !active.closest(".ak-wb, .ak-folders")) return null;
  const esc = CSS.escape(label);
  return `.ak-wb [aria-label="${esc}"], .ak-folders [aria-label="${esc}"]`;
}

function restoreKeyboardFocus(selector: string | null) {
  if (!selector || typeof document === "undefined" || typeof requestAnimationFrame === "undefined") return;
  let attempts = 0;
  const apply = () => {
    const el = document.querySelector<HTMLElement>(selector);
    if (el && el.offsetParent !== null) { el.focus({ preventScroll: true }); return; }
    if (++attempts < 8) requestAnimationFrame(apply);
  };
  requestAnimationFrame(apply);
}

/** Keep measured items in the current snapshot. Browser entries only identify a visit. */
export function useExploreHistory<T>(workspace: Workspace, active: boolean) {
  const { response, status, levels, scope, selection, facet, hideTests } = workspace;
  const snapshot = response?.snapshot;
  const parent = response?.parent;
  const files = Boolean(levels?.files);
  const visits = useMemo(() => new Map<string, Visit<T>>(), [snapshot]);
  const [scene, setScene] = useState<{ snapshot?: string; atlas: T | null }>();
  const [layout, setLayout] = useState<{ snapshot?: string; parent?: string; facet: FacetId; mode: Presentation }>();
  const [expanded, setExpanded] = useState<{ snapshot?: string; parent?: string; ids: readonly string[] }>();
  const atlas = scene?.snapshot === snapshot ? scene?.atlas ?? null : null;
  const mode = layout?.snapshot === snapshot && layout?.parent === parent && layout?.facet === facet ? layout.mode : "diagram";
  const expandedIds = expanded && expanded.snapshot === snapshot && expanded.parent === parent ? expanded.ids : [];
  const discovery = levels?.kind === "discovery" ? levels : null;
  const focus = discovery?.focus ?? null;
  const prefsRef = useRef<DiagramPrefs>(DEFAULT_PREFS);
  const focusSelectorRef = useRef<string | null>(null);
  const restoreTokenRef = useRef(0);
  const expandRestoreJumpRef = useRef(0);
  // A jump can arrive between a commit and the effects of that commit. The ref is the newest jump, at once.
  const restoring = useRef<Visit<T> | null>(null);
  const latestJump = useRef(0);
  const [shownJump, setShownJump] = useState(0);
  const enabled = active && workspace.artifact !== "target" && workspace.mode === "explore" && !!snapshot;
  useEffect(() => { restoring.current = null; }, [visits]);

  const dispatchHistoryRestore = useEffectEvent((visit: Visit<T>) => {
    const targetParent = visit.scope.at(-1)?.id ?? parent;
    if (!snapshot || !targetParent) return;
    restoreTokenRef.current += 1;
    window.dispatchEvent(new CustomEvent("ak:explore-history-restore", {
      detail: {
        snapshot, parent: targetParent, viewport: visit.viewport,
        orientation: visit.prefs.orientation, search: visit.prefs.search,
        collapsedGroups: visit.prefs.collapsedGroups, restoreToken: restoreTokenRef.current,
      },
    }));
  });

  useEffect(() => {
    if (!enabled) return;
    const onExpandState = (event: Event) => {
      const d = (event as CustomEvent<ExpandState>).detail;
      if (!d || d.snapshot !== snapshot || d.parent !== parent) return;
      setExpanded(prev => prev?.snapshot === d.snapshot && prev.parent === d.parent && sameIds(prev.ids, d.expanded)
        ? prev : { snapshot: d.snapshot, parent: d.parent, ids: d.expanded });
    };
    const onPrefs = (event: Event) => {
      const d = (event as CustomEvent<DiagramPrefsEvent>).detail;
      if (!d || d.snapshot !== snapshot || d.parent !== parent) return;
      const next: DiagramPrefs = { orientation: d.orientation, search: d.search, collapsedGroups: d.collapsedGroups };
      prefsRef.current = next;
      const current = visits.get(history.state);
      if (current && current.scope.at(-1)?.id === parent) current.prefs = next;
    };
    const onFocusIn = () => {
      const selector = captureFocusSelector();
      if (!selector) return;
      focusSelectorRef.current = selector;
      const current = visits.get(history.state);
      if (current && current.scope.at(-1)?.id === parent) current.focusSelector = selector;
    };
    const onSync = () => {
      const current = visits.get(history.state);
      if (current && snapshot && parent && current.scope.at(-1)?.id === parent) dispatchHistoryRestore(current);
    };
    const entries: [EventTarget, string, EventListener][] = [
      [window, "ak:explore-expand-state", onExpandState],
      [window, "ak:explore-diagram-prefs", onPrefs],
      [window, "ak:explore-sync-request", onSync],
      [document, "focusin", onFocusIn],
    ];
    for (const [target, type, fn] of entries) target.addEventListener(type, fn);
    return () => { for (const [target, type, fn] of entries) target.removeEventListener(type, fn); };
  }, [enabled, parent, snapshot, visits]);

  const restore = useEffectEvent((event: PopStateEvent) => {
    const visit = typeof event.state === "string" && visits.get(event.state);
    if (!visit) return;
    restoring.current = visit;
    latestJump.current += 1;
    setShownJump(latestJump.current);
    const targetParent = visit.scope.at(-1)?.id;
    prefsRef.current = visit.prefs;
    setScene({ snapshot, atlas: visit.atlas });
    setLayout({ snapshot, parent: targetParent, facet: visit.facet, mode: visit.mode });
    setExpanded({ snapshot, parent: targetParent, ids: visit.expanded });
    if (visit.viewport && targetParent) workspace.setViewport(viewportKeyFor(targetParent, visit.facet, Boolean(visit.focus)), visit.viewport);
    workspace.restoreExplore(visit.scope, visit.selection, visit.facet, visit.hideTests);
  });
  useEffect(() => {
    if (!enabled) return;
    window.addEventListener("popstate", restore);
    return () => window.removeEventListener("popstate", restore);
  }, [enabled]);
  useEffect(() => {
    if (!enabled || status !== "ready" || shownJump !== latestJump.current) return;
    if (mode !== "diagram" && discovery && !discovery.inventory && !discovery.error) discovery.load();
    const visit = restoring.current;
    if (visit) {
      if (discovery && !discovery.error) {
        if (focus !== visit.focus) return discovery.focusFile(visit.focus);
        if (visit.focus && !discovery.inventory) return;
      }
      if (!sameIds(expandedIds, visit.expanded) && snapshot && parent && expandRestoreJumpRef.current !== shownJump) {
        expandRestoreJumpRef.current = shownJump;
        window.dispatchEvent(new CustomEvent<ExpandRequest>("ak:explore-expand-request", {
          detail: { snapshot, parent, action: "restore", ids: visit.expanded },
        }));
        return;
      }
      restoring.current = null;
      dispatchHistoryRestore(visit);
      restoreKeyboardFocus(visit.focusSelector);
      return;
    }
    const current = visits.get(history.state);
    const liveViewport = workspace.getViewport(viewportKeyFor(parent, facet, files));
    if (current && current.scope.at(-1)?.id === parent && current.facet === facet &&
        current.selection?.id === selection?.id && current.focus === focus && current.mode === mode &&
        current.atlas === atlas && current.hideTests === hideTests && sameIds(current.expanded, expandedIds)) {
      if (liveViewport) current.viewport = liveViewport;
      return;
    }
    if (current) {
      const prevVp = workspace.getViewport(viewportKeyFor(current.scope.at(-1)?.id, current.facet, Boolean(current.focus)));
      if (prevVp) current.viewport = prevVp;
      if (focusSelectorRef.current) current.focusSelector = focusSelectorRef.current;
    }
    const nextPrefs = current?.scope.at(-1)?.id === parent ? prefsRef.current : DEFAULT_PREFS;
    if (current?.scope.at(-1)?.id !== parent) prefsRef.current = DEFAULT_PREFS;
    const key = crypto.randomUUID();
    if (current) history.pushState(key, ""); else history.replaceState(key, "");
    visits.set(key, {
      scope, selection, facet, focus, mode, atlas, hideTests,
      expanded: [...expandedIds], viewport: liveViewport, prefs: nextPrefs, focusSelector: focusSelectorRef.current,
    });
  }, [enabled, status, visits, shownJump, scope, parent, facet, selection, discovery, focus, mode, atlas, hideTests, expandedIds, files, workspace]);
  return {
    atlas,
    setAtlas(next: T | null) { setScene({ snapshot, atlas: next }); },
    presentation: enabled ? { mode, change(value: Presentation) { setLayout({ snapshot, parent, facet, mode: value }); } } : undefined,
  };
}

export async function loadMapScope(current: StudioItem, active: () => boolean, discovery = false, hideTests = false): Promise<MapResponse | null> {
  const view = mapScope(current, discovery);
  let scope: MapResponse | undefined;
  let cursor: string | null = null;
  do {
    const page: MapResponse = await fetchMapPage(current.id, view, cursor, 200, hideTests);
    if (!active()) return null;
    if (scope && (page.snapshot !== scope.snapshot || page.total !== scope.total || page.module_total !== scope.module_total ||
        page.group_total !== scope.group_total || page.stub_total !== scope.stub_total || page.edge_total !== scope.edge_total)) {
      throw new Error("The map pages do not describe the same snapshot and scope.");
    }
    if (!scope) scope = page;
    else {
      scope.items.push(...page.items);
      scope.groups.push(...page.groups);
      scope.stubs.push(...page.stubs);
      scope.edges.push(...page.edges);
    }
    cursor = page.next_cursor;
  } while (cursor);
  if ((scope.total !== null && scope.items.length !== scope.total) ||
      scope.groups.length !== scope.group_total || scope.stubs.length !== scope.stub_total || scope.edges.length !== scope.edge_total) {
    throw new Error("The map is missing records.");
  }
  const nodes = [...scope.items, ...scope.groups, ...scope.stubs];
  if (new Set(nodes.map(node => node.id)).size !== nodes.length || new Set(scope.edges.map(edge => edge.id)).size !== scope.edges.length) {
    throw new Error("The map repeats a record.");
  }
  return { ...scope, next_cursor: null, scope_complete: true };
}

export function mergeExpandedScopes(
  base: MapResponse, expandedIds: readonly string[], loaded: ReadonlyMap<string, MapResponse>,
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
    for (const stub of child.stubs) if (!stubCandidates.has(stub.id)) stubCandidates.set(stub.id, stub);
    for (const edge of child.edges) if (!edgeIds.has(edge.id)) { edges.push(edge); edgeIds.add(edge.id); }
    scopeComplete = scopeComplete && child.scope_complete;
    scopeTruncated = scopeTruncated || child.scope_truncated === true;
    return true;
  };
  for (const id of expandedIds) {
    const child = loaded.get(id);
    if (child && child.snapshot === base.snapshot && mergeChild(id, child)) mergedAny = true;
  }
  if (!mergedAny) return base;
  const finalStubs = [...stubCandidates.values()].filter(stub => !groupIds.has(stub.id) && !itemMap.has(stub.id));
  return { ...base, groups, items: [...itemMap.values()], stubs: finalStubs, edges, scope_complete: scopeComplete, scope_truncated: scopeTruncated };
}

function useExpandedScopes(page: MapResponse | null, kind: ArtifactKind, hideTests: boolean): MapResponse | null {
  const scopeKey = page ? `${page.snapshot}:${page.parent}:${hideTests}` : "";
  const cacheRef = useRef<Map<string, MapResponse>>(new Map());
  const activeLoadsRef = useRef<Set<string>>(new Set());
  const empty = (key: string): ScopeExpandRecord => ({ scopeKey: key, expanded: [], loading: [], errors: {}, version: 0 });
  const fallback = useMemo(() => empty(scopeKey), [scopeKey]);
  const [state, setState] = useState<ScopeExpandRecord>(() => empty(""));
  const current = state.scopeKey === scopeKey ? state : fallback;
  const pageRef = useRef(page);
  pageRef.current = page;
  const update = (key: string, fn: (base: ScopeExpandRecord) => ScopeExpandRecord) =>
    setState(prev => fn(prev.scopeKey === key ? prev : empty(key)));
  const setMembership = (id: string, include: boolean) => update(scopeKey, base => ({
    ...base,
    errors: withoutError(base.errors, id),
    expanded: include ? (base.expanded.includes(id) ? base.expanded : [...base.expanded, id]) : base.expanded.filter(x => x !== id),
    loading: include ? base.loading : base.loading.filter(x => x !== id),
    version: base.version + 1,
  }));

  useEffect(() => {
    if (!page) return;
    const prefix = `${page.snapshot}:${hideTests}:`;
    const expanded = current.expanded.filter(id => cacheRef.current.has(prefix + id));
    window.dispatchEvent(new CustomEvent<ExpandState>("ak:explore-expand-state", {
      detail: { snapshot: page.snapshot, parent: page.parent, expanded, loading: current.loading, errors: current.errors },
    }));
  }, [page, hideTests, current.expanded, current.loading, current.errors, current.version]);

  const loadChild = useEffectEvent((item: StudioItem, activeKey: string, snap: string) => {
    const cacheKey = `${snap}:${hideTests}:${item.id}`;
    if (cacheRef.current.has(cacheKey) || activeLoadsRef.current.has(cacheKey)) return;
    activeLoadsRef.current.add(cacheKey);
    update(activeKey, base => ({
      ...base,
      errors: withoutError(base.errors, item.id),
      expanded: base.expanded.includes(item.id) ? base.expanded : [...base.expanded, item.id],
      loading: base.loading.includes(item.id) ? base.loading : [...base.loading, item.id],
    }));
    void loadMapScope(item, () => pageRef.current?.snapshot === snap, kind === "discovery", hideTests).then(
      child => {
        activeLoadsRef.current.delete(cacheKey);
        if (!child || child.snapshot !== snap) return;
        cacheRef.current.set(cacheKey, child);
        setState(prev => prev.scopeKey === activeKey
          ? { ...prev, loading: prev.loading.filter(id => id !== item.id), version: prev.version + 1 } : prev);
      },
      error => {
        activeLoadsRef.current.delete(cacheKey);
        const msg = error instanceof Error ? error.message : "Could not load child items.";
        setState(prev => prev.scopeKey === activeKey ? {
          ...prev, expanded: prev.expanded.filter(id => id !== item.id),
          loading: prev.loading.filter(id => id !== item.id), errors: { ...prev.errors, [item.id]: msg },
        } : prev);
      },
    );
  });

  useEffect(() => {
    if (!page) return;
    const onRequest = (event: Event) => {
      const d = (event as CustomEvent<ExpandRequest>).detail;
      if (!d || d.snapshot !== page.snapshot || d.parent !== page.parent) return;
      if (d.action === "collapse-all") setState(empty(scopeKey));
      else if (d.action === "restore") update(scopeKey, base => ({ ...base, expanded: [...(d.ids ?? [])], errors: {}, version: base.version + 1 }));
      else if (!d.item) return;
      else if (d.action === "collapse") setMembership(d.item.id, false);
      else if (cacheRef.current.has(`${page.snapshot}:${hideTests}:${d.item.id}`)) setMembership(d.item.id, true);
      else loadChild(d.item, scopeKey, page.snapshot);
    };
    window.addEventListener("ak:explore-expand-request", onRequest);
    return () => window.removeEventListener("ak:explore-expand-request", onRequest);
  }, [page, scopeKey, hideTests]);

  const loaded = new Map<string, MapResponse>();
  if (page && current.expanded.length) {
    const prefix = `${page.snapshot}:${hideTests}:`;
    for (const id of current.expanded) {
      const cached = cacheRef.current.get(prefix + id);
      if (cached) loaded.set(id, cached);
    }
  }
  return useMemo(() => (page && loaded.size ? mergeExpandedScopes(page, current.expanded, loaded) : page),
    [page, hideTests, current.expanded, current.version]);
}

// Resolve the level before offering relationships. A file edge cannot bring files
// back into a component diagram when the current scope owns both.
function isFile(item: StudioItem) {
  return item.kind === "module" || item.kind === "directory" || item.kind === "file_group";
}

function useDiscoveryInventory(page: MapResponse | null, hideTests: boolean) {
  const [state, setState] = useState<{
    page: MapResponse; inventory: MapResponse | null; error: string | null; focus: string | null;
  } | null>(null);
  const current = state?.page === page ? state : null;
  const flat = page && !page.scope_truncated && page.items.every(item => item.kind === "module") &&
    (page.module_total === null || page.module_total === page.items.length);
  const inventory = flat ? page : current?.inventory ?? null;
  const loading = !!current && !inventory && !current.error;
  useEffect(() => {
    if (!page || !loading) return;
    let active = true;
    void loadMapScope(system, () => active, false, hideTests).then(data => {
      if (!active || !data) return;
      if (data.snapshot !== page.snapshot || data.scope_truncated ||
          (page.module_total !== null && data.items.length !== page.module_total) ||
          !data.items.every(item => item.kind === "module")) {
        throw new Error("The inventory does not match the system overview.");
      }
      setState(previous => previous?.page === page ? { ...previous, inventory: data } : previous);
    }).catch(error => {
      if (active) setState({ page, inventory: null, focus: null, error: error instanceof Error ? error.message : "Cannot load modules." });
    });
    return () => { active = false; };
  }, [page, loading, hideTests]);
  if (!page) return null;
  const focus = current?.focus ?? null;
  return {
    kind: "discovery" as const, inventory, error: current?.error ?? null, files: !!focus && !!inventory, focus,
    load() { if (!inventory && !loading) setState({ page, inventory: null, error: null, focus: null }); },
    focusFile(id: string | null) { setState({ page, inventory, error: null, focus: id }); },
  };
}

// Only a Discovery filters test paths, and a rescan can end the Discovery.
export function useTestFilter(kind: ArtifactKind) {
  const [chosen, setChosen] = useState(true);
  return [chosen && kind === "discovery", setChosen] as const;
}

export function useMapContents(page: MapResponse | null, selection: StudioItem | null, kind: Workspace["artifact"], hideTests: boolean):
  { contents: MapResponse | null; levels: Workspace["levels"] } {
  const discovery = useDiscoveryInventory(kind === "discovery" && page?.parent === system.id &&
    page.view === "hierarchy" && page.items.every(isFile) ? page : null, hideTests);
  const [choice, setChoice] = useState<{ parent: string; snapshot: string; files: boolean } | null>(null);
  const files = selection && isFile(selection) ? true : !!choice && choice.parent === page?.parent && choice.snapshot === page.snapshot && choice.files;
  const scope = useMemo(() => {
    if (!page) return { contents: null, levels: null };
    const modules = page.items.filter(isFile).length;
    const components = page.items.length - modules;
    if (!modules || !components) return { contents: page, levels: null };
    const excluded = new Set([...page.items, ...page.groups].filter(item => isFile(item) !== files).map(item => item.id));
    const contents = {
      ...page,
      items: page.items.filter(item => !excluded.has(item.id)),
      groups: page.groups.filter(item => !excluded.has(item.id)),
      edges: page.edges.filter(edge => !excluded.has(edge.source) && !(edge.target && excluded.has(edge.target)) &&
        !(files && edge.kind === "requires")),
    };
    return { contents, levels: { kind: "component" as const, files, modules, components, showFiles: (files: boolean) => setChoice({ parent: page.parent, snapshot: page.snapshot, files }) } };
  }, [page, files]);
  const baseContents = discovery ? (discovery.files ? discovery.inventory : page) : scope.contents;
  const mergedContents = useExpandedScopes(discovery?.files ? null : baseContents, kind, hideTests);
  return discovery
    ? { contents: discovery.files ? discovery.inventory : mergedContents, levels: discovery }
    : { contents: mergedContents, levels: scope.levels };
}

export function useNeighborFocus(
  initial: NeighborFocus, response: MapResponse | null, facet: FacetId, selected: StudioItem | null, inspectingEdge: boolean,
) {
  const [direction, setDirection] = useState(initial);
  const [previous, setPrevious] = useState<StudioItem | null>(null);
  const item = selected ?? (inspectingEdge ? previous : null);
  if (item !== previous) setPrevious(item);
  const anchor = response && item && [response.items, response.groups, response.stubs]
    .some(items => items.some(entry => entry.id === item.id)) ? item : null;
  const kinds = facets.find(entry => entry.id === facet)?.kinds ?? [];
  const refusal = !anchor ? "Select a card to filter its relationships."
    : !response?.edges.some(edge => edge.drawn && edge.target !== null && kinds.includes(edge.kind))
    ? "No drawn relationships in this facet." : null;
  const neighborFocus: NeighborFocus = refusal ? "all" : direction;
  return { neighborAnchor: anchor, neighborFocus, neighborRefusal: refusal, setNeighborFocus: setDirection };
}

export function useFacetSelection(
  contents: MapResponse | null, kind: ArtifactKind,
  choice: { parent: string; facet: FacetId; files: boolean } | null, files: boolean,
) {
  const relationships = useMemo(() => contents ? relationshipOptions(contents, kind) : [], [contents, kind]);
  const chosenFacet = choice && choice.parent === contents?.parent && choice.files === files ? choice.facet : undefined;
  const automatic = contents?.items.some(item => item.kind === "component")
    ? relationships.find(entry => entry.count && (entry.id === "declared" || entry.id === "imports"))?.id
    : contents?.items.some(item => item.kind === "module" || item.kind === "directory" || item.kind === "file_group")
      ? relationships.find(entry => entry.count && (entry.id === "imports" || entry.id === "calls"))?.id : undefined;
  // Pin the initial automatic facet for a scope so lazy in-place expansion cannot switch facets unexpectedly.
  const pinnedRef = useRef<{ key: string; facet: FacetId } | null>(null);
  const scopeKey = contents ? `${contents.snapshot}:${contents.parent}:${files}` : "";
  if (contents && pinnedRef.current?.key !== scopeKey) {
    pinnedRef.current = { key: scopeKey, facet: automatic ?? "structure" };
  }
  const defaultFacet = pinnedRef.current?.key === scopeKey ? pinnedRef.current.facet : (automatic ?? "structure");
  const activeFacet: FacetId = chosenFacet === "structure" || (chosenFacet && relationships.some(entry => entry.id === chosenFacet))
    ? chosenFacet : defaultFacet;
  return { relationships, chosenFacet, activeFacet };
}
