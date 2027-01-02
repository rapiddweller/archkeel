import { useEffect, useMemo, useRef, useState } from "react";
import type { ContractDocumentSnapshot } from "../design-model/contracts.js";
import type { CardPositions, StudioArtifact, StudioItem } from "../model/studio-model.js";
import type { DescendantsState, FacetId, InterfaceAccessScope, Workspace } from "./contracts.js";
import { fetchItem } from "../api/studio-api.js";
import { publishedRoot, treeMatchesSnapshot, useArchitectureTree } from "./architecture-tree.js";
import { treeFromContract } from "./contract-tree.js";
import {
  collectDeclaredLayoutPositions, createPendingGuard, hasSavedContext, layoutStorageKey, loadPersistedContext,
  loadSavedPositions, nearestValidParent, needsExploreRestoreLookup, projectStorageKey, reconcileDesignState,
  reconcileExploreState, rescanLookupFor, resolveExploreRestore, resolveRescanSelection, restoreDesignSnapshot, savePersistedContext,
  savePositionsStore, type ViewportState,
} from "./context-persistence.js";
export { collectDeclaredLayoutPositions, loadPersistedContext, projectStorageKey, savePersistedContext };
export { loadTheme, saveTheme } from "./browser-storage.js";
export { useExploreHistory } from "./map-scope.js";
export { componentKeyOf } from "./relationship-context.js";
import { designOpenView, modeFor, modeRefusal, viewOwner } from "./design-navigation.js";
import { useDesignData } from "./design-data.js";
import { loadMapScope, useFacetSelection, useMapContents, useTestFilter, useNeighborFocus } from "./map-scope.js";
import { resolveDescendantsState, useScopeDepth } from "./scope-depth.js";
import {
  designTargetForMode, exploreModeTargetSync, exploreScopeForMode, findMatchingDependency,
  knownItemsMap, matchesRelationship, reconcileFacetSelection, relationshipContextFromBundle,
  relationshipContextFromEdge, relationshipContextFromPair, resolveExploreModeTarget,
} from "./relationship-context.js";
import { useReviewState } from "./review-state.js";
import { useVerificationState } from "./verification-state.js";
import {
  applyReveal, beginScope, canOpenScope, choose, facets, failReveal, failScope, finishLookup,
  finishScope, initialScope, loadMapWithAncestorRecovery, readyScopeState, returnToInterfaceScope, startLookup, system,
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
  const restoreGuard = useMemo(() => createPendingGuard(false), []);
  const modeSwitchRef = useRef(0);
  const requestRef = useRef(0);
  const cancelPending = () => { restoreGuard.cancel(); modeSwitchRef.current += 1; };
  const viewportsRef = useRef<Readonly<Record<string, ViewportState>>>(persisted.viewports ?? {});
  const [state, setState] = useState(() => initialScope(persisted.view));
  const { depth, setDepth } = useScopeDepth(persisted.depth, projectKey);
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
  requestRef.current = request;
  const exploreTarget = selection?.kind === "component" || selection?.kind === "part" ? selection : undefined;
  const exploreOwner = relationshipContext?.targetComponentId ?? (selection?.kind === "component" ? selection.id : undefined);
  // Wait for rescan reconciliation before expanding a selection whose parent may have changed or vanished.
  const ensureExplore = mode === "explore" && !(state.preserveSelection && status === "loading");
  const ensureOwner = ensureExplore ? (relationshipContext?.targetComponentId ?? exploreTarget?.parent ?? exploreTarget?.id) : undefined;
  // Only lazily expand tree branches in Explore; Design uses complete designTree from contractSnapshot.
  const { tree, treeError, treeCurrent, treeFailed, loadTreeChildren, retryTree } =
    useArchitectureTree(active, artifactVersion, artifact.identity?.system_name ?? null,
      kind === "discovery" && artifactVersion === handledArtifactVersionRef.current && !state.preserveSelection ? state.response : undefined,
      { eager: (mode === "design" && (kind === "target" || contractFailed)) || (mode === "explore" && depth === "descendants"),
        scope: ensureExplore ? scope : undefined, exploreOwner: ensureOwner });
  const [positions, setPositions] = useState<CardPositions>(() => loadSavedPositions(layoutKey));
  const positionsRef = useRef<CardPositions>(positions);
  positionsRef.current = positions;
  const [reconciliationNotice, setReconciliationNotice] = useState<string | null>(null);
  const refreshMapOnRescanRef = useRef(false);
  const [hideTests, setHideTests] = useTestFilter(kind);
  const { contents, levels, scopeExpansion } = useMapContents(state.response, selection, kind, hideTests);
  const response = mode === "explore" ? (contents ?? state.response) : (levels?.kind === "discovery" ? contents : state.response);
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
  const treeRef = useRef(tree);
  treeRef.current = tree;
  const activeTreeRef = useRef(activeTree);
  activeTreeRef.current = activeTree;
  const rescanTreeSnapshot = state.preserveSelection ? (tree?.snapshot ?? null) : null;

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
        let { page, owner, recovered, notice } = await loadMapWithAncestorRecovery(
          target, state.scope, Boolean(state.recoverExcludedScope && hideTests),
          item => loadMapScope(item, () => current, kind === "discovery", hideTests),
        );
        if (page && mode === "design" && target.id === system.id) {
          owner = publishedRoot(page.items);
          if (owner.id !== system.id) page = await loadMapScope(owner, () => current);
        }
        if (page && current) {
          if (state.preserveSelection && mode === "explore" && !treeMatchesSnapshot(treeRef.current, page.snapshot)) {
            setState(previous => failScope(previous, request, "The architecture tree and map describe different snapshots."));
            return;
          }
          refreshMapOnRescanRef.current = false;
          const completed = page;
          const pendingSel = state.preserveSelection && state.after === null ? state.selection : null;
          const resolvedSel = mode === "explore"
            ? await resolveRescanSelection(pendingSel, completed, activeTreeRef.current, completed.snapshot, fetchItem)
            : null;
          if (!current) return;
          if (notice) setReconciliationNotice(notice);
          setState(previous => {
            const hadPreserve = previous.preserveSelection === true && previous.after === null;
            const prevSelection = previous.selection;
            const finished = finishScope(recovered ? { ...previous, after: null } : previous, request, completed, owner);
            if (!hadPreserve || finished.status !== "ready" || !finished.response) return finished;
            const reconciled = reconcileExploreState({
              response: finished.response, tree: activeTreeRef.current, scope: finished.scope, selection: prevSelection,
              edge: previous.edge, bundle: previous.bundle, entity: previous.entity,
              resolvedSelection: rescanLookupFor(prevSelection, pendingSel, resolvedSel),
            });
            if (reconciled.notice) setReconciliationNotice(reconciled.notice);
            return { ...finished, selection: reconciled.selection, edge: reconciled.edge, bundle: reconciled.bundle, entity: reconciled.entity };
          });
        }
      } catch (error) {
        if (current) {
          setState(previous => {
            if (previous.preserveSelection && previous.target.id !== system.id) {
              const fallback = nearestValidParent(previous.target, previous.scope, activeTreeRef.current, system);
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
    // Key rescan reloads by snapshot identity, not tree reference, so lazy branch loads never restart readScope.
  }, [active, loading, mode, kind, hideTests, mode === "design" ? designSourceTree : null, request, target, state.preserveSelection,
    ...(state.preserveSelection ? [rescanTreeSnapshot, treeCurrent, treeFailed] : [null, null, null])]);

  useEffect(() => {
    if (!reveal) return;
    const { id, from, definition } = reveal;
    const known = !definition && response ? knownItemsMap(null, response).get(id) : undefined;
    const select = (item: StudioItem) => setState(state => applyReveal(state, reveal, item, from.id === id ? null : { from, to: id }));
    const fail = (message: string) => setState(state => failReveal(state, reveal, definition ? definitionFailed : message));
    if (known && !known.stub) return select(known);
    void fetchItem(id, snapshotId).then(
      item => item ? select(item) : fail("The related item is not in this snapshot."),
      () => fail("Could not load the related item."),
    );
  }, [reveal, response, snapshotId]);
  const design = useDesignData({
    artifact: kind, mode, depth, response, scope, tree: mode === "design" ? activeTree : designTree, treeError, view, revision, contractSnapshot,
    exploreOwner,
    verificationSummary, contractIssues, interfaceProvider,
    contractFailed: contractFailed || checkedRevision === null || (!verification.head && !!verification.error),
  });
  const files = levels?.kind === "component" && levels.files;
  const { relationships, chosenFacet, activeFacet } = useFacetSelection(contents, kind, choice, files);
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
    if (!restoreGuard.settled) {
      if (!hasSavedContext(persisted)) { restoreGuard.cancel(); return; }
      const apply = (nextTarget: StudioItem, savedItem: StudioItem | null, notice: string | null = null) => {
        if (notice) setReconciliationNotice(notice);
        const rel = persisted.relationshipContext ?? null;
        if (mode === "design" && kind === "verification") {
          const r = restoreDesignSnapshot(activeTree, nextTarget, persisted, view, savedItem);
          setState(p => ({ ...p, target: r.target, scope: r.scope, view: r.view, requestedView: r.view,
            selection: r.selection, interfaceId: r.interfaceId, edge: r.edge, relationshipContext: rel }));
          if (r.notice) setReconciliationNotice(r.notice);
        } else if (nextTarget.id !== target.id || (persisted.view ?? view) !== view) {
          setState(p => ({ ...beginScope(p, nextTarget, persisted.view ?? view, savedItem, Boolean(rel)), relationshipContext: rel }));
        } else if (savedItem || rel) {
          setState(p => choose(p, savedItem, { relationshipContext: rel }));
        }
      };
      if (mode === "explore" && needsExploreRestoreLookup(activeTree, persisted)) {
        let alive = true;
        const startRequest = requestRef.current;
        const token = restoreGuard.claim();
        void resolveExploreRestore(activeTree, persisted, activeTree.snapshot ?? snapshotId, fetchItem).then(res => {
          if (!alive || !restoreGuard.settle(token) || requestRef.current !== startRequest) return;
          apply(res.target, res.selection, res.notice);
        });
        return () => { alive = false; };
      }
      restoreGuard.cancel();
      const nextTarget = persisted.targetId && persisted.targetId !== system.id
        ? (activeTree.items.get(persisted.targetId) ?? activeTree.root) : activeTree.root;
      apply(nextTarget, persisted.selectionId ? (activeTree.items.get(persisted.selectionId) ?? null) : null);
      return;
    }
    if (mode !== "design" || !designTree) return;
    const expectedOwnerId = target.id === system.id ? designTree.root.id : target.id;
    const readyScope = !design.loading && design.scope?.view === view && design.scope.owner.id === expectedOwnerId ? design.scope : null;
    const reconciled = reconcileDesignState({ tree: designTree, target, scope, view, selection, interfaceId, edge, designScope: readyScope });
    if (reconciled.target.id !== target.id || reconciled.view !== view || reconciled.selection !== selection ||
        reconciled.interfaceId !== interfaceId || reconciled.edge !== edge) {
      setState(p => ({ ...p, target: reconciled.target, scope: reconciled.scope, view: reconciled.view,
        requestedView: reconciled.view, selection: reconciled.selection, interfaceId: reconciled.interfaceId, edge: reconciled.edge }));
    }
    if (reconciled.notice) setReconciliationNotice(reconciled.notice);
  }, [
    active, activeTree, contractFailed, contractSnapshot, design.loading, design.scope,
    designTree, edge, interfaceId, kind, mode, persisted, scope, selection, snapshotId, status, target, view,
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
      const next = reconcileFacetSelection(response.edges, relationshipContext, edge, bundle, items, design.scope?.contracts, kinds);
      if (next.edge !== edge || next.bundle !== bundle || next.context !== relationshipContext) {
        setState(previous => ({ ...previous, edge: next.edge, bundle: next.bundle, relationshipContext: next.context }));
      }
    }
  }, [activeFacet, items, bundle, design.loading, design.scope, edge, mode, relationshipContext, response, status]);

  // Persist working context to sessionStorage once initial restoration has completed.
  useEffect(() => {
    if (!restoreGuard.settled || status === "loading") return;
    savePersistedContext(projectKey, {
      mode, view, facet: chosenFacet, neighborFocus, targetId: target.id,
      selectionId: selection?.id ?? null, interfaceId,
      edgeRef: edge ? { id: edge.id, source: edge.source, target: edge.target, kind: edge.kind } : null,
      relationshipContext: relationshipContext && { ...relationshipContext, focus: undefined },
    });
  }, [chosenFacet, edge, interfaceId, mode, neighborFocus, projectKey, relationshipContext, selection, status, target.id, view]);

  const descendantsOwnerId = response?.parent ?? target.id;
  const descendantsOwner = response?.scope_chain.find(item => item.id === descendantsOwnerId)
    ?? activeTree?.items.get(descendantsOwnerId) ?? (descendantsOwnerId === target.id ? target : undefined);
  const descendants = useMemo<DescendantsState | undefined>(() => resolveDescendantsState({
    depth, mode, files, ownerId: descendantsOwnerId, ownerKind: descendantsOwner?.kind,
    responseSnapshot: snapshotId, tree: activeTree, treeCurrent, treeFailed, treeError, retryTree,
  }), [depth, mode, files, descendantsOwnerId, descendantsOwner?.kind, snapshotId, activeTree, treeCurrent, treeFailed, treeError, retryTree]);
  return {
    artifact: kind, revision, verificationSummary, verification, mode, depth, setDepth, descendants, view, tree: activeTree, treeError, scope, response: mode === "explore" ? contents : response, status, error,
    selection, interfaceId, edge, bundle, relationshipContext, matchesBundle, neighborFocus, neighborAnchor, neighborRefusal, review, entity, design, positions,
    back: back && selection?.id === back.to ? back.from : null, interfaceOrigin,
    revealError: revealError && revealError.item === selection?.id ? revealError.text : null,
    reconciliationNotice,
    dismissReconciliationNotice() { setReconciliationNotice(null); },
    facet: activeFacet, relationships, levels,
    hideTests, scopeExpansion, navigationVersion: () => modeSwitchRef.current,
    restoreExplore(chain, item, facet, filtered, nextFiles = false) {
      const owner = chain.at(-1);
      if (!owner || mode !== "explore") return;
      cancelPending();
      setChoice({ parent: owner.id, facet, files: kind === "discovery" ? false : nextFiles });
      setHideTests(filtered);
      setState(previous => filtered === hideTests && previous.status === "ready" && previous.target.id === owner.id
        ? choose(previous, item)
        : { ...beginScope(previous, owner, undefined, item, false, chain), recoverExcludedScope: filtered });
    },
    open(item) {
      cancelPending();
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
      cancelPending();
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
      cancelPending();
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
      cancelPending();
      setState(state => {
        const owner = viewOwner(view, activeTree, state.scope.at(-1) ?? activeTree.root, state.selection);
        return owner ? beginScope(state, owner, view) : state;
      });
    },
    setMode(next) {
      if (modeRefusal(next, kind)) return;
      cancelPending();
      if (next === mode) {
        if (next === "explore") setState(state => beginScope(state, system, "system"));
        return;
      }
      const token = modeSwitchRef.current;
      if (next === "design") {
        setMode(next);
        const root = (designTree ?? tree)?.root ?? system;
        setState(state => {
          const nextTarget = designTargetForMode(state.target, designTree ?? tree, root, state.scope, state.selection);
          const scoped = beginScope(state, nextTarget.target, nextTarget.view, null, Boolean(state.relationshipContext), (designTree ?? tree)?.chain(nextTarget.target.id));
          return nextTarget.select ? choose(scoped, nextTarget.select) : scoped;
        });
      } else if (next === "explore") {
        const startRequest = requestRef.current;
        const apply = (nextTarget: StudioItem) => {
          setMode(next);
          setState(state => beginScope(state, nextTarget, "system", null, Boolean(state.relationshipContext), exploreScopeForMode(nextTarget, tree, system)));
        };
        const direct = exploreModeTargetSync(tree, target, scope, system);
        if (direct) { apply(direct); return; }
        void resolveExploreModeTarget(target, tree, system, scope, tree?.snapshot ?? snapshotId, fetchItem).then(nextTarget => {
          if (modeSwitchRef.current === token && requestRef.current === startRequest) apply(nextTarget);
        });
      }
    },
    select(item) { cancelPending(); setState(state => choose(state, item)); },
    movePosition(page, card, point) {
      const previous = positionsRef.current;
      const next = new Map(previous).set(page, new Map(previous.get(page)).set(card, point));
      positionsRef.current = next;
      setPositions(next);
      savePositionsStore(layoutKey, next);
      if (!page.startsWith("explore:")) onPersistLayout(next, false);
    },
    resetPositions(page, persist = true) {
      const previous = positionsRef.current;
      const next = page ? new Map(previous) : new Map<string, ReadonlyMap<string, { x: number; y: number }>>();
      if (page) next.delete(page);
      positionsRef.current = next;
      setPositions(next);
      savePositionsStore(layoutKey, next);
      if (persist && !page?.startsWith("explore:")) onPersistLayout(next, true);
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
      if (selection) { cancelPending(); setState(state => ({ ...state, reveal: { id, from: selection, definition: true }, revealError: null })); }
    },
    openRelated(id) {
      if (selection) { cancelPending(); setState(state => ({ ...state, reveal: { id, from: selection, definition: false }, revealError: null })); }
    },
    goBack() {
      if (back) { cancelPending(); setState(state => choose(state, back.from, { back: back.previous ?? null })); }
    },
    returnToInterface() {
      cancelPending();
      if (mode === "design" && activeTree) setState(state => returnToInterfaceScope(state, activeTree));
    },
    selectInterface(id) { cancelPending(); setState(state => ({ ...state, interfaceId: id, lastInterfaceId: id ?? state.lastInterfaceId, edge: null, bundle: null, relationshipContext: null })); },
    selectEdge(edge) { cancelPending(); setState(state => {
        if (!edge) return choose(state, null);
        return choose(state, null, { edge, relationshipContext: relationshipContextFromEdge(edge, items, design.scope?.contracts, state.target.id) });
    }); },
    selectBundle(bundle) { cancelPending(); setState(state => {
        if (!bundle) return choose(state, null);
        return choose(state, null, { bundle, relationshipContext: relationshipContextFromBundle(bundle, items, design.scope?.contracts, state.target.id) });
    }); },
    selectRelationship(input) { cancelPending(); setState(state => choose(state, null, { relationshipContext: relationshipContextFromPair(input, items, design.scope?.contracts, state.target.id) })); },
    selectEntity(entity) { cancelPending(); setState(state => choose(state, null, { entity })); },
    retry() { cancelPending(); setState(state => beginScope(state, state.target)); },
    retryTree, loadTreeChildren,
  };
}
