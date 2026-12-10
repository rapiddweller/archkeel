import { useEffect, useRef, useState } from "react";
import type { Workspace } from "../workspace/contracts.js";
import { facetRefusal, facets } from "../workspace/workspace-state.js";
import type { ContractDraft, LiveRefreshStatus } from "./useContractDraft.js";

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
  return <div id="map-facets" role="group" aria-label="Relations shown on the map">
    {facets.map(({ id, label, kinds }) => {
      const refusal = facetRefusal(id, workspace.artifact, observedOnly);
      const count = kinds.length
        ? edges.filter(edge => edge.drawn === true && edge.target !== null && kinds.includes(edge.kind)).length
        : null;
      return <button type="button" key={id} data-facet={id} aria-pressed={workspace.facet === id}
        title={refusal ?? (count === null ? "Show containment and layout only" : `Show ${label.toLowerCase()} relations (${count} in this scope)`)}
        disabled={refusal !== null} onClick={() => workspace.setFacet(id)}>
        {label}{count !== null && workspace.response ? ` (${count})` : ""}
      </button>;
    })}
  </div>;
}
