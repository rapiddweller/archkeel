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

export function ExploreControls({ workspace, observedOnly }: { workspace: Workspace; observedOnly: boolean }) {
  const edges = workspace.response?.edges ?? [];
  const blocked = workspace.neighborRefusal;
  return <>
    <div id="map-facets" role="group" aria-label="Relations shown on the map">
      {facets.map(({ id, label, kinds }) => {
        const refusal = facetRefusal(id, workspace.artifact, observedOnly);
        const count = kinds.length
          ? edges.filter(edge => edge.drawn === true && edge.target !== null && kinds.includes(edge.kind)).length
          : null;
        const countLabel = id === "imports" ? "published import records" : "drawn relationships";
        const facetLabel = id === "interfaces" ? "Interface relations" : label;
        return <button type="button" key={id} data-facet={id} aria-pressed={workspace.facet === id}
          aria-label={count === null ? `${facetLabel} facet: layout and containment only`
            : `${facetLabel} facet: ${count} ${countLabel} in this scope`}
          title={refusal ?? (count === null ? "Show containment and layout only" : `Show ${label.toLowerCase()} relations (${count} ${countLabel} in this scope)`)}
          disabled={refusal !== null} onClick={() => workspace.setFacet(id)}>
          {facetLabel}{count !== null && workspace.response ? ` (${count}${id === "imports" ? " records" : ""})` : ""}
        </button>;
      })}
    </div>
    {workspace.facet !== "structure" && <div id="neighbor-focus" role="group" aria-label="Neighbor edge filter">
      {NEIGHBOR_FILTERS.map(filter => (
        <button type="button" key={filter.id} data-neighbor-focus={filter.id}
          aria-pressed={workspace.neighborFocus === filter.id}
          disabled={filter.id !== "all" && blocked !== null}
          title={filter.id === "all" ? filter.title : blocked ?? filter.title}
          onClick={() => workspace.setNeighborFocus(filter.id)}>
          {filter.label}
        </button>
      ))}
      {blocked ? <small>{blocked}</small> : workspace.neighborFocus !== "all" && <small>{workspace.neighborAnchor?.display_name ?? workspace.neighborAnchor?.name}</small>}
    </div>}
  </>;
}
