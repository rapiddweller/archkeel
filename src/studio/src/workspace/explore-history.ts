import { useEffect, useEffectEvent, useMemo, useRef, useState } from "react";
import type { DiagramViewPrefs, ExploreViewControl, FacetId, WhiteboardProps, Workspace } from "./contracts.js";
import { loadSavedOrientation, saveOrientation } from "./browser-storage.js";

type Presentation = NonNullable<WhiteboardProps["presentation"]>["mode"];

interface ViewportState {
  readonly x: number;
  readonly y: number;
  readonly zoom: number;
}

interface Visit<T> {
  hideTests: boolean;
  scope: Workspace["scope"];
  selection: Workspace["selection"];
  facet: FacetId;
  files: boolean;
  focus: string | null;
  mode: Presentation;
  atlas: T | null;
  expanded: readonly string[];
  viewport: ViewportState | null;
  prefs: DiagramViewPrefs;
  focusSelector: string | null;
}

const viewportKeyFor = (parent: string | undefined, facet: FacetId, files: boolean) =>
  `explore:${parent}:${facet}${files ? ":modules" : ""}`;

const sameIds = (a: readonly string[], b: readonly string[]) =>
  a.length === b.length && a.every((v, i) => v === b[i]);

function defaultPrefsFor(parent: string | undefined): DiagramViewPrefs {
  return {
    orientation: parent ? loadSavedOrientation(parent) : "auto",
    search: "",
    collapsedGroups: [],
    expandedLayers: [],
  };
}

function clonePrefs(prefs: DiagramViewPrefs): DiagramViewPrefs {
  return {
    orientation: prefs.orientation,
    search: prefs.search,
    collapsedGroups: [...prefs.collapsedGroups],
    expandedLayers: [...prefs.expandedLayers],
  };
}

/** Keep measured items in the current snapshot. Browser entries only identify a visit. */
export function useExploreHistory<T>(workspace: Workspace, active: boolean) {
  const { response, status, levels, scope, selection, facet, hideTests, scopeExpansion } = workspace;
  const snapshot = response?.snapshot;
  const parent = response?.parent;
  const files = Boolean(levels?.files);
  const visits = useMemo(() => new Map<string, Visit<T>>(), [snapshot]);
  const [scene, setScene] = useState<{ snapshot?: string; atlas: T | null }>();
  const [layout, setLayout] = useState<{ snapshot?: string; parent?: string; facet: FacetId; mode: Presentation }>();
  const [prefsState, setPrefsState] = useState<{ snapshot?: string; parent?: string; prefs: DiagramViewPrefs }>();
  const [viewportRestore, setViewportRestore] = useState<{
    token: number;
    snapshot?: string;
    parent?: string;
    facet?: FacetId;
    files?: boolean;
    viewport: ViewportState | null;
  }>({ token: 0, viewport: null });
  const [focusRestore, setFocusRestore] = useState<{
    token: number;
    snapshot?: string;
    parent?: string;
    target: string | null;
  }>({ token: 0, target: null });

  const atlas = scene?.snapshot === snapshot ? scene?.atlas ?? null : null;
  const mode = layout?.snapshot === snapshot && layout?.parent === parent && layout?.facet === facet
    ? layout.mode
    : "diagram";
  const activePrefs = useMemo(
    () => (prefsState && prefsState.snapshot === snapshot && prefsState.parent === parent
      ? prefsState.prefs
      : defaultPrefsFor(parent)),
    [parent, prefsState, snapshot],
  );
  const discovery = levels?.kind === "discovery" ? levels : null;
  const focus = discovery?.focus ?? null;
  const expandedIds = scopeExpansion.expanded;
  const expandingCount = scopeExpansion.loading.length;

  const focusSelectorRef = useRef<string | null>(null);
  const activeVisitKeyRef = useRef<string | null>(null);
  const restoreTokenRef = useRef(0);
  const expandRestoreJumpRef = useRef(0);
  // A jump can arrive between a commit and the effects of that commit. The ref is the newest jump, at once.
  const restoring = useRef<Visit<T> | null>(null);
  const restoreNavRef = useRef<number | null>(null);
  const latestJump = useRef(0);
  const [shownJump, setShownJump] = useState(0);
  const enabled = active && workspace.artifact !== "target" && workspace.mode === "explore" && !!snapshot;

  useEffect(() => {
    restoring.current = null;
    restoreNavRef.current = null;
    expandRestoreJumpRef.current = 0;
    activeVisitKeyRef.current = null;
  }, [visits]);

  useEffect(() => {
    if (enabled) return;
    restoring.current = null;
    restoreNavRef.current = null;
  }, [enabled]);

  const updatePrefs = useEffectEvent((updater: DiagramViewPrefs | ((prev: DiagramViewPrefs) => DiagramViewPrefs)) => {
    if (!snapshot || !parent) return;
    setPrefsState(prev => {
      const base = prev && prev.snapshot === snapshot && prev.parent === parent
        ? prev.prefs
        : defaultPrefsFor(parent);
      const next = clonePrefs(typeof updater === "function" ? updater(base) : updater);
      if (next.orientation !== base.orientation) {
        saveOrientation(parent, next.orientation);
      }
      if (!restoring.current) {
        const current = visits.get(history.state);
        if (current && current.scope.at(-1)?.id === parent) {
          current.prefs = next;
        }
      }
      return { snapshot, parent, prefs: next };
    });
  });

  const recordFocusTarget = useEffectEvent((target: string | null) => {
    if (!target) return;
    focusSelectorRef.current = target;
    if (restoring.current) return;
    const current = visits.get(history.state);
    if (current && current.scope.at(-1)?.id === parent) {
      current.focusSelector = target;
    }
  });

  const restore = useEffectEvent((event: PopStateEvent) => {
    const nextKey = typeof event.state === "string" ? event.state : null;
    const visit = nextKey ? visits.get(nextKey) : undefined;
    const targetParent = visit?.scope.at(-1)?.id;
    if (!visit || !nextKey || !targetParent) return;
    // Capture the outgoing visit's live viewport before switching so pan-only edits
    // survive Back -> Forward even between same-scope visits that share a viewport key.
    const outgoingKey = activeVisitKeyRef.current;
    if (outgoingKey && outgoingKey !== nextKey && !restoring.current) {
      const outgoing = visits.get(outgoingKey);
      if (outgoing) {
        const outgoingParent = outgoing.scope.at(-1)?.id;
        const outgoingViewport = workspace.getViewport(
          viewportKeyFor(outgoingParent, outgoing.facet, outgoing.files),
        );
        if (outgoingViewport) outgoing.viewport = outgoingViewport;
        if (focusSelectorRef.current && outgoingParent === parent) {
          outgoing.focusSelector = focusSelectorRef.current;
        }
      }
    }
    activeVisitKeyRef.current = nextKey;
    restoring.current = visit;
    latestJump.current += 1;
    setShownJump(latestJump.current);
    focusSelectorRef.current = visit.focusSelector;
    setScene({ snapshot, atlas: visit.atlas });
    setLayout({ snapshot, parent: targetParent, facet: visit.facet, mode: visit.mode });
    setPrefsState({ snapshot, parent: targetParent, prefs: clonePrefs(visit.prefs) });
    if (visit.viewport) {
      workspace.setViewport(viewportKeyFor(targetParent, visit.facet, visit.files), visit.viewport);
    }
    workspace.restoreExplore(visit.scope, visit.selection, visit.facet, visit.hideTests, visit.files);
    restoreNavRef.current = workspace.navigationVersion();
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
    let cancelledRestore = false;
    if (visit) {
      if (restoreNavRef.current !== null && workspace.navigationVersion() !== restoreNavRef.current) {
        // A newer explicit workspace navigation superseded the in-flight restore.
        restoring.current = null;
        restoreNavRef.current = null;
        cancelledRestore = true;
        focusSelectorRef.current = null;
        setLayout(undefined);
        setPrefsState(undefined);
        if (visit.atlas !== null) setScene({ snapshot, atlas: null });
      } else {
        const targetParent = visit.scope.at(-1)?.id;
        if (targetParent && parent !== targetParent) return;
        if (hideTests !== visit.hideTests) return;
        if (levels?.kind === "component" && levels.files !== visit.files) {
          levels.showFiles(visit.files);
          return;
        }
        if (discovery && !discovery.error) {
          if (focus !== visit.focus) return discovery.focusFile(visit.focus);
          if (visit.focus && !discovery.inventory) return;
        }
        if (!sameIds(expandedIds, visit.expanded) && expandRestoreJumpRef.current !== shownJump) {
          expandRestoreJumpRef.current = shownJump;
          scopeExpansion.restore(visit.expanded);
          return;
        }
        if (expandingCount > 0) return;
        // Keep the restored visit aligned if an uncached reload failed so no spurious pushState runs.
        if (!sameIds(expandedIds, visit.expanded)) {
          visit.expanded = [...expandedIds];
        }
        restoring.current = null;
        restoreNavRef.current = null;
        restoreTokenRef.current += 1;
        const token = restoreTokenRef.current;
        if (visit.viewport && parent) {
          workspace.setViewport(viewportKeyFor(parent, facet, files), visit.viewport);
          setViewportRestore({ token, snapshot, parent, facet, files, viewport: visit.viewport });
        } else {
          setViewportRestore(prev => (prev.token === 0 ? prev : { token: 0, viewport: null }));
        }
        setFocusRestore({ token, snapshot, parent, target: visit.focusSelector });
        return;
      }
    }

    // Do not record an in-flight lazy expansion until its child fetch settles.
    if (expandingCount > 0) return;

    const current = visits.get(history.state);
    const liveViewport = workspace.getViewport(viewportKeyFor(parent, facet, files));
    const effectiveMode = cancelledRestore ? "diagram" : mode;
    const effectiveAtlas = cancelledRestore ? null : atlas;
    if (
      current &&
      current.scope.at(-1)?.id === parent &&
      current.facet === facet &&
      current.files === files &&
      current.selection?.id === selection?.id &&
      current.focus === focus &&
      current.mode === effectiveMode &&
      current.atlas === effectiveAtlas &&
      current.hideTests === hideTests &&
      sameIds(current.expanded, expandedIds)
    ) {
      if (typeof history.state === "string") activeVisitKeyRef.current = history.state;
      if (liveViewport && !cancelledRestore) current.viewport = liveViewport;
      return;
    }
    if (current && !cancelledRestore) {
      const prevVp = workspace.getViewport(
        viewportKeyFor(current.scope.at(-1)?.id, current.facet, current.files),
      );
      if (prevVp) current.viewport = prevVp;
      if (focusSelectorRef.current) current.focusSelector = focusSelectorRef.current;
    }
    const sameParent = !cancelledRestore && current?.scope.at(-1)?.id === parent;
    if (!sameParent) {
      focusSelectorRef.current = null;
      setPrefsState(undefined);
    }
    setViewportRestore(prev => (prev.token === 0 ? prev : { token: 0, viewport: null }));
    setFocusRestore(prev => (prev.token === 0 ? prev : { token: 0, target: null }));
    const nextPrefs = sameParent
      ? clonePrefs(activePrefs)
      : defaultPrefsFor(parent);
    const key = crypto.randomUUID();
    if (current) history.pushState(key, "");
    else history.replaceState(key, "");
    activeVisitKeyRef.current = key;
    visits.set(key, {
      scope,
      selection,
      facet,
      files,
      focus,
      mode: effectiveMode,
      atlas: effectiveAtlas,
      hideTests,
      expanded: [...expandedIds],
      viewport: liveViewport,
      prefs: nextPrefs,
      focusSelector: sameParent ? focusSelectorRef.current : null,
    });
  }, [
    enabled, status, visits, shownJump, scope, parent, facet, files, selection, levels, discovery,
    focus, mode, atlas, hideTests, expandedIds, expandingCount, scopeExpansion, workspace, activePrefs, snapshot,
  ]);

  const exploreView = useMemo<ExploreViewControl | undefined>(() => {
    if (!enabled) return undefined;
    const matchesViewport =
      viewportRestore.snapshot === snapshot &&
      viewportRestore.parent === parent &&
      viewportRestore.facet === facet &&
      viewportRestore.files === files;
    const matchesFocus = focusRestore.snapshot === snapshot && focusRestore.parent === parent;
    return {
      prefs: activePrefs,
      viewportRestoreKey: matchesViewport ? viewportRestore.token : 0,
      restoredViewport: matchesViewport ? viewportRestore.viewport : null,
      restoreFocusToken: matchesFocus ? focusRestore.token : 0,
      restoredFocusTarget: matchesFocus ? focusRestore.target : null,
      updatePrefs,
      recordFocusTarget,
    };
  }, [activePrefs, enabled, facet, files, focusRestore, parent, snapshot, viewportRestore]);

  return {
    atlas,
    setAtlas(next: T | null) {
      setScene({ snapshot, atlas: next });
    },
    presentation: enabled
      ? { mode, change(value: Presentation) { setLayout({ snapshot, parent, facet, mode: value }); } }
      : undefined,
    exploreView,
  };
}
