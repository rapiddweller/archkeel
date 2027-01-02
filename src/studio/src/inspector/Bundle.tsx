import { useState } from "react";
import type { EdgeBundle } from "../workspace/contracts.js";
import { Edge } from "./Edge.js";
import { Aggregate } from "./Relations.js";
import { PAGE_SIZE, sectionState } from "./view-model.js";

export function AggregateDisclosure({ id, snapshot, initialOpen = false }: { id: string; snapshot: string; initialOpen?: boolean }) {
  const [isOpen, setIsOpen] = useState(initialOpen);
  const [hasOpened, setHasOpened] = useState(initialOpen);
  return <details open={isOpen} data-aggregate-id={id} onToggle={event => {
    const next = event.currentTarget.open;
    setIsOpen(next);
    if (next) setHasOpened(true);
  }}>
    <summary>Inspect all published relations</summary>
    {hasOpened && <Aggregate id={id} snapshot={snapshot} />}
  </details>;
}

export function Bundle({ bundle, complete, snapshot }: { bundle: EdgeBundle; complete: boolean; snapshot: string }) {
  const [limit, setLimit] = useState(PAGE_SIZE);
  const state = sectionState({ loaded: true, loading: false, failed: false, count: bundle.relations.length,
    hasMore: limit < bundle.relations.length, complete, reason: null });
  return <>
    <h3>Published relations ({bundle.relations.length.toLocaleString()} loaded)</h3>
    <p className="inspector-muted">{state.label}{state.reason && `: ${state.reason}`}</p>
    {bundle.relations.slice(0, limit).map(edge => <details key={edge.id} data-relation-id={edge.id}>
      <summary>{edge.source_display_name ?? edge.source_name ?? edge.source} → {edge.target_display_name ?? edge.target_name ?? edge.target ?? "unresolved target"} · {edge.kind} · {edge.resolution}</summary>
      <Edge edge={edge} snapshot={snapshot} origin={bundle.kind === "imports" ? edge.origin : undefined} />
      {edge.aggregate_id && <AggregateDisclosure id={edge.aggregate_id} snapshot={snapshot} />}
    </details>)}
    {limit < bundle.relations.length && <button onClick={() => setLimit(limit + PAGE_SIZE)}>Show more</button>}
  </>;
}
