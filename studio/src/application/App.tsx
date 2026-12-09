import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { DesignInspector, ContractJsonView } from "../inspector/design/DesignInspector.js";
import { Inspector } from "../inspector/index.js";
import { Whiteboard } from "../whiteboard/index.js";
import { fetchArtifact, rescanViews } from "../api/studio-api.js";
import type { ArtifactKind, StudioArtifact, StudioItem } from "../model/studio-model.js";
import { ArchitectureTree } from "../shell/ArchitectureTree.js";
import { DesignCanvas } from "../shell/DesignCanvas.js";
import { InspectorPanel } from "../shell/InspectorPanel.js";
import { ChangesView } from "./ChangesView.js";
import { ContractEditor } from "./ContractEditor.js";
import { useContractDraft, type ContractDraft } from "./useContractDraft.js";
import type { InspectorTab } from "../shell/InspectorPanel.js";
import { ScopeBar } from "../shell/ScopeBar.js";
import { StoryScreen } from "../story/StoryScreen.js";
import { useStory } from "../story/use-story.js";
import type { Workspace } from "../workspace/contracts.js";
import { modeRefusal, modes } from "../workspace/design-navigation.js";
import { Search } from "./Search.js";
import { RulesPanel } from "./RulesPanel.js";
import { VerificationPanel } from "./VerificationPanel.js";
import { signatureEnforcement, violatingPairs } from "../model/verification-model.js";
import { ViolationContext } from "../workspace/violation-context.js";
import { canOpenScope, facetRefusal, facets } from "../workspace/workspace-state.js";
import { useWorkspace } from "../workspace/workspace.js";

type ArtifactRequest =
  | { status: "loading" }
  | { status: "ready"; artifact: StudioArtifact }
  | { status: "error"; message: string };

export function App() {
  const [request, setRequest] = useState<ArtifactRequest>({ status: "loading" });
  const [round, setRound] = useState(0);
  const [tab, setTab] = useState<InspectorTab>("inspector");
  // Defer reading the contract tree until the Edit/Changes tabs or Target/Design mode need it.
  const contractNeeded =
    tab === "edit" || tab === "changes" || (request.status === "ready" && request.artifact.kind === "target");
  // After a save the server scans the saved revision again; the views are then fetched anew and Studio mounts again.
  const draft = useContractDraft(useCallback(async () => {
    await rescanViews();
    setRequest({ status: "ready", artifact: await fetchArtifact() });
    setRound(previous => previous + 1);
  }, []), contractNeeded);

  useEffect(() => {
    if (request.status !== "loading") return;
    let active = true;
    void fetchArtifact().then(
      artifact => { if (active) setRequest({ status: "ready", artifact }); },
      (error: unknown) => {
        if (active) setRequest({
          status: "error", message: error instanceof Error ? error.message : "The artifact request failed.",
        });
      },
    );
    return () => { active = false; };
  }, [request]);

  if (request.status === "ready") return <Studio key={round} artifact={request.artifact} draft={draft} tab={tab} onTab={setTab} />;
  return <main>
    <h1>ArchKeel Studio</h1>
    {request.status === "loading" ? <p role="status">Loading artifact…</p>
      : <p role="alert">{request.message} <button type="button" onClick={() => setRequest({ status: "loading" })}>Retry</button></p>}
  </main>;
}

const kindLabel: Record<ArtifactKind, string> = {
  target: "Target", discovery: "Discovery", verification: "Verification",
};

// The download link is a rendered element, so the button only asks it to click.
function ExportButton({ text, refusal }: { text: string | null; refusal: string }) {
  const link = useRef<HTMLAnchorElement>(null);
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    if (text === null) return;
    const next = URL.createObjectURL(new Blob([text], { type: "application/json" }));
    setUrl(next);
    return () => {
      URL.revokeObjectURL(next);
      setUrl(null);
    };
  }, [text]);
  return <>
    <button type="button" className="studio-control studio-export" disabled={text === null}
      title={text === null ? refusal : undefined} onClick={() => link.current?.click()}>Export contract tree</button>
    {url ? <a ref={link} href={url} download="archkeel-contract-tree.json" hidden tabIndex={-1}>Contract tree</a> : null}
  </>;
}

function Studio({ artifact, draft: contractDraft, tab, onTab }: {
  artifact: StudioArtifact; draft: ContractDraft; tab: InspectorTab; onTab(next: InspectorTab): void;
}) {
  const [initialStory] = useState(() => artifact.kind === "target" ? null : new URLSearchParams(location.search).get("story"));
  // The theme is state of this component and an attribute of the shell. Nothing writes to the document.
  const [theme, setTheme] = useState<"dark" | "light">("dark");
  const [showTree, setShowTree] = useState(false);
  const [showInspector, setShowInspector] = useState(false);
  const [moreOpen, setMoreOpen] = useState(false);
  const [rulesOpen, setRulesOpen] = useState(false);
  const story = useStory(initialStory);
  const storyActive = story.screen !== null;
  const workspace = useWorkspace(artifact, !storyActive);
  const verification = workspace.verification.head;
  const violations = useMemo(() => verification ? violatingPairs(verification) : new Set<string>(), [verification]);
  const { mode, response, scope, status, error, facet, selection, edge, bundle, design } = workspace;
  const target = mode === "design";
  const kind = kindLabel[artifact.kind];
  const coverage = response?.coverage;
  const observedOnly = coverage?.observed_only === true;
  const verified = artifact.kind === "verification" && !observedOnly;
  const revision = artifact.contract_revision?.replace(/^[a-z0-9]+:/, "").slice(0, 8) ?? null;
  // What the scan measured, as the overview publishes it. A value that it does not state reads "not published".
  const identity = artifact.identity;
  const sourceCommit = identity?.git_head ? `${identity.git_head.slice(0, 8)}${identity.dirty ? " (dirty)" : ""}` : null;
  const contractDigest = identity?.contract_digest?.replace(/^[a-z0-9]+:/, "").slice(0, 8) ?? null;
  const incomplete = !target && response && (coverage?.complete !== true || coverage.truncated === true);
  const activeError = target ? error ?? workspace.treeError ?? design.error : error;
  const loading = status === "loading" || (target && design.loading);
  const scopeState = activeError ? "partial" : loading ? "loading" : "complete";
  const designScope = design.scope;
  const selectedId = selection?.id ?? (edge ? null : designScope?.owner.id ?? null);
  const targetLabel = `Target · ${revision ? `contract revision ${revision} · ` : ""}not verified`;

  function open(item: StudioItem) {
    workspace.open(item);
    if (!canOpenScope(item)) setShowInspector(true);
  }

  useEffect(() => {
    if (!storyActive) return;
    setMoreOpen(false);
    setRulesOpen(false);
  }, [storyActive]);

  function showMode(next: Workspace["mode"]) {
    workspace.setMode(next);
    story.close();
    if (next === "explore") {
      workspace.up(0);
      setShowInspector(false);
    }
    setMoreOpen(false);
    setRulesOpen(false);
  }

  return <ViolationContext.Provider value={violations}><div className="studio-shell" data-theme={theme}>
    <header className="studio-top">
      <strong className="studio-brand"><span aria-hidden="true">◈</span> ArchKeel <b>/</b> Studio</strong>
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
      {target ? <ExportButton text={design.exported} refusal={design.exportRefusal} /> : null}
      <details className="studio-more" id="studio-more" open={moreOpen}>
        <summary onClick={event => {
          // Synchronous controlled toggle avoids the native <details> async toggle race during re-renders.
          event.preventDefault();
          const next = !moreOpen;
          setMoreOpen(next);
          if (!next) setRulesOpen(false);
        }}>More</summary>
        <div className="studio-more-items">
          <button type="button" id="story" hidden={target} aria-pressed={storyActive}
            onClick={() => story.openLibrary(storyActive ? undefined : selection?.id ?? null)}>Story</button>
          <VerificationPanel available={verified} verification={workspace.verification}
            loadedRevision={contractDraft.tree?.architecture_revision ?? null} rescanning={contractDraft.rescan.phase === "running"}
            onSelect={item => { workspace.showResult(item); setShowInspector(true); }} onOpen={open}
            onDependency={(from, to) => {
              const found = response?.edges.find(candidate => candidate.source === from && candidate.target === to);
              if (!found) return false;
              workspace.selectEdge(found);
              setShowInspector(true);
              return true;
            }} />
          <RulesPanel snapshot={response?.snapshot ?? null} available={verified} open={rulesOpen} onToggle={setRulesOpen} />
          <button type="button" id="theme" onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
            aria-label={theme === "dark" ? "Switch to light theme" : "Switch to dark theme"}>
            {theme === "dark" ? "Light theme" : "Dark theme"}
          </button>
        </div>
      </details>
    </header>
    <main className="studio-main" hidden={storyActive}>
      <ScopeBar workspace={workspace} designScope={designScope}>
        {target ? null : <>
          <ExploreControls workspace={workspace} observedOnly={observedOnly} />
          <Search key={`${response?.snapshot}:${response?.parent}`} parent={response?.scope_truncated ? response.parent : undefined}
            onOpen={open} onSelect={item => { workspace.showResult(item); setShowInspector(true); }} />
        </>}
        <button type="button" id="tree-toggle" className="studio-mobile-toggle" aria-pressed={showTree}
          aria-controls="architecture-tree" onClick={() => { setShowTree(!showTree); setShowInspector(false); }}>Tree</button>
        <button type="button" id="inspector-toggle" className="studio-mobile-toggle" aria-pressed={showInspector}
          aria-controls="selection-details" onClick={() => { setShowInspector(!showInspector); setShowTree(false); }}>Inspector</button>
      </ScopeBar>
      <p id="architecture-notice" role="status" data-scope-state={scopeState}>
        {!activeError && loading ? "Loading scope…" : null}
        {error ? <>{error} <button type="button" onClick={workspace.retry}>Retry</button></> : null}
        {design.error || design.contractError ? <>
          {design.error} {design.contractError} <button type="button" onClick={design.retry}>Retry design data</button>
        </> : null}
        {incomplete ? " Snapshot coverage incomplete or unknown; connections may be missing." : null}
        {response?.scope_truncated && response.module_total != null
          ? ` ${response.module_total.toLocaleString()} indexed modules · Search this scope to find any module.` : null}
      </p>
      <div className="studio-work-area" onKeyDown={event => {
          if (event.key === "Escape" && scope.length > 1) workspace.up(scope.length - 2);
      }}>
        <ArchitectureTree workspace={workspace} context={designScope?.context ?? []} kind={kind}
          revision={revision} hiddenOnSmallScreen={!showTree} />
        <section aria-label="Architecture diagram" className="studio-whiteboard" aria-busy={loading}>
          {target ? <DesignCanvas key={designScope ? `${designScope.owner.id}:${designScope.view}` : undefined}
            dropped={design.dropped} skipped={design.skipped} board={designScope && {
              scope: designScope, selectedId, selectedInterfaceId: workspace.interfaceId,
              onSelectInterface: workspace.selectInterface,
              onSelect: id => workspace.select(id ? workspace.tree?.items.get(id) ?? null : null),
              onOpenComponent: open,
              onSelectDependency: dependency => workspace.selectEdge(dependency.edge),
              positions: workspace.positions, onMove: workspace.movePosition,
            }} />
            : response ? <Whiteboard key={`${response.snapshot}:${response.parent}`} response={response}
              artifact={artifact.kind} facet={facet} selectedId={selection?.id ?? null}
              edge={edge} bundle={bundle} entity={workspace.entity} onSelectEntity={workspace.selectEntity}
              onSelect={workspace.select} onOpen={open}
              onSelectEdge={edge => { workspace.selectEdge(edge); setShowInspector(true); }}
              onSelectBundle={next => { workspace.selectBundle(next); setShowInspector(true); }}
              positions={workspace.positions} onMove={workspace.movePosition} /> : null}
        </section>
        <InspectorPanel design={target} tab={tab} onTab={onTab} hiddenOnSmallScreen={!showInspector}
          inspector={target ? designScope ? <DesignInspector scope={designScope} selectedId={selectedId}
            selectedInterfaceId={workspace.interfaceId} onSelectInterface={workspace.selectInterface}
            selectedDependency={designScope.dependencies.find(dependency => dependency.edge.id === edge?.id) ?? null}
            onSelect={id => workspace.select(workspace.tree?.items.get(id) ?? null)} /> : null
            : response ? <Inspector item={selection} edge={edge} bundle={bundle} entity={workspace.entity} artifact={artifact.kind}
              response={response} onOpen={open} onSelect={workspace.select} onSelectEntity={workspace.selectEntity}
              backTo={workspace.back} revealError={workspace.revealError}
              onOpenDefinition={workspace.openDefinition} onOpenRelated={workspace.openRelated} onBack={workspace.goBack} /> : null}
          contract={designScope ? <ContractJsonView scope={designScope} selectedId={selectedId} /> : null}
          edit={<ContractEditor draft={contractDraft} hint={selection?.name ?? null} enforcement={signatureEnforcement(verification)} />}
          changes={<ChangesView draft={contractDraft} />} pending={contractDraft.draft.length} />
      </div>
      <footer className="studio-footer">
        <span className="studio-status-kind">● {kind}</span>
        {revision ? <span title={artifact.contract_revision}>Contract revision {revision}</span> : null}
        {target ? <span>No verification</span> : null}
        <span className="studio-status-hint">Select a component · double-click to drill down</span>
      </footer>
    </main>
    {story.error && !storyActive ? <p id="story-startup-error" role="alert">{story.error.text} {story.error.retry ?
      <button type="button" onClick={story.error.retry}>Retry Story</button> : null}</p> : null}
    <StoryScreen story={story} />
  </div></ViolationContext.Provider>;
}

function ExploreControls({ workspace, observedOnly }: { workspace: Workspace; observedOnly: boolean }) {
  return <div id="map-facets" role="group" aria-label="Relations shown on the map">
    {facets.map(({ id, label }) => {
      const refusal = facetRefusal(id, workspace.artifact, observedOnly);
      return <button type="button" key={id} data-facet={id} aria-pressed={workspace.facet === id}
        title={refusal ?? (id === "diff" ? "Diff is shown in the Native report" : `Show ${label.toLowerCase()} relations`)}
        disabled={refusal !== null} onClick={() => {
          if (id === "diff") location.assign("/report");
          else workspace.setFacet(id);
        }}>{label}</button>;
    })}
  </div>;
}
