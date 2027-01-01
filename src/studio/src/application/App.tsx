import { CopyMcp } from "./CopyMcp.js";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { DesignInspector, ContractJsonView } from "../inspector/design/DesignInspector.js";
import { Inspector, InterfaceAccesses, useOperationEvidence, RelationshipReview, sourceForLeaf } from "../inspector/index.js";
import { Whiteboard } from "../whiteboard/index.js";
import { Atlas, type AtlasView } from "../atlas/Atlas.js";
import { fetchArtifact, rescanViews, type ScanProgress } from "../api/studio-api.js";
import type { ArtifactKind, StudioArtifact, StudioItem } from "../model/studio-model.js";
import { ArchitectureTree } from "../shell/ArchitectureTree.js";
import { DesignCanvas } from "../shell/DesignCanvas.js";
import { InspectorPanel, type InspectorTab } from "../shell/InspectorPanel.js";
import { ActivityButton, ChangesView, RevisionNotice } from "./ChangesView.js";
import { ContractEditor } from "./ContractEditor.js";
import { useContractDraft, type ContractDraft } from "./useContractDraft.js";
import { ScopeBar } from "../shell/ScopeBar.js";
import { StoryScreen } from "../story/StoryScreen.js";
import { useStory } from "../story/use-story.js";
import type { InterfaceAccessScope, StudioMode, Workspace } from "../workspace/contracts.js";
import { modeFor, modeRefusal, modes } from "../workspace/design-navigation.js";
import { Search } from "./Search.js";
import { DraftContract, ExploreControls, ExportButton, InspectModule, LiveRefreshButton, StudioBrand, StudioStart, TestPaths, ThemeButton } from "./StudioControls.js";
import { VerificationPanel } from "./VerificationPanel.js";
import { Limitations } from "./Limitations.js";
import { useDesignAuthoring, useVerificationDrawerFocus } from "./studio-hooks.js";
import { signatureEnforcement, violatingPairs, type VerdictWord } from "../model/verification-model.js";
import { ViolationContext } from "../workspace/violation-context.js";
import { canOpenScope, system } from "../workspace/workspace-state.js";
import {
  collectDeclaredLayoutPositions, loadPersistedContext, loadTheme, projectStorageKey, savePersistedContext, saveTheme, useExploreHistory, useWorkspace,
} from "../workspace/workspace.js";
type ArtifactRequest =
  | { status: "loading"; retry?: boolean }
  | { status: "ready"; artifact: StudioArtifact }
  | { status: "error"; message: string };
export function App() {
  const [request, setRequest] = useState<ArtifactRequest>({ status: "loading" });
  const [progress, setProgress] = useState<ScanProgress | null>(null);
  const [artifactVersion, setArtifactVersion] = useState(0);
  const [tab, setTab] = useState<InspectorTab>("inspector");
  const [activeMode, setActiveMode] = useState<StudioMode | null>(null);
  const [manualRescanning, setManualRescanning] = useState(false);
  const [rescanError, setRescanError] = useState<string | null>(null);
  const artifactEpochRef = useRef(0);
  const artifactReady = request.status === "ready" ? request.artifact : null;
  const projectKey = artifactReady ? projectStorageKey(artifactReady) : null;
  const savedPrefs = useMemo(
    () => (projectKey ? loadPersistedContext(projectKey) : null),
    [projectKey],
  );
  const artifactKind = artifactReady ? artifactReady.kind : null;
  const savedMode = savedPrefs?.mode && artifactKind && !modeRefusal(savedPrefs.mode, artifactKind)
    ? savedPrefs.mode : null;
  const resolvedMode = activeMode ?? savedMode ?? (artifactKind ? modeFor(artifactKind) : null);
  const contractNeeded =
    tab === "edit" || tab === "changes" || resolvedMode === "design" || artifactKind === "target";
  const waitForLayoutRef = useRef<() => Promise<void>>(() => Promise.resolve());
  const runRescan = useCallback(async (kind: "rescan" | "compiler-facts" = "rescan") => {
    const epoch = ++artifactEpochRef.current;
    await waitForLayoutRef.current();
    await rescanViews(kind).catch(async (error: unknown) => { setRequest({ status: "ready", artifact: await fetchArtifact() }); throw error; }); // The refusal can change the reason on the page.
    const nextArtifact = await fetchArtifact();
    if (epoch !== artifactEpochRef.current) return;
    setRequest({ status: "ready", artifact: nextArtifact });
    setArtifactVersion(previous => previous + 1);
  }, []);
  const onPersisted = artifactKind === "verification" && resolvedMode === "design" ? undefined : runRescan;
  const onExternalApplied = artifactKind === "target" ? runRescan : undefined;
  const draft = useContractDraft(onPersisted, contractNeeded, onExternalApplied);
  waitForLayoutRef.current = draft.waitForLayout;
  const restoredAppPrefsRef = useRef<string | null>(null);
  useEffect(() => {
    if (!projectKey || restoredAppPrefsRef.current === projectKey) return;
    restoredAppPrefsRef.current = projectKey;
    const saved = savedPrefs ?? loadPersistedContext(projectKey);
    if (savedMode) setActiveMode(previous => previous ?? savedMode);
    if (saved.tab) setTab(saved.tab);
    if (typeof saved.liveRefresh === "boolean") draft.setLiveRefresh(saved.liveRefresh);
  }, [projectKey, savedPrefs, savedMode, draft]);

  useEffect(() => {
    if (!projectKey || restoredAppPrefsRef.current !== projectKey) return;
    savePersistedContext(projectKey, { tab, liveRefresh: draft.liveRefresh });
  }, [projectKey, tab, draft.liveRefresh]);
  const reloadContract = useCallback(async () => {
    const reloaded = await draft.reload();
    if (reloaded && artifactKind === "target") {
      // Target rescan re-projects the contract tree without scanning source.
      await runRescan();
    }
  }, [draft, artifactKind, runRescan]);
  const rescanExplicit = useCallback(async (kind: "rescan" | "compiler-facts" = "rescan") => {
    if (manualRescanning) return;
    setManualRescanning(true); setRescanError(null);
    try { await runRescan(kind); }
    catch (error) { setRescanError(error instanceof Error ? error.message : "The scan failed."); }
    finally { setManualRescanning(false); }
  }, [manualRescanning, runRescan]);
  useEffect(() => {
    if (request.status !== "loading") return;
    const controller = new AbortController();
    const epoch = ++artifactEpochRef.current;
    void fetchArtifact(setProgress, controller.signal, request.retry).then(
      artifact => { if (!controller.signal.aborted && epoch === artifactEpochRef.current) setRequest({ status: "ready", artifact }); },
      (error: unknown) => {
        if (!controller.signal.aborted && epoch === artifactEpochRef.current) setRequest({
          status: "error", message: error instanceof Error ? error.message : "The artifact request failed.",
        });
      },
    );
    return () => controller.abort();
  }, [request]);

  if (request.status === "ready") {
    return <Studio artifact={request.artifact} artifactVersion={artifactVersion} projectKey={projectKey!}
      draft={draft} tab={tab} onTab={setTab}
      onModeChange={setActiveMode} onReloadContract={reloadContract}
      onRescanSource={rescanExplicit} rescanError={rescanError} rescanning={manualRescanning || draft.rescan.phase === "running"} />;
  }
  return <StudioStart theme={loadTheme()} progress={progress} error={request.status === "error" ? request.message : null}
    retry={() => { setProgress(null); setRequest({ status: "loading", retry: true }); }} />;
}

const kindLabel: Record<ArtifactKind, string> = {
  target: "Target", discovery: "Discovery", verification: "Verification",
};

function Studio({ artifact, artifactVersion, projectKey, draft: contractDraft, tab, onTab, onModeChange, onReloadContract, onRescanSource, rescanError, rescanning }: {
  artifact: StudioArtifact;
  artifactVersion: number;
  projectKey: string;
  draft: ContractDraft;
  tab: InspectorTab;
  onTab(next: InspectorTab): void;
  onModeChange(mode: StudioMode): void;
  onReloadContract(): Promise<void>;
  onRescanSource(kind?: "rescan" | "compiler-facts"): Promise<void>;
  rescanError: string | null;
  rescanning: boolean;
}) {
  const [initialStory] = useState(() => artifact.kind === "target" ? null : new URLSearchParams(location.search).get("story"));
  const initialPrefs = useMemo(() => loadPersistedContext(projectKey), [projectKey]);
  const [theme, setTheme] = useState(loadTheme);
  const compact = window.matchMedia("(max-width: 740px)").matches;
  const [showTree, setShowTree] = useState(() => !compact && !!initialPrefs.showTree);
  const [showInspector, setShowInspector] = useState(() => !compact && !!initialPrefs.showInspector);
  const [moreOpen, setMoreOpen] = useState(false);
  const [detail, setDetail] = useState<{
    provider: string; component?: string; definition?: string; access?: InterfaceAccessScope;
  } | null>(null);
  const [verificationOpen, setVerificationOpen] = useState(() => initialPrefs.verificationOpen ?? false);
  const [verificationVerdict, setVerificationVerdict] = useState<VerdictWord | "">(() => initialPrefs.verificationVerdict ?? "");
  const story = useStory(initialStory);
  const storyActive = story.screen !== null;
  useEffect(() => {
    savePersistedContext(projectKey, { showTree, showInspector, verificationOpen, verificationVerdict });
  }, [projectKey, showTree, showInspector, verificationOpen, verificationVerdict]);

  const contractSnapshot = useMemo(() => (
    contractDraft.tree ? {
      revision: contractDraft.tree.revision,
      architectureRevision: contractDraft.tree.architecture_revision,
      documents: contractDraft.tree.documents,
    } : null
  ), [contractDraft.tree]);

  const persistLayoutCallback = useCallback((
    nextPositions: Parameters<typeof collectDeclaredLayoutPositions>[0],
    reset = false,
  ) => {
    if (!contractDraft.tree || contractDraft.liveStatus === "syncing" || contractDraft.draft.length > 0) return;
    const declaredIds = new Set(Object.values(contractDraft.tree.documents).map(doc => doc.id));
    const layoutPlaces = collectDeclaredLayoutPositions(nextPositions, declaredIds);
    if (layoutPlaces.length > 0 || reset) void contractDraft.persistLayout(layoutPlaces);
  }, [contractDraft]);

  const workspace = useWorkspace({
    artifact, active: !storyActive, contractSnapshot, checkedRevision: contractDraft.checkedRevision, rescanning, artifactVersion,
    onPersistLayout: persistLayoutCallback, contractFailed: contractDraft.loadError !== null,
    interfaceProvider: detail?.provider ?? null, interfaceAccess: detail?.access ?? null,
    contractIssues: contractDraft.tree?.issues ?? [],
  });
  function selectEntity(entity: Workspace["entity"]) {
    workspace.selectEntity(entity);
    onTab("inspector");
    setShowInspector(Boolean(entity));
  }
  const dependency = workspace.relationships.find(entry => entry.count) ?? workspace.relationships[0];
  const verification = workspace.verification.head;
  const violations = useMemo(
    () => verification ? violatingPairs(verification, workspace.verification.rows.findings) : new Set<string>(),
    [verification, workspace.verification.rows.findings],
  );
  const enforcement = useMemo(
    () => signatureEnforcement(verification, workspace.verification.rows),
    [verification, workspace.verification.rows],
  );
  const { mode, response, scope, status, error, facet, selection, edge, bundle, design } = workspace;
  const { atlas, setAtlas, presentation, exploreView } = useExploreHistory<AtlasView>(workspace, !storyActive && !rescanning);
  const target = mode === "design";
  const kind = kindLabel[artifact.kind];
  const coverage = response?.coverage;
  const observedOnly = coverage?.observed_only === true;
  const verified = artifact.kind === "verification" && !observedOnly;

  useEffect(() => { onModeChange(mode); }, [mode, onModeChange]);
  const { ensureLoaded } = contractDraft;
  useEffect(() => {
    if (verified && !target && workspace.tree) ensureLoaded();
  }, [verified, target, workspace.tree, ensureLoaded]);

  const liveRevision = (
    contractDraft.tree?.architecture_revision ?? contractDraft.tree?.revision ?? artifact.contract_revision
  )?.replace(/^sha256:/, "").slice(0, 8) ?? null;
  const identity = artifact.identity;
  const sourceCommit = identity?.git_head ? `${identity.git_head.slice(0, 8)}${identity.dirty ? " (dirty)" : ""}` : null;
  const contractDigest = identity?.contract_digest?.replace(/^[a-z0-9]+:/, "").slice(0, 8) ?? null;
  const evaluatedRevision = workspace.verificationSummary?.contractRevision ?? null;
  const snapshotHistorical = verified && workspace.verificationSummary?.kind === "historical";
  const exploreInterfaces = !target && detail !== null;
  useEffect(() => { setDetail(null); }, [mode, response?.snapshot, response?.parent, selection?.id, edge?.id, bundle?.source.id, bundle?.target.id, bundle?.kind]);
  const [focusChange, setFocusChange] = useState<{ id: string }>();
  function showChanges() { onTab("changes"); setShowInspector(true); setShowTree(false); }
  function inspectModule(id: string, close?: () => void) {
    return <InspectModule key={id} id={id} workspace={workspace} onInspect={() => {
      close?.(); setAtlas(null); showDetail(null);
    }} />;
  }
  function showChange(id: string) {
    const item = workspace.tree?.items.get(id);
    if (!item) return;
    const parent = item.parent && workspace.tree?.items.get(item.parent);
    if (parent && !designScope?.members.some(member => member.id === id)) workspace.open(parent);
    selectComponent(id);
    setFocusChange({ id });
  }

  const incomplete = !target && response && (coverage?.complete !== true || coverage.truncated === true);
  const activeError = target ? error ?? workspace.treeError ?? design.error ?? (!design.scope ? contractDraft.loadError : null) : error;
  const loading = status === "loading" || (target && design.loading);
  const scopeState = activeError ? "partial" : loading ? "loading" : "complete";
  const designScope = design.scope;
  const exploreViewportKey = `explore:${response?.parent}:${facet}${workspace.levels?.files ? ":modules" : ""}`;
  const activeViewportKey = designScope
    ? `${mode}:${designScope.owner.id}:${designScope.view}`
    : response ? exploreViewportKey : null;
  const { viewportRestoreKey, openVerification, changeVerificationOpen, measurementsOpen, setMeasurementsOpen, gapRequest } =
    useVerificationDrawerFocus({
      verificationOpen, setVerificationOpen, setVerificationVerdict, activeViewportKey, workspace,
    });
  const selectedId = exploreInterfaces ? detail.component ?? detail.provider : selection?.id ?? (edge ? null : designScope?.owner.id ?? null);
  const operations = useOperationEvidence(exploreInterfaces && !detail.access && response && evaluatedRevision ? {
    snapshot: response.snapshot, revision: evaluatedRevision, provider: detail.provider.replace(/^component:/, ""),
  } : null, workspace.review.data, workspace.review.status === "loading");
  const selectedInterfaceId = exploreInterfaces ? detail.definition : workspace.interfaceId;
  function showDetail(next: typeof detail) {
    setDetail(next); onTab("inspector"); setShowInspector(true);
  }
  function selectComponent(id: string | null) {
    if (exploreInterfaces) showDetail({ provider: detail.provider, component: id ?? detail.provider });
    else workspace.select(id ? workspace.tree?.items.get(id) ?? null : null);
  }
  function selectInterface(id: string | null) {
    if (exploreInterfaces) showDetail({ provider: detail.provider, definition: id ?? undefined });
    else workspace.selectInterface(id);
  }
  function resetLayout(page: string) {
    workspace.resetPositions(page);
    if (activeViewportKey) workspace.clearViewport(activeViewportKey);
  }
  const targetLabel = artifact.kind === "verification"
    ? `Design (declared intent) · ${liveRevision ? `contract rev ${liveRevision} · ` : ""}snapshot ${response ? response.snapshot.slice(0, 8) : "loaded"}${snapshotHistorical ? " (stale/historical)" : ""}`
    : `Target · ${liveRevision ? `contract revision ${liveRevision} · ` : ""}not verified`;

  const authoring = useDesignAuthoring(contractDraft, onTab, setShowInspector);

  function open(item: StudioItem) {
    setDetail(null);
    if (!target && ((item.module && !item.has_children) || item.id === response?.parent)) {
      workspace.select(item); onTab("inspector"); setShowInspector(true); return;
    }
    workspace.open(item);
    if (!target) setShowInspector(!canOpenScope(item));
  }

  useEffect(() => {
    if (!storyActive) return;
    setMoreOpen(false);
    changeVerificationOpen(false);
  }, [storyActive]);

  const inspect: Workspace["selectRelationship"] = input => {
    workspace.selectRelationship(input);
    showDetail(null);
  };

  function showMode(next: Workspace["mode"]) {
    workspace.setMode(next);
    story.close();
    if (next === "design") {
      if (contractDraft.tree !== null) void contractDraft.checkRevision();
    } else if (next === "explore") {
      setShowInspector(false);
    }
    setMoreOpen(false);
    changeVerificationOpen(false);
  }

  const pair = workspace.relationshipContext;
  return <ViolationContext.Provider value={violations}><div className="studio-shell" data-theme={theme} data-relationship-workspace={!target && !exploreInterfaces && facet !== "structure"} data-tree-open={showTree} data-context-open={target || showInspector}>
    <header className="studio-top">
      <StudioBrand />
      <div className="studio-mode" role="group" aria-label="Studio mode">
        {modes.map(({ id, label }) => {
          const refusal = modeRefusal(id, artifact.kind);
          return <span key={id} className="studio-mode-option" tabIndex={refusal ? 0 : undefined}
            aria-describedby={refusal ? `mode-${id}-reason` : undefined}>
            <button id={`mode-${id}`} type="button" aria-pressed={!storyActive && mode === id}
              className="studio-control" disabled={refusal !== null} title={refusal ?? undefined}
              onClick={() => showMode(id)}>{label}</button>
            {refusal ? <span id={`mode-${id}-reason`} className="studio-mode-reason" role="tooltip">{refusal}</span> : null}
          </span>;
        })}
        <button type="button" id="story" className="studio-control" aria-pressed={storyActive} hidden={artifact.kind === "target"}
          onClick={() => story.openLibrary(storyActive ? undefined : selection?.id ?? null)}>Scenarios</button>
      </div>
      <span className="studio-artifact" id="artifact-banner" title={targetLabel} hidden={!target || storyActive}>{targetLabel}</span>
      {!storyActive && <TestPaths workspace={workspace} />}<div className="studio-provenance" hidden={target}>
        <span className="studio-artifact" id="overview" hidden={target} title={response?.snapshot}>
          {kind}{response ? ` · snapshot ${response.snapshot.slice(0, 8)}` : ""}
        </span>
        <span className="studio-artifact" id="provenance" hidden={target}
          title={identity?.parts.map(part => `${part.part ?? "part"}: ${part.git_head?.slice(0, 8) ?? "no commit"}, inputs ${part.source_digest?.slice(0, 8) ?? "no digest"}`).join("\n")}>
          source commit {sourceCommit ?? "not published"} · contract digest {contractDigest ?? "not published"}
        </span>
      </div>
      {target && !storyActive ? <>
        <ActivityButton draft={contractDraft} open={showChanges} />
        <LiveRefreshButton draft={contractDraft} />
        <button type="button" id="studio-check-revision" className="studio-control"
          title="Check whether the contract changed on disk"
          onClick={() => void contractDraft.checkRevision(true)}>Check revision</button>
        <button type="button" id="studio-reload-design" className="studio-control"
          disabled={contractDraft.busy}
          title="Reload contract from disk without scanning source"
          onClick={() => void onReloadContract()}>Reload</button>
        {snapshotHistorical && contractDraft.liveStatus !== "syncing" ? <button type="button" id="studio-rescan-source" className="studio-control"
          disabled={rescanning} onClick={() => void onRescanSource()}>
          {rescanning ? "Rescanning…" : "Rescan source"}
        </button> : null}
        <ExportButton text={design.exported} refusal={design.exportRefusal} />
      </> : null}
      {verified && !storyActive ? <button type="button" className="studio-control" disabled={rescanning}
        title="Cargo can run build scripts when collecting compiler facts."
        onClick={() => { if (window.confirm("Collect compiler facts? Cargo can run build scripts.")) void onRescanSource("compiler-facts"); }}>Collect compiler facts</button> : null}
      {rescanError ? <span role="alert">{rescanError}</span> : null}
      <ThemeButton theme={theme} change={next => { setTheme(next); saveTheme(next); setMoreOpen(false); }} />
      <details className="studio-more" id="studio-more" open={moreOpen}
        onBlur={event => { if (!event.currentTarget.contains(event.relatedTarget)) setMoreOpen(false); }}
        onKeyDown={event => { if (event.key === "Escape") setMoreOpen(false); }}>
        <summary onClick={event => {
          event.preventDefault();
          setMoreOpen(!moreOpen);
        }}>More</summary>
        <div className="studio-more-items" tabIndex={-1}>
          <span>Snapshot: {response?.snapshot ?? "not published"}</span>
          <span>Source commit: {identity?.git_head ?? "not published"}</span>
          <span>Contract digest: {identity?.contract_digest ?? "not published"}</span>
        </div>
      </details>
    </header>
    <RevisionNotice draft={contractDraft} reload={onReloadContract} />
    <main className="studio-main" hidden={storyActive}>
      {atlas && !target && response ? <Atlas key={response.snapshot} snapshot={response.snapshot} hideTests={workspace.hideTests} view={atlas} change={setAtlas} close={() => setAtlas(null)}
        selectedId={selection?.id} explore={inspectModule} /> : <>
      <ScopeBar workspace={workspace} designScope={target ? designScope : null}
        verificationOpen={verificationOpen} verificationVerdict={verificationVerdict}
        onSelectVerification={openVerification} measurementsOpen={measurementsOpen}
        onMeasurementsOpenChange={setMeasurementsOpen} noVerdictReason={artifact.noVerdictReason} rescanning={rescanning} onRescan={onRescanSource} draftContract={<DraftContract key={artifact.noVerdictReason} rescan={onRescanSource} rescanning={rescanning} />}>
        {target ? null : <>
          <ExploreControls inspectModule={inspectModule} onSurface={item => { workspace.select(item); showDetail(null); }}
            onInspect={inspect} onVerify={trigger => openVerification("", trigger)}
            onScenarios={() => story.openLibrary(selection?.id ?? null)} workspace={workspace} observedOnly={observedOnly} interfaces={exploreInterfaces} onAtlas={() => setAtlas({})}
            onMap={() => { setDetail(null); setShowInspector(Boolean(selection)); }}
            onInterfaces={provider => { setDetail({ provider }); onTab("inspector"); setShowInspector(!compact); }} />
          {response && <Search hideTests={workspace.hideTests} snapshot={response.snapshot} key={`${response.snapshot}:${response.parent}:${workspace.hideTests}`} parent={response.scope_truncated ? response.parent : undefined}
            onOpen={open} onSelect={item => { setDetail(null); workspace.showResult(item); setShowInspector(true); }} />}
        </>}
        <button type="button" id="tree-toggle" className="studio-context-toggle" aria-pressed={showTree}
          aria-controls="architecture-tree" onClick={() => { setShowTree(!showTree); setShowInspector(false); }}>Browse</button>
        <button type="button" id="inspector-toggle" className="studio-context-toggle" aria-pressed={showInspector}
          aria-controls="selection-details" onClick={() => { setShowInspector(!showInspector); setShowTree(false); }}>Inspector</button>
      </ScopeBar>
      {workspace.reconciliationNotice ? <div id="studio-reconcile-notice" className="studio-reconcile-notice" role="status">
        <span>{workspace.reconciliationNotice}</span>
        <button type="button" id="studio-reconcile-dismiss" onClick={workspace.dismissReconciliationNotice}>Dismiss</button>
      </div> : null}
      <p id="architecture-notice" role="status" data-scope-state={scopeState}>
        {!activeError && loading ? "Loading scope…" : null}
        {error ? <>{error} <button type="button" onClick={workspace.retry}>Retry</button></> : null}
        {design.error || design.contractError ? <>
          {design.error} {design.contractError} <button type="button" onClick={design.retry}>Retry design data</button>
        </> : null}
        {target && contractDraft.loadError ? <>
          {contractDraft.loadError} <button type="button" onClick={() => void onReloadContract()}>Retry contract</button>
        </> : null}
        {incomplete && <details className="studio-coverage"><summary>Incomplete snapshot</summary>
          <span>Snapshot coverage incomplete or unknown; connections may be missing.</span>
          {coverage?.gaps?.map((gap,i) => <span key={i}>{gap}</span>)}</details>}
        {response?.scope_truncated && response.module_total != null
          ? ` ${response.module_total.toLocaleString()} indexed modules · Search this scope to find any module.` : null}
      </p>
      <div className="studio-work-area" onKeyDown={event => {
          if (event.key !== "Escape" || event.defaultPrevented) return;
          if (exploreInterfaces) setDetail(null);
          else if (showInspector) setShowInspector(false);
          else if (showTree) setShowTree(false);
          else if (scope.length > 1) workspace.up(scope.length - 2);
      }}>
        <ArchitectureTree workspace={workspace} context={designScope?.context ?? []} kind={kind}
          revision={liveRevision} hiddenOnSmallScreen={!showTree} />
        <section aria-label="Architecture diagram" className="studio-whiteboard" aria-busy={loading}>
          {exploreInterfaces && !designScope ? <p role="status">No matching evaluated interface. Return to Architecture or rescan the project.</p>
            : target || exploreInterfaces ? <DesignCanvas key={activeViewportKey}
            dropped={design.dropped} authoring={target ? authoring : undefined} board={designScope && {
              changes: target ? contractDraft.change : null, focusChange,
              scope: designScope, selectedId, selectedInterfaceId, onSelectInterface: selectInterface,
              onSelect: selectComponent, onOpenComponent: open,
              onSelectDependency: dependency => workspace.selectEdge(dependency.edge),
              operationStatus: operations?.status,
              positions: workspace.positions, onMove: workspace.movePosition,
              viewport: activeViewportKey ? workspace.getViewport(activeViewportKey) : null, viewportRestoreKey,
              onViewportChange: vp => { if (activeViewportKey) workspace.setViewport(activeViewportKey, vp); },
              onAutoArrange: resetLayout, onResetLayout: resetLayout,
            }} />
            : response ? ((facet === "structure" ? sourceForLeaf(response, dependency && (() => workspace.setFacet(dependency.id))) : null) ?? <Whiteboard key={`${response.snapshot}:${response.parent}`} response={response}
              artifact={artifact.kind} presentation={presentation} levels={workspace.levels} depth={workspace.depth} descendants={workspace.descendants} facet={facet} selectedId={selection?.id ?? null}
              edge={edge} bundle={bundle} matchesBundle={workspace.matchesBundle}
              neighborFocus={workspace.neighborFocus} neighborAnchor={workspace.neighborAnchor} onNeighborFocusChange={workspace.setNeighborFocus}
              hideTests={workspace.hideTests} onIncludeTests={artifact.kind === "discovery" ? () => workspace.restoreExplore(scope.length ? scope : [system], selection, facet, false) : undefined} entity={workspace.entity} onSelectEntity={selectEntity}
              onSelect={item => { setDetail(null); workspace.select(item); onTab("inspector"); setShowInspector(Boolean(item)); }} onOpen={open}
              onSelectEdge={edge => { setDetail(null); workspace.selectEdge(edge); setShowInspector(true); }}
              onSelectBundle={next => { setDetail(null); workspace.selectBundle(next); setShowInspector(true); }}
              positions={workspace.positions} onMove={workspace.movePosition} onResetPositions={page => workspace.resetPositions(page, false)}
              scopeExpansion={workspace.scopeExpansion} exploreView={exploreView}
              getViewport={() => workspace.getViewport(exploreViewportKey)} viewportRestoreKey={viewportRestoreKey}
              onViewportChange={vp => workspace.setViewport(exploreViewportKey, vp)} />) : null}
        </section>
        <InspectorPanel treeOpen={showTree} design={target} tab={tab} onTab={onTab} hiddenOnSmallScreen={!showInspector}
          inspector={target || exploreInterfaces ? designScope ? <>
            {exploreInterfaces && <div className="studio-interface-origin">
              Evaluated contract · declared interfaces
              {!detail.access && <div>Sites = granted accesses · ! = findings</div>}
            </div>}
            {exploreInterfaces && detail.access ? <>
              <button type="button" onClick={() => setDetail({ ...detail, access: undefined })}>Back to interface</button>
              <InterfaceAccesses scope={detail.access} review={workspace.review} />
            </> : <DesignInspector scope={designScope} selectedId={selectedId} selectedInterfaceId={selectedInterfaceId}
              onSelect={selectComponent} onSelectInterface={selectInterface}
              selectedDependency={target ? designScope.dependencies.find(dependency => dependency.edge.id === edge?.id) ?? null : null}
              artifact={target ? artifact.kind : undefined} review={target ? workspace.review : undefined}
              onShowAccess={exploreInterfaces && response && evaluatedRevision ? (provider, consumer) =>
                setDetail({ ...detail, access: { provider: provider.replace(/^component:/, ""),
                  consumer: consumer?.replace(/^component:/, "") ?? null, snapshot: response.snapshot, revision: evaluatedRevision } }) : undefined}
              operationEvidence={operations?.detail} />}
            {target && (workspace.relationshipContext || edge) ? <RelationshipReview review={workspace.review} mode="pair"
              focus={workspace.relationshipContext?.focus} snapshot={response?.snapshot} /> : null}
          </> : null : response ? <>
            {pair?.consumer && pair.provider && <CopyMcp name="relationship_review"
              args={{snapshot: response.snapshot, consumer: pair.consumer, provider: pair.provider, compact: true}} label="Copy pair call" />}
            <Inspector item={selection} edge={edge} bundle={bundle}
              relationshipContext={workspace.relationshipContext} review={workspace.review}
              entity={workspace.entity} artifact={artifact.kind}
              response={response} onOpen={open} onSelect={workspace.select} onSelectEntity={selectEntity}
              backTo={workspace.back} revealError={workspace.revealError}
              onOpenDefinition={workspace.openDefinition} onOpenRelated={workspace.openRelated} onBack={workspace.goBack} />
            <Limitations key={response.snapshot} snapshot={response.snapshot} /></> : null}
          contract={designScope ? <ContractJsonView scope={designScope} selectedId={selectedId} /> : null}
          edit={<ContractEditor draft={contractDraft} hint={selection?.name ?? null} enforcement={enforcement} />}
          changes={<ChangesView draft={contractDraft} snapshot={workspace.verificationSummary?.snapshot} show={target ? showChange : undefined} />} pending={contractDraft.draft.length} />
      </div>
      </>}
      <VerificationPanel gapRequest={gapRequest} available={verified} verification={workspace.verification}
        summary={workspace.verificationSummary} rescanning={rescanning}
        open={verificationOpen} onOpenChange={changeVerificationOpen}
        verdict={verificationVerdict} onVerdictChange={setVerificationVerdict}
        onSelect={item => { setDetail(null); workspace.showResult(item); setShowInspector(true); }} onOpen={open}
        onActivateRelationship={inspect} />
      <footer className="studio-footer">
        <span className="studio-status-kind">● {kind}</span>
        {liveRevision ? <span title={contractDraft.tree?.revision ?? artifact.contract_revision}>Contract revision {liveRevision}</span> : null}
        {target ? <span>{artifact.kind === "verification" ? (snapshotHistorical ? "Verification snapshot stale (historical)" : "Declared intent · switch to Explore for measured snapshot") : "No verification"}</span> : null}
        <span className="studio-status-hint">Select a component · double-click to drill down</span>
      </footer>
    </main>
    {story.error && !storyActive ? <p id="story-startup-error" role="alert">{story.error.text} {story.error.retry ?
      <button type="button" onClick={story.error.retry}>Retry Story</button> : null}</p> : null}
    <StoryScreen story={story} handoff={story.screen?.kind === "story" && story.screen.story.snapshot &&
      <CopyMcp name="story_read" args={{id: story.screen.story.id, snapshot: story.screen.story.snapshot}} label="Copy story call" />} />
  </div></ViolationContext.Provider>;
}
