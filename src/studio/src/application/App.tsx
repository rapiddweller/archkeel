import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { DesignInspector, ContractJsonView, ExploreInterfaces } from "../inspector/design/DesignInspector.js";
import { Inspector, InterfaceAccesses, OperationEvidence, RelationshipReview, sourceForLeaf } from "../inspector/index.js";
import { Whiteboard } from "../whiteboard/index.js";
import { fetchArtifact, rescanViews } from "../api/studio-api.js";
import type { ArtifactKind, StudioArtifact, StudioItem } from "../model/studio-model.js";
import { ArchitectureTree } from "../shell/ArchitectureTree.js";
import { DesignCanvas, exploreInterfaceDiagram } from "../shell/DesignCanvas.js";
import { InspectorPanel } from "../shell/InspectorPanel.js";
import { ChangesView } from "./ChangesView.js";
import { ContractEditor } from "./ContractEditor.js";
import { useContractDraft, type ContractDraft } from "./useContractDraft.js";
import type { InspectorTab } from "../shell/InspectorPanel.js";
import { ScopeBar } from "../shell/ScopeBar.js";
import { StoryScreen } from "../story/StoryScreen.js";
import { useStory } from "../story/use-story.js";
import type { InterfaceAccessScope, StudioMode, Workspace } from "../workspace/contracts.js";
import { modeFor, modeRefusal, modes } from "../workspace/design-navigation.js";
import { Search } from "./Search.js";
import { ExploreControls, ExportButton, LiveRefreshButton, StudioBrand } from "./StudioControls.js";
import { VerificationPanel } from "./VerificationPanel.js";
import { useDesignAuthoring, useVerificationDrawerFocus } from "./studio-hooks.js";
import { signatureEnforcement, violatingPairs, type VerdictWord } from "../model/verification-model.js";
import { ViolationContext } from "../workspace/violation-context.js";
import { canOpenScope } from "../workspace/workspace-state.js";
import {
  collectDeclaredLayoutPositions, loadPersistedContext, projectStorageKey, savePersistedContext, useExploreInterfaceScope, useWorkspace,
} from "../workspace/workspace.js";
type ArtifactRequest =
  | { status: "loading" }
  | { status: "ready"; artifact: StudioArtifact }
  | { status: "error"; message: string };
export function App() {
  const [request, setRequest] = useState<ArtifactRequest>({ status: "loading" });
  const [artifactVersion, setArtifactVersion] = useState(0);
  const [tab, setTab] = useState<InspectorTab>("inspector");
  const [activeMode, setActiveMode] = useState<StudioMode | null>(null);
  const [manualRescanning, setManualRescanning] = useState(false);
  const artifactEpochRef = useRef(0);
  const artifactReady = request.status === "ready" ? request.artifact : null;
  const projectKey = useMemo(
    () => (artifactReady ? projectStorageKey(artifactReady) : null),
    [artifactReady],
  );
  const savedPrefs = useMemo(
    () => (projectKey ? loadPersistedContext(projectKey) : null),
    [projectKey],
  );
  const artifactKind = artifactReady ? artifactReady.kind : null;
  // Seed initial mode from persisted per-project context so reloading in Design fetches the live contract immediately.
  const savedMode = savedPrefs?.mode && artifactKind && !modeRefusal(savedPrefs.mode, artifactKind)
    ? savedPrefs.mode : null;
  const resolvedMode = activeMode ?? savedMode ?? (artifactKind ? modeFor(artifactKind) : null);
  // Explore can show interface names only after matching the evaluated contract revision.
  const contractNeeded =
    tab === "edit" || tab === "changes" || resolvedMode === "design" || artifactKind === "target" || artifactKind === "verification";
  const waitForLayoutRef = useRef<() => Promise<void>>(() => Promise.resolve());
  const runRescan = useCallback(async () => {
    const epoch = ++artifactEpochRef.current;
    await waitForLayoutRef.current();
    await rescanViews();
    const nextArtifact = await fetchArtifact();
    if (epoch !== artifactEpochRef.current) return;
    setRequest({ status: "ready", artifact: nextArtifact });
    setArtifactVersion(previous => previous + 1);
  }, []);

  // In Design mode on a Verification snapshot, saving updates the live ContractTree without running a source scan;
  // Target mode re-projects instantly via `prepare_target`, and Explore mode rescans source to refresh verdicts.
  const onPersisted = useMemo(
    () => (artifactKind === "verification" && resolvedMode === "design" ? undefined : runRescan),
    [artifactKind, resolvedMode, runRescan],
  );
  // Auto-applied external edits in Target mode re-project Target views (no source scan);
  // in Verification Design mode, ContractTree updates live without rescanning source.
  const onExternalApplied = useMemo(
    () => (artifactKind === "target" ? runRescan : undefined),
    [artifactKind, runRescan],
  );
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

  const rescanExplicit = useCallback(async () => {
    if (manualRescanning) return;
    setManualRescanning(true);
    try { await runRescan(); }
    finally { setManualRescanning(false); }
  }, [manualRescanning, runRescan]);

  useEffect(() => {
    if (request.status !== "loading") return;
    let active = true;
    const epoch = ++artifactEpochRef.current;
    void fetchArtifact().then(
      artifact => { if (active && epoch === artifactEpochRef.current) setRequest({ status: "ready", artifact }); },
      (error: unknown) => {
        if (active && epoch === artifactEpochRef.current) setRequest({
          status: "error", message: error instanceof Error ? error.message : "The artifact request failed.",
        });
      },
    );
    return () => { active = false; };
  }, [request]);

  if (request.status === "ready") {
    return <Studio artifact={request.artifact} artifactVersion={artifactVersion} projectKey={projectKey!}
      draft={draft} tab={tab} onTab={setTab}
      onModeChange={setActiveMode} onReloadContract={reloadContract}
      onRescanSource={rescanExplicit} rescanning={manualRescanning || draft.rescan.phase === "running"} />;
  }
  return <main>
    <h1>ArchKeel Studio</h1>
    {request.status === "loading" ? <p role="status">Loading artifact…</p>
      : <p role="alert">{request.message} <button type="button" onClick={() => setRequest({ status: "loading" })}>Retry</button></p>}
  </main>;
}

const kindLabel: Record<ArtifactKind, string> = {
  target: "Target", discovery: "Discovery", verification: "Verification",
};

function Studio({ artifact, artifactVersion, projectKey, draft: contractDraft, tab, onTab, onModeChange, onReloadContract, onRescanSource, rescanning }: {
  artifact: StudioArtifact;
  artifactVersion: number;
  projectKey: string;
  draft: ContractDraft;
  tab: InspectorTab;
  onTab(next: InspectorTab): void;
  onModeChange(mode: StudioMode): void;
  onReloadContract(): Promise<void>;
  onRescanSource(): Promise<void>;
  rescanning: boolean;
}) {
  const [initialStory] = useState(() => artifact.kind === "target" ? null : new URLSearchParams(location.search).get("story"));
  const initialPrefs = useMemo(() => loadPersistedContext(projectKey), [projectKey]);
  // The theme is state of this component and an attribute of the shell. Nothing writes to the document.
  const [theme, setTheme] = useState<"dark" | "light">(() => initialPrefs.theme ?? "dark");
  const compact = window.matchMedia("(max-width: 740px)").matches;
  const [showTree, setShowTree] = useState(() => !compact && !!initialPrefs.showTree);
  const [showInspector, setShowInspector] = useState(() => !compact && !!initialPrefs.showInspector);
  const [moreOpen, setMoreOpen] = useState(false);
  const [exploreInterfaces, setExploreInterfaces] = useState(false);
  const [interfaceAccess, setInterfaceAccess] = useState<InterfaceAccessScope | null>(null);
  const [verificationOpen, setVerificationOpen] = useState(() => initialPrefs.verificationOpen ?? false);
  const [verificationVerdict, setVerificationVerdict] = useState<VerdictWord | "">(() => initialPrefs.verificationVerdict ?? "");
  const story = useStory(initialStory);
  const storyActive = story.screen !== null;

  useEffect(() => {
    savePersistedContext(projectKey, { theme, showTree, showInspector, verificationOpen, verificationVerdict });
  }, [projectKey, theme, showTree, showInspector, verificationOpen, verificationVerdict]);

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
    if (!contractDraft.tree || contractDraft.draft.length > 0) return;
    const declaredIds = new Set(Object.values(contractDraft.tree.documents).map(doc => doc.id));
    const layoutPlaces = collectDeclaredLayoutPositions(nextPositions, declaredIds);
    if (layoutPlaces.length > 0 || reset) void contractDraft.persistLayout(layoutPlaces);
  }, [contractDraft]);

  const workspace = useWorkspace({
    artifact, active: !storyActive, contractSnapshot, rescanning, artifactVersion,
    onPersistLayout: persistLayoutCallback, contractFailed: contractDraft.loadError !== null,
    interfaceAccess: exploreInterfaces ? interfaceAccess : null,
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
  const target = mode === "design";
  const kind = kindLabel[artifact.kind];
  const coverage = response?.coverage;
  const observedOnly = coverage?.observed_only === true;
  const verified = artifact.kind === "verification" && !observedOnly;

  useEffect(() => { onModeChange(mode); }, [mode, onModeChange]);

  const liveRevision = (
    contractDraft.tree?.architecture_revision ?? contractDraft.tree?.revision ?? artifact.contract_revision
  )?.replace(/^sha256:/, "").slice(0, 8) ?? null;
  // What the scan measured, as the overview publishes it. A value that it does not state reads "not published".
  const identity = artifact.identity;
  const sourceCommit = identity?.git_head ? `${identity.git_head.slice(0, 8)}${identity.dirty ? " (dirty)" : ""}` : null;
  const contractDigest = identity?.contract_digest?.replace(/^[a-z0-9]+:/, "").slice(0, 8) ?? null;
  const evaluatedRevision = workspace.verificationSummary?.contractRevision ?? null;
  const liveArchRevision = contractDraft.tree?.architecture_revision ?? null;
  const snapshotHistorical = verified && liveArchRevision !== null && evaluatedRevision !== null && liveArchRevision !== evaluatedRevision;
  const exploreInterfaceScope = useExploreInterfaceScope({ snapshot: contractSnapshot ?? null, tree: workspace.tree,
    owner: (workspace.relationshipContext?.targetComponentId ? workspace.tree?.items.get(workspace.relationshipContext.targetComponentId) : null)
      ?? (selection?.kind === "component" ? selection : [...scope].reverse().find(item =>
        item.kind === "component" || item.kind === "system")), live: liveArchRevision,
    evaluated: evaluatedRevision, issues: contractDraft.tree?.issues ?? [], verified });
  const interfaceUnavailable = !verified ? "Evaluated contract interfaces are unavailable for this snapshot."
    : contractDraft.loadError ? `Contract could not be loaded: ${contractDraft.loadError}`
    : !contractDraft.tree ? "Loading contract…"
    : !selection && scope.at(-1)?.kind !== "component" ? "Select a component to see its declared interfaces."
    : "Evaluated contract interfaces are unavailable. Check the contract and its evaluated revision.";
  useEffect(() => { setExploreInterfaces(false); }, [mode, response?.snapshot, response?.parent, selection?.id, edge?.id, bundle?.source.id, bundle?.target.id, bundle?.kind]);
  const externalChange = contractDraft.tree !== null && contractDraft.onDisk !== null && contractDraft.onDisk !== contractDraft.tree.revision;

  const incomplete = !target && response && (coverage?.complete !== true || coverage.truncated === true);
  const activeError = target ? error ?? workspace.treeError ?? design.error ?? (!design.scope ? contractDraft.loadError : null) : error;
  const loading = status === "loading" || (target && design.loading);
  const scopeState = activeError ? "partial" : loading ? "loading" : "complete";
  const designScope = design.scope;
  const exploreViewportKey = `explore:${response?.parent}:${facet}${workspace.levels?.files ? ":modules" : ""}`;
  const activeViewportKey = target && designScope
    ? `design:${designScope.owner.id}:${designScope.view}`
    : response ? exploreViewportKey : null;
  const { viewportRestoreKey, openVerification } = useVerificationDrawerFocus({
    verificationOpen, setVerificationOpen, setVerificationVerdict, activeViewportKey, workspace,
  });
  const selectedId = selection?.id ?? (edge ? null : designScope?.owner.id ?? null);
  const targetLabel = artifact.kind === "verification"
    ? `Design (declared intent) · ${liveRevision ? `contract rev ${liveRevision} · ` : ""}snapshot ${response ? response.snapshot.slice(0, 8) : "loaded"}${snapshotHistorical ? " (stale/historical)" : ""}`
    : `Target · ${liveRevision ? `contract revision ${liveRevision} · ` : ""}not verified`;

  const authoring = useDesignAuthoring(contractDraft, onTab, setShowInspector);

  function open(item: StudioItem) {
    setExploreInterfaces(false);
    if (!target && ((item.module && !item.has_children) || item.id === response?.parent)) {
      workspace.select(item); onTab("inspector"); setShowInspector(true); return;
    }
    workspace.open(item);
    if (!target) setShowInspector(!canOpenScope(item));
  }

  useEffect(() => {
    if (!storyActive) return;
    setMoreOpen(false);
    setVerificationOpen(false);
  }, [storyActive]);

  function showMode(next: Workspace["mode"]) {
    workspace.setMode(next);
    story.close();
    if (next === "design") {
      if (contractDraft.tree !== null) void contractDraft.checkRevision();
    } else if (next === "explore") {
      setShowInspector(false);
    }
    setMoreOpen(false);
    setVerificationOpen(false);
  }

  return <ViolationContext.Provider value={violations}><div className="studio-shell" data-theme={theme} data-interface-workspace={!target && exploreInterfaces} data-relationship-workspace={!target && !exploreInterfaces && facet !== "structure"} data-tree-open={showTree} data-context-open={target || showInspector}>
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
      </div>
          <button type="button" id="story" hidden={target} aria-pressed={storyActive}
            onClick={() => story.openLibrary(storyActive ? undefined : selection?.id ?? null)}>Scenarios</button>
      <span className="studio-artifact" id="artifact-banner" hidden={!target}>{targetLabel}</span>
      <div className="studio-provenance" hidden={target}>
        <span className="studio-artifact" id="overview" hidden={target} title={response?.snapshot}>
          {kind}{response ? ` · snapshot ${response.snapshot.slice(0, 8)}` : ""}
        </span>
        <span className="studio-artifact" id="provenance" hidden={target}
          title={identity?.parts.map(part => `${part.part ?? "part"}: ${part.git_head?.slice(0, 8) ?? "no commit"}, inputs ${part.source_digest?.slice(0, 8) ?? "no digest"}`).join("\n")}>
          source commit {sourceCommit ?? "not published"} · contract digest {contractDigest ?? "not published"}
        </span>
      </div>
      {target ? <>
        <LiveRefreshButton draft={contractDraft} />
        <button type="button" id="studio-check-revision" className="studio-control"
          title="Check whether the contract changed on disk"
          onClick={() => void contractDraft.checkRevision(true)}>Check revision</button>
        <button type="button" id="studio-reload-design" className="studio-control"
          disabled={contractDraft.busy}
          title="Reload contract from disk without scanning source"
          onClick={() => void onReloadContract()}>Reload</button>
        {snapshotHistorical ? <button type="button" id="studio-rescan-source" className="studio-control"
          disabled={rescanning} onClick={() => void onRescanSource()}>
          {rescanning ? "Rescanning…" : "Rescan source"}
        </button> : null}
        <ExportButton text={design.exported} refusal={design.exportRefusal} />
      </> : null}
      <details className="studio-more" id="studio-more" open={moreOpen}>
        <summary onClick={event => {
          // Synchronous controlled toggle avoids the native <details> async toggle race during re-renders.
          event.preventDefault();
          setMoreOpen(!moreOpen);
        }}>More</summary>
        <div className="studio-more-items">
          <button type="button" id="theme" onClick={() => { setTheme(theme === "dark" ? "light" : "dark"); setMoreOpen(false); }}
            aria-label={theme === "dark" ? "Switch to light theme" : "Switch to dark theme"}>
            {theme === "dark" ? "Light theme" : "Dark theme"}
          </button>
        </div>
      </details>
    </header>
    {externalChange && contractDraft.tree && contractDraft.onDisk ? <div id="studio-revision-banner"
      className="studio-revision-banner" role="alert">
      <span>
        Contract changed on disk: loaded <code title={contractDraft.tree.revision}>{contractDraft.tree.revision.slice(0, 12)}</code>
        {" → "}on disk <code title={contractDraft.onDisk}>{contractDraft.onDisk.slice(0, 12)}</code>.
        {contractDraft.draft.length > 0
          ? ` Your ${contractDraft.draft.length} pending ${contractDraft.draft.length === 1 ? "edit is" : "edits are"} kept; saving against the old revision is refused.`
          : " Reload to refresh Design views without a source scan."}
      </span>
      <button type="button" id="studio-reload-contract" disabled={contractDraft.busy}
        onClick={() => void onReloadContract()}>Reload contract</button>
    </div> : null}
    <main className="studio-main" hidden={storyActive}>
      <ScopeBar workspace={workspace} designScope={designScope}
        verificationOpen={verificationOpen} verificationVerdict={verificationVerdict}
        onSelectVerification={openVerification}>
        {target ? null : <>
          <ExploreControls workspace={workspace} observedOnly={observedOnly} interfaces={exploreInterfaces} declared={exploreInterfaceScope?.interfaces}
            onMap={() => { setExploreInterfaces(false); setShowInspector(Boolean(selection)); }}
            onInterfaces={() => { setInterfaceAccess(null); setExploreInterfaces(true); onTab("inspector"); setShowInspector(true); }} />
          <Search snapshot={response?.snapshot} key={`${response?.snapshot}:${response?.parent}`} parent={response?.scope_truncated ? response.parent : undefined}
            onOpen={open} onSelect={item => { setExploreInterfaces(false); workspace.showResult(item); setShowInspector(true); }} />
        </>}
        <button type="button" id="tree-toggle" className="studio-context-toggle" aria-pressed={showTree}
          aria-controls="architecture-tree" onClick={() => { setShowTree(!showTree); setShowInspector(false); }}>Browse</button>
        <button type="button" id="inspector-toggle" hidden={exploreInterfaces} className="studio-context-toggle" aria-pressed={showInspector}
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
          <span>Snapshot coverage incomplete or unknown; connections may be missing.</span></details>}
        {response?.scope_truncated && response.module_total != null
          ? ` ${response.module_total.toLocaleString()} indexed modules · Search this scope to find any module.` : null}
      </p>
      <div className="studio-work-area" onKeyDown={event => {
          if (event.key !== "Escape" || event.defaultPrevented) return;
          if (exploreInterfaces) setExploreInterfaces(false);
          else if (showInspector) setShowInspector(false);
          else if (showTree) setShowTree(false);
          else if (scope.length > 1) workspace.up(scope.length - 2);
      }}>
        <ArchitectureTree workspace={workspace} context={designScope?.context ?? []} kind={kind}
          revision={liveRevision} hiddenOnSmallScreen={!showTree} />
        <section aria-label="Architecture diagram" className="studio-whiteboard" aria-busy={loading}>
          {target ? <DesignCanvas key={designScope ? `${designScope.owner.id}:${designScope.view}` : undefined}
            dropped={design.dropped} authoring={authoring} board={designScope && {
              scope: designScope, selectedId, selectedInterfaceId: workspace.interfaceId,
              onSelectInterface: workspace.selectInterface,
              onSelect: id => workspace.select(id ? workspace.tree?.items.get(id) ?? null : null),
              onOpenComponent: open,
              onSelectDependency: dependency => workspace.selectEdge(dependency.edge),
              positions: workspace.positions, onMove: workspace.movePosition,
              viewport: workspace.getViewport(`design:${designScope.owner.id}:${designScope.view}`),
              viewportRestoreKey,
              onViewportChange: vp => workspace.setViewport(`design:${designScope.owner.id}:${designScope.view}`, vp),
              onAutoArrange: page => {
                workspace.resetPositions(page);
                workspace.clearViewport(`design:${designScope.owner.id}:${designScope.view}`);
              },
              onResetLayout: page => {
                workspace.resetPositions(page);
                workspace.clearViewport(`design:${designScope.owner.id}:${designScope.view}`);
              },
            }} />
            : response ? ((facet === "structure" ? sourceForLeaf(response, dependency && (() => workspace.setFacet(dependency.id))) : null) ?? <Whiteboard key={`${response.snapshot}:${response.parent}`} response={response}
              artifact={artifact.kind} levels={workspace.levels} facet={facet} selectedId={selection?.id ?? null}
              edge={edge} bundle={bundle} relationshipContext={workspace.relationshipContext}
              neighborFocus={workspace.neighborFocus} neighborAnchor={workspace.neighborAnchor} entity={workspace.entity} onSelectEntity={selectEntity}
              onSelect={item => { setExploreInterfaces(false); workspace.select(item); onTab("inspector"); setShowInspector(Boolean(item)); }}
              onOpen={open}
              onSelectEdge={edge => { setExploreInterfaces(false); workspace.selectEdge(edge); setShowInspector(true); }}
              onSelectBundle={next => { setExploreInterfaces(false); workspace.selectBundle(next); setShowInspector(true); }}
              positions={workspace.positions} onMove={workspace.movePosition}
              getViewport={() => workspace.getViewport(exploreViewportKey)}
              viewportRestoreKey={viewportRestoreKey}
              onViewportChange={vp => workspace.setViewport(exploreViewportKey, vp)} />) : null}
        </section>
        <InspectorPanel treeOpen={showTree} design={target} tab={tab} onTab={onTab} hiddenOnSmallScreen={!showInspector}
          inspector={target ? designScope ? <>
            <DesignInspector scope={designScope} selectedId={selectedId}
              selectedInterfaceId={workspace.interfaceId} onSelectInterface={workspace.selectInterface}
              selectedDependency={designScope.dependencies.find(dependency => dependency.edge.id === edge?.id) ?? null}
              artifact={artifact.kind} review={workspace.review}
              onSelect={id => workspace.select(workspace.tree?.items.get(id) ?? null)} />
            {(workspace.relationshipContext || edge) ? <RelationshipReview review={workspace.review} mode="pair" /> : null}
          </> : null
            : exploreInterfaces ? <ExploreInterfaces scope={exploreInterfaceScope} unavailable={interfaceUnavailable}
              accessPanel={interfaceAccess && <InterfaceAccesses scope={interfaceAccess} review={workspace.review} />}
              onCloseAccess={() => setInterfaceAccess(null)} onShowAccess={(provider, consumer) => {
                if (response && evaluatedRevision) setInterfaceAccess({ provider: provider.replace(/^component:/, ""),
                  consumer: consumer?.replace(/^component:/, "") ?? null, snapshot: response.snapshot, revision: evaluatedRevision });
              }}
              renderDiagram={exploreInterfaceDiagram(workspace, open)} operationEvidence={(provider, interfaceName, operation) => response ? <OperationEvidence
                key={`${response.snapshot}:${evaluatedRevision}:${provider}:${interfaceName}:${operation}`} snapshot={response.snapshot}
                revision={evaluatedRevision} provider={provider} interfaceName={interfaceName} operation={operation} /> : null}
              onClose={() => { setExploreInterfaces(false); setShowInspector(Boolean(selection)); }} onSelect={id => workspace.select(workspace.tree?.items.get(id) ?? null)} /> : response ? <Inspector item={selection} edge={edge} bundle={bundle}
              relationshipContext={workspace.relationshipContext} review={workspace.review}
              entity={workspace.entity} artifact={artifact.kind}
              response={response} onOpen={open} onSelect={workspace.select} onSelectEntity={selectEntity}
              backTo={workspace.back} revealError={workspace.revealError}
              onOpenDefinition={workspace.openDefinition} onOpenRelated={workspace.openRelated} onBack={workspace.goBack} /> : null}
          contract={designScope ? <ContractJsonView scope={designScope} selectedId={selectedId} /> : null}
          edit={<ContractEditor draft={contractDraft} hint={selection?.name ?? null} enforcement={enforcement} />}
          changes={<ChangesView draft={contractDraft} />} pending={contractDraft.draft.length} />
      </div>
      <VerificationPanel available={verified} verification={workspace.verification}
        loadedRevision={contractDraft.tree?.architecture_revision ?? null} rescanning={rescanning}
        open={verificationOpen} onOpenChange={setVerificationOpen}
        verdict={verificationVerdict} onVerdictChange={setVerificationVerdict}
        onSelect={item => { setExploreInterfaces(false); workspace.showResult(item); setShowInspector(true); }} onOpen={open}
        onActivateRelationship={({ consumer, provider, sourceElement, targetElement }) => {
          workspace.selectRelationship({
            sourceId: sourceElement ?? (consumer ? `component:${consumer}` : ""),
            targetId: targetElement ?? (provider ? `component:${provider}` : null),
            sourceComponentId: sourceElement ?? (consumer ? `component:${consumer}` : null),
            targetComponentId: targetElement ?? (provider ? `component:${provider}` : null),
            consumer: consumer ?? "",
            provider: provider ?? "",
            scopeId: workspace.scope.at(-1)?.id ?? null,
          });
          setShowInspector(true);
        }}
        onDependency={(from, to) => {
          const found = response?.edges.find(candidate => candidate.source === from && candidate.target === to);
          if (!found) return false;
          workspace.selectEdge(found);
          setShowInspector(true);
          return true;
        }} />
      <footer className="studio-footer">
        <span className="studio-status-kind">● {kind}</span>
        {liveRevision ? <span title={contractDraft.tree?.revision ?? artifact.contract_revision}>Contract revision {liveRevision}</span> : null}
        {target ? <span>{artifact.kind === "verification" ? (snapshotHistorical ? "Verification snapshot stale (historical)" : "Declared intent · switch to Explore for measured snapshot") : "No verification"}</span> : null}
        <span className="studio-status-hint">Select a component · double-click to drill down</span>
      </footer>
    </main>
    {story.error && !storyActive ? <p id="story-startup-error" role="alert">{story.error.text} {story.error.retry ?
      <button type="button" onClick={story.error.retry}>Retry Story</button> : null}</p> : null}
    <StoryScreen story={story} />
  </div></ViolationContext.Provider>;
}
