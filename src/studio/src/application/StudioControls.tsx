import { useEffect, useRef, useState } from "react";
import type { NeighborFocus, Workspace } from "../workspace/contracts.js";
import { facetRefusal, facets } from "../workspace/workspace-state.js";
import type { ContractDraft, LiveRefreshStatus } from "./useContractDraft.js";

const NEIGHBOR_FILTERS: readonly { id: NeighborFocus; label: string; title: string }[] = [
  { id: "all", label: "All", title: "Show all drawn relationships in this scope" },
  { id: "both", label: "Neighbors: In + Out", title: "Focus inbound and outbound relationships of the selected card" },
  { id: "in", label: "Inbound", title: "Show only inbound edges" },
  { id: "out", label: "Outbound", title: "Show only outbound edges" },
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

export function openDependencies(workspace: Workspace, observedOnly: boolean) {
  if (workspace.facet !== "structure") return;
  const edges = workspace.response?.edges ?? [];
  const available = facets.filter(entry => entry.kinds.length && !facetRefusal(entry.id, workspace.artifact, observedOnly));
  const first = available.find(entry => edges.some(edge => edge.drawn && entry.kinds.includes(edge.kind)))
    ?? available.find(entry => edges.some(edge => entry.kinds.includes(edge.kind))) ?? available[0];
  if (first) workspace.setFacet(first.id);
}

export function ExploreControls({ workspace, observedOnly, interfaces, onInterfaces, onMap }: {
  workspace: Workspace; observedOnly: boolean; interfaces: boolean; onInterfaces(): void; onMap(): void;
}) {
  const edges = workspace.response?.edges ?? [];
  const relationships = facets.filter(entry => entry.kinds.length > 0);
  const dependencyView = !interfaces && workspace.facet !== "structure";
  const blocked = workspace.neighborRefusal;
  function dependencies() {
    onMap();
    openDependencies(workspace, observedOnly);
  }
  return <nav className="studio-workspace-nav" aria-label="Explore workspace">
    <div className="studio-workspace-tabs">
      <button type="button" data-facet="structure" aria-pressed={!interfaces && !dependencyView}
        onClick={() => { onMap(); workspace.setFacet("structure"); }}>Structure</button>
      <button type="button" id="explore-dependencies" aria-pressed={dependencyView} onClick={dependencies}>Dependencies</button>
      <button type="button" id="explore-declared-interfaces" aria-pressed={interfaces} onClick={onInterfaces}>Interfaces</button>
    </div>
    {dependencyView && <div className="studio-relationship-controls">
      <label id="map-facets">Relationship
        <select aria-label="Relationship type" value={workspace.facet}
          onChange={event => {
            const entry = relationships.find(choice => choice.id === event.currentTarget.value);
            if (entry) workspace.setFacet(entry.id);
          }}>
          {relationships.map(({ id, kinds, label }) => {
            const count = edges.filter(edge => edge.drawn && edge.target !== null && kinds.includes(edge.kind)).length;
            return <option key={id} value={id} disabled={facetRefusal(id, workspace.artifact, observedOnly) !== null}>
              {id === "interfaces" ? "Interface relations" : label} ({count}{id === "imports" ? " records" : ""})
            </option>;
          })}
        </select>
      </label>
      <label id="neighbor-focus">Direction
        <select aria-label="Direction from selected card" value={workspace.neighborFocus}
          disabled={blocked !== null} title={blocked ?? workspace.neighborAnchor?.name}
          onChange={event => {
            const direction = NEIGHBOR_FILTERS.find(choice => choice.id === event.currentTarget.value);
            if (direction) workspace.setNeighborFocus(direction.id);
          }}>
          {NEIGHBOR_FILTERS.map(choice => <option key={choice.id} value={choice.id}>{choice.label}</option>)}
        </select>
      </label>
      <small>{blocked ?? workspace.neighborAnchor?.display_name ?? workspace.neighborAnchor?.name}</small>
    </div>}
  </nav>;
}
