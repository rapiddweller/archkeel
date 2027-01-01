import { EngineeringReview } from "./EngineeringReview.js";
import { useEffect, useRef, useState } from "react";
import type { NeighborFocus, Workspace } from "../workspace/contracts.js";
import { system } from "../workspace/workspace-state.js";
import type { ContractDraft, LiveRefreshStatus } from "./useContractDraft.js";
import { draftContract, fetchItem, type DraftPlan, type ScanProgress } from "../api/studio-api.js";

export function TestPaths({ workspace }: { workspace: Workspace }) {
  if (workspace.artifact !== "discovery" || workspace.mode !== "explore") return null;
  // Preserve current scope and selection when toggling test paths; workspace falls back to an included ancestor if excluded.
  const currentScope = workspace.scope.length ? workspace.scope : [system];
  return <label className="studio-control" data-code-scope={workspace.hideTests ? "production" : "all"}
    title="Include test folders and file names in maps, search and Atlas. Inline tests can remain.">
    <input type="checkbox" checked={!workspace.hideTests} disabled={workspace.status === "loading"}
      onChange={event => workspace.restoreExplore(currentScope, workspace.selection, workspace.facet, !event.target.checked)} />
    Show tests
  </label>;
}

export function InspectModule({ id, workspace, onInspect }: {
  id: string; workspace: Workspace; onInspect(): void;
}) {
  const [lookup, setLookup] = useState<"idle" | "loading" | "failed">("idle");
  const button = useRef<HTMLButtonElement>(null);
  async function inspect() {
    const item = workspace.response?.items.find(entry => entry.id === id && !entry.stub);
    if (item) workspace.select(item);
    else {
      setLookup("loading");
      const module = await fetchItem(id, workspace.response?.snapshot).catch(() => null);
      if (!button.current) return;
      if (!module) return setLookup("failed");
      workspace.showResult(module);
    }
    onInspect();
  }
  return <>
    <button className="atlas-accent" ref={button} disabled={lookup === "loading"} onClick={inspect}>Inspect in Explore →</button>
    {lookup === "failed" && <p role="alert">Cannot locate this module in the snapshot.</p>}
  </>;
}

export function StudioStart({ theme, progress, error, retry }: {
  theme: "dark" | "light"; progress: ScanProgress | null; error: string | null; retry(): void;
}) {
  return <main className="studio-start" data-theme={theme}>
    <header className="studio-top"><StudioBrand /></header>
    <section aria-label="Studio startup">
      <h1>{progress?.project ?? "ArchKeel Studio"}</h1>
      {error !== null ? <>
        <p role="alert">{error}</p>
        <button type="button" onClick={retry}>Retry</button>
      </> : progress ? <>
        <div className="startup-summary">
          <span role="status">Step {progress.current + 1} of {progress.stages.length}: {progress.stages[progress.current]}</span>
          <span role="timer">{progress.elapsed} s elapsed</span>
        </div>
        <progress aria-label={progress.stages[progress.current]} />
        <ol>{progress.stages.map((stage, index) =>
          <li key={stage} aria-current={index === progress.current ? "step" : undefined}>
            <span>{index < progress.current ? "✓" : index + 1}</span>{stage}
          </li>)}</ol>
        <p>The workspace will open automatically.</p>
      </> : <p role="status">Opening the workspace…</p>}
    </section>
  </main>;
}

export function ThemeButton({ theme, change }: {
  theme: "dark" | "light"; change(next: "dark" | "light"): void;
}) {
  const next = theme === "dark" ? "light" : "dark";
  const label = `Switch to ${next} theme`;
  return <button type="button" id="theme" className="studio-control" onClick={() => change(next)}
    aria-label={label} title={label} aria-pressed={theme === "dark"}>
    <svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none"
      stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      {next === "light" ? <>
        <circle cx="12" cy="12" r="4" />
        <path d="M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5" />
      </> : <path d="M21 13A9 9 0 0 1 11 3a9 9 0 1 0 10 10Z" />}
    </svg>
  </button>;
}

const NEIGHBOR_FILTERS: readonly { id: NeighborFocus; label: string; title: string }[] = [
  { id: "all", label: "All", title: "Show all drawn relationships in this scope" },
  { id: "both", label: "Both (In + Out)", title: "Focus incoming and outgoing relationships of the selected card" },
  { id: "in", label: "Incoming", title: "Show only incoming relationships" },
  { id: "out", label: "Outgoing", title: "Show only outgoing relationships" },
];

function liveRefreshLabel(status: LiveRefreshStatus): string {
  switch (status) {
    case "live": return "Live";
    case "paused_dirty": return "Paused (unsaved edits)";
    case "paused_off": return "Paused";
    case "syncing": return "Syncing…";
    case "error": return "Live error";
  }
}

export function LiveRefreshButton({ draft }: { draft: ContractDraft }) {
  return <button type="button" id="studio-live-refresh" className="studio-control studio-live-control"
    data-live-state={draft.liveStatus}
    aria-pressed={draft.liveRefresh}
    title={draft.liveRefresh
      ? "Auto-refresh is ON (~3s). Click to pause automatic application of external edits."
      : "Auto-refresh is paused. Click to resume and pick up external edits."}
    onClick={() => draft.setLiveRefresh(!draft.liveRefresh)}>
    ● {liveRefreshLabel(draft.liveStatus)}
  </button>;
}

// The download link is a rendered element, so the button only asks it to click.
export function ExportButton({ text, refusal }: { text: string | null; refusal: string }) {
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

export function ExploreControls({ workspace, observedOnly, interfaces, onInterfaces, onMap, onAtlas, onVerify, onScenarios, onInspect, onSurface, inspectModule }: {
  inspectModule(id: string, close: () => void): React.ReactNode;
  onSurface: Workspace["select"];
  onVerify(trigger: HTMLButtonElement): void;
  onScenarios(): void;
  onInspect: Workspace["selectRelationship"];
  onAtlas(): void;
  workspace: Workspace; observedOnly: boolean; interfaces: boolean; onInterfaces(id: string): void; onMap(): void;
}) {
  const { relationships, design: { providers, interfaceNotice, scope } } = workspace;
  const first = providers[0];
  const names = providers.flatMap(provider => provider.names);
  const dependencyView = !interfaces && workspace.facet !== "structure";
  const blocked = workspace.neighborRefusal;
  return <nav className="studio-workspace-nav" aria-label="Explore workspace">
    <div className="studio-workspace-tabs">
      <button type="button" id="explore-architecture" aria-pressed={!interfaces} onClick={onMap}>Architecture</button>
      {workspace.artifact === "verification" && !observedOnly && <>
        <button type="button" id="explore-declared-interfaces" disabled={!first || workspace.status !== "ready"}
          aria-pressed={interfaces} onClick={() => first && onInterfaces(first.item.id)}
          title={interfaceNotice ?? "Show declared interfaces from the evaluated contract"}>
          Interfaces{first && <> · <span className="studio-interface-names">{names.length === 1 ? names[0] : names.length}</span></>}
        </button>
        {interfaceNotice && <small role="status">{interfaceNotice}</small>}
      </>}
      <button type="button" disabled={!workspace.response} onClick={onAtlas}>Atlas</button>
    </div>
    <EngineeringReview inspectModule={inspectModule} observedOnly={observedOnly} onSurface={onSurface} key={workspace.response?.snapshot} workspace={workspace} onMap={onMap} onAtlas={onAtlas}
      onVerify={onVerify} onInterfaces={onInterfaces} onScenarios={onScenarios} onInspect={onInspect} />
    {interfaces && providers.length > 1 && <label className="studio-provider">
      Provider <select aria-label="Interface provider" value={scope?.owner.id ?? ""}
        onChange={event => onInterfaces(event.currentTarget.value)}>
        {providers.map(({ item, names }) => <option key={item.id} value={item.id}>
          {item.display_name ?? item.name} · {names.length === 1 ? names[0] : `${names.length} interfaces`}
        </option>)}
      </select>
    </label>}
    {!interfaces && relationships.length > 0 && <div className="studio-relationship-controls">
      <label id="map-facets">Relationship
        <select aria-label="Relationship type" value={workspace.facet}
          onChange={event => {
            if (event.currentTarget.value === "structure") return workspace.setFacet("structure");
            const entry = relationships.find(choice => choice.id === event.currentTarget.value);
            if (entry) workspace.setFacet(entry.id);
          }}>
          <option value="structure">None</option>
          {relationships.map(({ id, count, label }) => {
            return <option key={id} value={id}>
              {id === "interfaces" ? "Interface relations" : label} ({count || "evidence only"})
            </option>;
          })}
        </select>
      </label>
      {dependencyView && <label id="neighbor-focus">Direction
        <select aria-label="Direction from selected card" value={workspace.neighborFocus}
          disabled={blocked !== null} title={blocked ?? workspace.neighborAnchor?.name}
          onChange={event => {
            const direction = NEIGHBOR_FILTERS.find(choice => choice.id === event.currentTarget.value);
            if (direction) workspace.setNeighborFocus(direction.id);
          }}>
          {NEIGHBOR_FILTERS.map(choice => <option key={choice.id} value={choice.id}>{choice.label}</option>)}
        </select>
      </label>}
      {dependencyView && <small>{blocked ?? workspace.neighborAnchor?.display_name ?? workspace.neighborAnchor?.name}</small>}
    </div>}
    {!interfaces && workspace.artifact === "discovery" && workspace.hideTests && workspace.response && (
      workspace.response.items.length === 0 || (dependencyView && !workspace.response.edges.some(edge => edge.drawn))
    ) && <button type="button" className="studio-control studio-include-tests" data-empty-action="include_tests"
      onClick={() => workspace.restoreExplore(
        workspace.scope.length ? workspace.scope : [system],
        workspace.selection,
        workspace.facet,
        false,
      )}>Include tests</button>}
  </nav>;
}

// Ship from docs/assets/archkeel-hero.svg, with the current theme's ink and keel.
export function StudioBrand() {
  const project = document.getElementById("studio-app")?.dataset.project;
  return <strong className="studio-brand">
    <svg aria-hidden="true" viewBox="82 294 410 120" width="70" height="22">
      <g stroke="var(--accent)" strokeWidth="4" strokeLinecap="round"><path d="M114 346H186M88 369H162"/></g>
      <path d="M186 382V352H212V330H270V300H336V330H394V346H482L440 382Z" fill="var(--surface-1)" stroke="currentColor" strokeWidth="4" strokeLinejoin="miter"/>
      <path d="M270 330V382M336 330V382" stroke="currentColor" strokeWidth="4"/>
      <g fill="var(--ink-muted)"><rect x="224" y="344" width="15" height="15"/><rect x="284" y="313" width="14" height="14"/><rect x="349" y="344" width="15" height="15"/></g>
      <path d="M284 339h40M284 347h40M284 355h32" stroke="var(--ink-muted)" strokeWidth="3"/>
      <path d="M116 399Q270 407 428 405L449 387H410V396H380V387H330V396H300V387H246V396H216V387H186V397Q150 399 116 399Z" fill="var(--accent)"/>
    </svg>
    ArchKeel<span>.</span> <b>Studio</b>
    {project && <strong className="studio-project" title={project}>{project}</strong>}
  </strong>;
}

/** Show the measured folders as a proposed first contract. Only the button writes it. */
export function DraftContract({ rescan, rescanning }: { rescan: () => Promise<void>; rescanning: boolean }) {
  const [plan, setPlan] = useState<DraftPlan | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [writing, setWriting] = useState(false);
  const [scans, setScans] = useState(0);
  useEffect(() => {
    let shown = true;
    // A project with a contract gets no plan. The line beside this control names its cause.
    void draftContract().then(value => { if (shown) { setPlan(value); setError(null); } },
      cause => { if (shown) { setPlan(null); setError(draftError(cause)); } });
    return () => { shown = false; };
  }, [scans]);
  const write = async (confirmed: string) => {
    setWriting(true); setError(null);
    try { await draftContract(confirmed); }
    catch (cause) { setError(draftError(cause)); return; }
    finally { setWriting(false); }
    await rescan();
  };
  if (!plan && !error) return null;
  return <details id="draft-contract" className="studio-measurements">
    <summary>Draft a contract</summary><div>
      {plan && <>
        <span className="studio-verif-meta">{plan.components.length
          ? "Proposed components from the measured folders. Each folder gets a .archkeel.json. You state the responsibilities."
          : "The measured files do not divide into folders. The draft has one component for the project."}</span>
        <ul>{plan.components.map(item => <li key={item.directory}>
          <code>{item.id}</code> {item.directory}{item.modules === null ? "" : ` (${item.modules} files)`}
        </li>)}</ul>
        {plan.left_out.length > 0 && <>
          <span className="studio-verif-meta">Not in the draft and not in its verdict:</span>
          <ul id="draft-left-out">{plan.left_out.map(item => <li key={`${item.directory} ${item.reason}`}>
            {item.directory} ({item.files} files): {item.reason}
          </li>)}</ul>
        </>}
      </>}
      {error ? <>
        <span role="alert">{error}</span>
        <button type="button" id="draft-rescan" className="studio-verif-btn" disabled={rescanning}
          onClick={() => void rescan().then(() => setScans(count => count + 1))}>Scan again and read the new plan</button>
      </> : plan && <button type="button" id="write-draft" className="studio-verif-btn" disabled={writing || rescanning}
        onClick={() => void write(plan.snapshot)}>{writing ? "Writing…" : "Write the draft and rescan"}</button>}
    </div></details>;
}

function draftError(cause: unknown): string {
  return cause instanceof Error ? cause.message : "The draft failed.";
}
