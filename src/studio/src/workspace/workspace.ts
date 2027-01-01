import { useEffect, useMemo, useRef, useState } from "react";
import type { ContractDocumentSnapshot } from "../design-model/contracts.js";
import type { CardPositions, StudioArtifact, StudioItem } from "../model/studio-model.js";
import type { FacetId, InterfaceAccessScope, Workspace } from "./contracts.js";
import { fetchItem } from "../api/studio-api.js";
import { publishedRoot, treeFromContract, treeMatchesSnapshot, useArchitectureTree } from "./architecture-tree.js";
import {
  collectDeclaredLayoutPositions, layoutStorageKey, loadPersistedContext, loadSavedPositions, nearestValidParent,
  projectStorageKey, reconcileDesignState, reconcileExploreState, savePersistedContext, savePositionsStore,
  type ViewportState,
} from "./context-persistence.js";
export { collectDeclaredLayoutPositions, loadPersistedContext, projectStorageKey, savePersistedContext };
export { loadTheme, saveTheme } from "./context-persistence.js";
export { useExploreHistory } from "./map-scope.js";
export { componentKeyOf } from "./relationship-context.js";
import { designOpenView, modeFor, modeRefusal, viewOwner } from "./design-navigation.js";
import { useDesignData } from "./design-data.js";
import { loadMapScope, useMapContents, useTestFilter, useNeighborFocus } from "./map-scope.js";
import {
  designTargetForMode, exploreScopeForMode, exploreTargetForMode, findMatchingDependency, findMatchingMapEdge, knownItemsMap,
  matchesRelationship, relationshipContextFromBundle, relationshipContextFromEdge, relationshipContextFromPair,
} from "./relationship-context.js";
import { useReviewState } from "./review-state.js";
import { useVerificationState } from "./verification-state.js";
import {
  applyReveal, beginScope, canOpenScope, choose, facets, failReveal, failScope, finishLookup,
  finishScope, initialScope, readyScopeState, returnToInterfaceScope, startLookup, system, relationshipOptions,
} from "./workspace-state.js";

const definitionFailed = "Could not open the published type definition.";
interface WorkspaceOptions {
  artifact: StudioArtifact;
  active: boolean;
  contractSnapshot: ContractDocumentSnapshot | null;
  checkedRevision: string | null | undefined;
  rescanning: boolean;
  artifactVersion: number;
  onPersistLayout: (positions: CardPositions, reset?: boolean) => void;
  contractFailed: boolean;
  contractIssues: readonly unknown[]; interfaceProvider: string | null;
  interfaceAccess: InterfaceAccessScope | null;
}

export function useWorkspace({
  artifact, active, contractSnapshot, checkedRevision, rescanning, artifactVersion, onPersistLayout, contractFailed, contractIssues, interfaceProvider, interfaceAccess,
}: WorkspaceOptions): Workspace {
  const { kind, contract_revision: revision } = artifact;
  const projectKey = useMemo(() => projectStorageKey(artifact), [artifact]);
  const layoutKey = useMemo(() => layoutStorageKey(artifact), [artifact]);
  const [persisted] = useState(() => loadPersistedContext(projectKey));
  const restoredRef = useRef(false);
  const viewportsRef = useRef<Readonly<Record<string, ViewportState>>>(persisted.viewports ?? {});
  const [state, setState] = useState(() => initialScope(persisted.view));
  const [choice, setChoice] = useState<{ parent: string; facet: FacetId; files: boolean } | null>(() =>
    persisted.facet && persisted.targetId ? { parent: persisted.targetId, facet: persisted.facet, files: false } : null);
  const [mode, setMode] = useState(() => {
    const saved = persisted.mode;
    return saved && !modeRefusal(saved, kind) ? saved : modeFor(kind);
  });
  const handledArtifactVersionRef = useRef(artifactVersion);
  const {
    request, lookup, target, view, scope, status, error, selection, interfaceId, edge, bundle,
    relationshipContext, entity, reveal, back, interfaceOrigin, revealError,
  } = state;
  const exploreOwner = relationshipContext?.targetComponentId ?? (selection?.kind === "component" ? selection.id : undefined);
  const { tree, treeError, treeCurrent, treeFailed, loadTreeChildren, retryTree } =
    useArchitectureTree(active, artifactVersion, artifact.identity?.system_name ?? null,
      kind === "discovery" && artifactVersion === handledArtifactVersionRef.current && !state.preserveSelection ? state.response : undefined,
      { eager: mode === "design" && (kind === "target" || contractFailed), scope, exploreOwner });
  const [positions, setPositions] = useState<CardPositions>(() => loadSavedPositions(layoutKey));
  const positionsRef = useRef<CardPositions>(positions);
  positionsRef.current = positions;
  const [reconciliationNotice, setReconciliationNotice] = useState<string | null>(null);
  const refreshMapOnRescanRef = useRef(false);
  const [hideTests, setHideTests] = useTestFilter(kind);
  const { contents, levels } = useMapContents(state.response, selection, kind, hideTests);
  const response = levels?.kind === "discovery" ? contents : state.response;
  const loading = status === "loading";
  const snapshotId = response?.snapshot ?? null;
  const observedOnly = response?.coverage?.observed_only === true;
  const { verification, verificationSummary } = useVerificationState({
    artifact, snapshotId, observedOnly, checkedRevision, rescanning, artifactVersion,
  });

  // Reload the current scope in place when a rescan produces a new server snapshot without remounting Studio.
  useEffect(() => {
    if (artifactVersion === handledArtifactVersionRef.current) return;
    handledArtifactVersionRef.current = artifactVersion;
    refreshMapOnRescanRef.current = true;
    setState(previous => beginScope(previous, previous.target, previous.view, null, true));
  }, [artifactVersion]);

  const designTree = useMemo(() => contractSnapshot ? treeFromContract(contractSnapshot, tree) : null, [contractSnapshot, tree]);
  const designSourceTree = designTree ?? (contractFailed ? tree : null);
  const activeTree = mode === "design" ? (designSourceTree ?? tree) : tree;

  useEffect(() => {
    if (!active || !loading) return;
    if (state.preserveSelection && mode === "explore" && !treeCurrent) {
      if (treeFailed) {
        setState(previous => failScope(previous, request, "The current architecture tree is unavailable."));
      }
      return;
    }
    // Wait until the live contract tree arrives (or fails) before restoring/rendering Verification Design scope.
    if (mode === "design" && kind === "verification" && !designSourceTree) return;
    // In Design mode on a Verification artifact, navigate the live ContractTree without querying `/api/v1/map`
    // once initial snapshot metadata (`response`) is loaded and no source rescan needs refreshing.
    if (
      mode === "design" &&
      kind === "verification" &&
      designSourceTree &&
      response !== null &&
      !refreshMapOnRescanRef.current
    ) {
      const owner = target.id === system.id ? designSourceTree.root : (designSourceTree.items.get(target.id) ?? designSourceTree.root);
      const chain = designSourceTree.chain(owner.id);
      setState(previous => readyScopeState(previous, request, owner, chain));
      return;
    }
    let current = true;
    async function readScope() {
      try {
        if (mode === "design" && kind === "verification" && designSourceTree) {
          const page = await loadMapScope(system, () => current);
          if (page && current) {
            refreshMapOnRescanRef.current = false;
            const owner = target.id === system.id ? designSourceTree.root : (designSourceTree.items.get(target.id) ?? designSourceTree.root);
            const chain = designSourceTree.chain(owner.id);
            setState(previous => readyScopeState(previous, request, owner, chain, page));
          }
          return;
        }
        let page = await loadMapScope(target, () => current, kind === "discovery", hideTests);
        let owner = target;
        if (page && mode === "design" && target.id === system.id) {
          owner = publishedRoot(page.items);
          if (owner.id !== system.id) page = await loadMapScope(owner, () => current);
        }
        if (page && current) {
          if (state.preserveSelection && mode === "explore" && !treeMatchesSnapshot(tree, page.snapshot)) {
            setState(previous => failScope(previous, request, "The architecture tree and map describe different snapshots."));
            return;
          }
          refreshMapOnRescanRef.current = false;
          const completed = page;
          setState(previous => {
            const hadPreserve = previous.preserveSelection === true && previous.after === null;
            const prevSelection = previous.selection;
            const prevEdge = previous.edge;
            const prevBundle = previous.bundle;
            const prevEntity = previous.entity;
            const finished = finishScope(previous, request, completed, owner);
            if (!hadPreserve || finished.status !== "ready" || !finished.response) return finished;
            const reconciled = reconcileExploreState({
              response: finished.response,
              tree: activeTree,
              scope: finished.scope,
              selection: prevSelection,
              edge: prevEdge,
              bundle: prevBundle,
              entity: prevEntity,
            });
            if (reconciled.notice) setReconciliationNotice(reconciled.notice);
            return {
              ...finished,
              selection: reconciled.selection,
              edge: reconciled.edge,
              bundle: reconciled.bundle,
              entity: reconciled.entity,
            };
          });
        }
      } catch (error) {
        if (current) {
          setState(previous => {
            if (previous.preserveSelection && previous.target.id !== system.id) {
              const fallback = nearestValidParent(previous.target, previous.scope, activeTree, system);
              const name = previous.target.display_name ?? previous.target.name;
              const fallbackName = fallback.display_name ?? fallback.name;
              setReconciliationNotice(`${name} is no longer available after rescan; showing ${fallbackName}.`);
              return beginScope(previous, fallback, fallback.id === system.id ? "system" : previous.view);
            }
            return failScope(
              previous, request, error instanceof Error ? error.message : "The map request failed.",
            );
          });
        }
      }
    }
    void readScope();
    return () => { current = false; };
    // A tree that this run does not read must not restart it: each restart repeats the map request.
  }, [active, loading, mode, kind, hideTests, mode === "design" ? designSourceTree : null, request, target, state.preserveSelection,
    ...(state.preserveSelection ? [activeTree, tree, treeCurrent, treeFailed] : [null, null, null, null])]);

  useEffect(() => {
    if (!reveal) return;
    const { id, from, definition } = reveal;
    const known = !definition && response ? knownItemsMap(null, response).get(id) : undefined;
    const select = (item: StudioItem) => setState(state => applyReveal(state, reveal, item, definition ? { from, to: id } : null));
    const fail = (message: string) => setState(state => failReveal(state, reveal, definition ? definitionFailed : message));
    if (known && !known.stub) return select(known);
    void fetchItem(id, snapshotId).then(
      item => item ? select(item) : fail("The related item is not in this snapshot."),
      () => fail("Could not load the related item."),
    );
  }, [reveal, response, snapshotId]);
  const design = useDesignData({
    artifact: kind, mode, response, scope, tree: mode === "design" ? activeTree : designTree, treeError, view, revision, contractSnapshot,
    exploreOwner,
    verificationSummary, contractIssues, interfaceProvider,
    contractFailed: contractFailed || checkedRevision === null || (!verification.head && !!verification.error),
  });
  const relationships = useMemo(() => contents ? relationshipOptions(contents, kind) : [], [contents, kind]);
  const files = levels?.kind === "component" && levels.files;
  const chosenFacet = choice && choice.parent === response?.parent && choice.files === files ? choice.facet : undefined;
  const automatic = contents?.items.some(item => item.kind === "component")
    ? relationships.find(entry => entry.count && (entry.id === "declared" || entry.id === "imports"))?.id
    : contents?.items.some(item => item.kind === "module" || item.kind === "directory" || item.kind === "file_group")
      ? relationships.find(entry => entry.count && (entry.id === "imports" || entry.id === "calls"))?.id : undefined;
  const activeFacet = chosenFacet === "structure" || (chosenFacet && relationships.some(entry => entry.id === chosenFacet))
    ? chosenFacet : automatic ?? "structure";
  const { neighborAnchor, neighborFocus, neighborRefusal, setNeighborFocus } = useNeighborFocus(persisted.neighborFocus ?? "all", contents, activeFacet, selection, !!(edge || bundle));
  const review = useReviewState({
    active: active && (mode === "design" || !!interfaceProvider || !!relationshipContext || !!edge || !!bundle ||
      selection?.kind === "component" || selection?.kind === "part"),
    snapshotId, artifactVersion, contractRevision: interfaceProvider ? verificationSummary?.contractRevision ?? null : revision ?? null,
    interfaceAccess, interfaceProvider: design.scope && mode === "explore" ? interfaceProvider : null,
    relationshipContext, selection, scope, neighborFocus, contracts: design.scope?.contracts,
  });

  // Restore saved working context once on reload (waiting for live contract tree in Design), then reconcile on updates.
  useEffect(() => {
    const waitingForContract =
      mode === "design" && (kind === "verification" || kind === "target") && !contractSnapshot && !contractFailed;
    const waitingForScope = mode === "design" && kind === "verification" && design.loading;
    if (!active || !activeTree || status === "loading" || waitingForContract || waitingForScope) return;
    if (!restoredRef.current) {
      restoredRef.current = true;
      const saved = persisted;
      if (!saved.targetId && !saved.selectionId && !saved.interfaceId && !saved.edgeRef && !saved.relationshipContext) return;
      const resolvedTarget = saved.targetId
        ? (saved.targetId === system.id ? activeTree.root : activeTree.items.get(saved.targetId) ?? null)
        : activeTree.root;
      const fallbackTarget = resolvedTarget ?? activeTree.root;
      const savedView = saved.view ?? view;
      const savedItem = saved.selectionId ? (activeTree.items.get(saved.selectionId) ?? null) : null;
      if (mode === "design" && kind === "verification") {
        // Defer interface/edge checks until `design.scope` matches the restored target and view on the next pass.
        const reconciled = reconcileDesignState({
          tree: activeTree, target: fallbackTarget, scope: activeTree.chain(fallbackTarget.id),
          view: savedView, selection: savedItem, interfaceId: saved.interfaceId ?? null,
          edge: saved.edgeRef ? {
            id: saved.edgeRef.id, source: saved.edgeRef.source, target: saved.edgeRef.target,
            kind: saved.edgeRef.kind, resolution: "declared", scope_class: "internal", origin: "declared", drawn: true,
          } : null,
          designScope: null,
        });
        setState(previous => ({
          ...previous, target: reconciled.target, scope: reconciled.scope, view: reconciled.view,
          requestedView: reconciled.view, selection: reconciled.selection,
          interfaceId: reconciled.interfaceId, edge: reconciled.edge,
          relationshipContext: saved.relationshipContext ?? null,
        }));
        if (reconciled.notice) setReconciliationNotice(reconciled.notice);
      } else if (fallbackTarget.id !== target.id || savedView !== view) {
        setState(previous => ({
          ...beginScope(previous, fallbackTarget, savedView, savedItem, Boolean(saved.relationshipContext)),
          relationshipContext: saved.relationshipContext ?? null,
        }));
      } else if (savedItem || saved.relationshipContext) {
        setState(previous => choose(previous, savedItem, { relationshipContext: saved.relationshipContext ?? null }));
      }
      return;
    }
    if (mode !== "design" || !designTree) return;
    const expectedOwnerId = target.id === system.id ? designTree.root.id : target.id;
    const readyScope =
      !design.loading && design.scope && design.scope.view === view && design.scope.owner.id === expectedOwnerId
        ? design.scope : null;
    const reconciled = reconcileDesignState({
      tree: designTree, target, scope, view, selection, interfaceId, edge, designScope: readyScope,
    });
    if (reconciled.target.id !== target.id || reconciled.view !== view || reconciled.selection !== selection ||
        reconciled.interfaceId !== interfaceId || reconciled.edge !== edge) {
      setState(previous => ({
        ...previous, target: reconciled.target, scope: reconciled.scope, view: reconciled.view,
        requestedView: reconciled.view, selection: reconciled.selection,
        interfaceId: reconciled.interfaceId, edge: reconciled.edge,
      }));
    }
    if (reconciled.notice) setReconciliationNotice(reconciled.notice);
  }, [
    active, activeTree, contractFailed, contractSnapshot, design.loading, design.scope,
    designTree, edge, interfaceId, kind, mode, persisted, scope, selection, status, target, view,
  ]);

  const items = useMemo(() => knownItemsMap(activeTree, response), [activeTree, response]);
  const matchesBundle = useMemo<Workspace["matchesBundle"]>(() => relationshipContext
    ? line => line.relations.some(edge => matchesRelationship(edge, relationshipContext, items, design.scope?.contracts))
    : null, [relationshipContext, items, design.scope?.contracts]);
  useEffect(() => {
    if (!relationshipContext || status === "loading") return;
    if (mode === "design" && design.scope && !design.loading) {
      const dep = findMatchingDependency(design.scope.dependencies, relationshipContext, items, design.scope.contracts);
      if (dep && edge?.id !== dep.edge.id) {
        setState(previous => ({ ...previous, edge: dep.edge, bundle: null }));
      }
    } else if (mode === "explore" && response) {
      const kinds = facets.find(entry => entry.id === activeFacet)?.kinds ?? [];
      const matched = findMatchingMapEdge(response.edges, relationshipContext, items, design.scope?.contracts, kinds);
      if ((matched?.id ?? null) !== (edge?.id ?? null) && !bundle) {
        setState(previous => ({ ...previous, edge: matched }));
      }
    }
  }, [activeFacet, items, bundle, design.loading, design.scope, edge, mode, relationshipContext, response, status]);

  // Persist working context to sessionStorage once initial restoration has completed.
  useEffect(() => {
    if (!restoredRef.current || status === "loading") return;
    savePersistedContext(projectKey, {
      mode, view, facet: chosenFacet, neighborFocus, targetId: target.id,
      selectionId: selection?.id ?? null, interfaceId,
      edgeRef: edge ? { id: edge.id, source: edge.source, target: edge.target, kind: edge.kind } : null,
      relationshipContext: relationshipContext && { ...relationshipContext, focus: undefined },
    });
  }, [chosenFacet, edge, interfaceId, mode, neighborFocus, projectKey, relationshipContext, selection, status, target.id, view]);

  return {
    artifact: kind, revision, verificationSummary, verification, mode, view, tree: activeTree, treeError, scope, response: mode === "explore" ? contents : response, status, error,
    selection, interfaceId, edge, bundle, relationshipContext, matchesBundle, neighborFocus, neighborAnchor, neighborRefusal, review, entity, design, positions,
    back: back && selection?.id === back.to ? back.from : null, interfaceOrigin,
    revealError: revealError && revealError.item === selection?.id ? revealError.text : null,
    reconciliationNotice,
    dismissReconciliationNotice() { setReconciliationNotice(null); },
    facet: activeFacet, relationships, levels,
    hideTests,
    restoreExplore(chain, item, facet, filtered) {
      const owner = chain.at(-1);
      if (!owner || mode !== "explore") return;
      setChoice({ parent: owner.id, facet, files: false });
      setHideTests(filtered);
      setState(previous => filtered === hideTests && previous.status === "ready" && previous.target.id === owner.id
        ? choose(previous, item)
        : beginScope(previous, owner, undefined, item, false, chain));
    },
    open(item) {
      if (mode === "design" && activeTree) {
        const nextView = designOpenView(activeTree, view, item);
        setState(state => nextView ? beginScope(state, item, nextView) : choose(state, item));
        return;
      }
      const target = designTree && item.id === designTree.root.id && tree?.items.has(item.id) === false ? system : item;
      if (canOpenScope(target)) setState(state => beginScope(state, target));
      else setState(state => choose(state, item));
    },
    showResult(item) {
      if (mode === "explore" && neighborFocus !== "all" && response &&
        [...response.items, ...response.groups, ...response.stubs].some(entry => entry.id === item.id))
        return setState(state => choose(state, item));
      if (canOpenScope(item) && mode === "explore") {
        setState(state => beginScope(state, item, undefined, item));
        return;
      }
      if (canOpenScope(item) || !item.parent) {
        this.open(item);
        return;
      }
      const asked = lookup + 1;
      const owner = item.parent;
      setState(startLookup);
      // The reply applies only while the person has chosen and opened nothing else since.
      void fetchItem(owner, snapshotId).then(
        parent => setState(state => finishLookup(state, asked, parent, item)),
        () => setState(state => finishLookup(state, asked, undefined, item)),
      );
    },
    up(index) {
      setState(state => {
        const ancestor = state.scope[index];
        if (!ancestor) return state;
        if (mode === "explore") {
          // Unwrapped Design roots (e.g. component:archkeel) do not exist in Explore's map; route to system.
          const safe = designTree && ancestor.id === designTree.root.id && tree?.items.has(ancestor.id) === false ? system : ancestor;
          return beginScope(state, safe, undefined, state.scope[index + 1] ?? null);
        }
        const view = ancestor.id === activeTree?.root.id || ancestor.id === system.id ? "system" : "components";
        return beginScope(state, ancestor, view);
      });
    },
    setFacet(facet) {
      if (response && (facet === "structure" || relationships.some(entry => entry.id === facet))) setChoice({ parent: response.parent, facet, files });
    },
    setNeighborFocus,
    setView(view) {
      if (mode !== "design" || !activeTree) return;
      setState(state => {
        const owner = viewOwner(view, activeTree, state.scope.at(-1) ?? activeTree.root, state.selection);
        return owner ? beginScope(state, owner, view) : state;
      });
    },
    setMode(next) {
      if (modeRefusal(next, kind)) return;
      if (next === mode) {
        if (next === "explore") {
          setState(state => beginScope(state, system, "system"));
        }
        return;
      }
      setMode(next);
      if (next === "design") {
        const root = (designTree ?? tree)?.root ?? system;
        setState(state => {
          const nextTarget = designTargetForMode(state.target, designTree ?? tree, root, state.scope, state.selection);
          const scoped = beginScope(state, nextTarget.target, nextTarget.view, null, Boolean(state.relationshipContext), (designTree ?? tree)?.chain(nextTarget.target.id));
          return nextTarget.select ? choose(scoped, nextTarget.select) : scoped;
        });
      } else if (next === "explore") {
        setState(state => {
          const nextTarget = exploreTargetForMode(state.target, tree, system, state.scope);
          const exploreScope = exploreScopeForMode(nextTarget, tree, system);
          return beginScope(state, nextTarget, "system", null, Boolean(state.relationshipContext), exploreScope);
        });
      }
    },
    select(item) {
      setState(state => choose(state, item));
    },
    movePosition(page, card, point) {
      const previous = positionsRef.current;
      const next = new Map(previous).set(page, new Map(previous.get(page)).set(card, point));
      positionsRef.current = next;
      setPositions(next);
      savePositionsStore(layoutKey, next);
      onPersistLayout(next, false);
    },
    resetPositions(page) {
      const previous = positionsRef.current;
      const next = page ? new Map(previous) : new Map<string, ReadonlyMap<string, { x: number; y: number }>>();
      if (page) next.delete(page);
      positionsRef.current = next;
      setPositions(next);
      savePositionsStore(layoutKey, next);
      onPersistLayout(next, true);
    },
    getViewport(scopeKey) {
      return viewportsRef.current[scopeKey] ?? null;
    },
    setViewport(scopeKey, viewport) {
      viewportsRef.current = { ...viewportsRef.current, [scopeKey]: viewport };
      savePersistedContext(projectKey, { viewports: { [scopeKey]: viewport } });
    },
    clearViewport(scopeKey) {
      if (!(scopeKey in viewportsRef.current)) return;
      const next = { ...viewportsRef.current };
      delete next[scopeKey];
      viewportsRef.current = next;
      savePersistedContext(projectKey, { viewports: next });
    },
    openDefinition(id) {
      if (selection) setState(state => ({ ...state, reveal: { id, from: selection, definition: true }, revealError: null }));
    },
    openRelated(id) {
      if (selection) setState(state => ({ ...state, reveal: { id, from: selection, definition: false }, revealError: null }));
    },
    goBack() {
      if (back) setState(state => choose(state, back.from));
    },
    returnToInterface() {
      if (mode === "design" && activeTree) setState(state => returnToInterfaceScope(state, activeTree));
    },
    selectInterface(id) {
      setState(state => ({ ...state, interfaceId: id, lastInterfaceId: id ?? state.lastInterfaceId, edge: null, bundle: null, relationshipContext: null }));
    },
    selectEdge(edge) {
      setState(state => {
        if (!edge) return choose(state, null);
        const context = relationshipContextFromEdge(edge, items, design.scope?.contracts, state.target.id);
        return choose(state, null, { edge, relationshipContext: context });
      });
    },
    selectBundle(bundle) {
      setState(state => {
        if (!bundle) return choose(state, null);
        const context = relationshipContextFromBundle(bundle, items, design.scope?.contracts, state.target.id);
        return choose(state, null, { bundle, relationshipContext: context });
      });
    },
    selectRelationship(input) {
      setState(state => {
        const relationshipContext = relationshipContextFromPair(input, items, design.scope?.contracts, state.target.id);
        return choose(state, null, { relationshipContext });
      });
    },
    selectEntity(entity) { setState(state => choose(state, null, { entity })); },
    retry() { setState(state => beginScope(state, state.target)); },
    retryTree, loadTreeChildren,
  };
}
