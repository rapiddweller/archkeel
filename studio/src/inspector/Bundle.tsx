import { useState } from "react";
import type { EdgeBundle } from "../workspace/contracts.js";
import { Edge } from "./Edge.js";
import { Aggregate } from "./Relations.js";
import { PAGE_SIZE, sectionState } from "./view-model.js";

export function Bundle({ bundle, complete }: { bundle: EdgeBundle; complete: boolean }) {
  const [limit, setLimit] = useState(PAGE_SIZE);
  const [opened, setOpened] = useState<ReadonlySet<string>>(new Set());
  const state = sectionState({ loaded: true, loading: false, failed: false, count: bundle.relations.length,
    hasMore: limit < bundle.relations.length, complete, reason: null });
  return <>
    <dl className="inspector-identity">
      <div><dt>Source</dt><dd>{bundle.source.display_name ?? bundle.source.name}</dd></div>
      <div><dt>Target</dt><dd>{bundle.target.display_name ?? bundle.target.name}</dd></div>
      <div><dt>Kind</dt><dd>{bundle.kind}</dd></div>
      <div><dt>Origin</dt><dd>{bundle.origin}</dd></div>
      <div><dt>Relations loaded</dt><dd>{bundle.relations.length}</dd></div>
    </dl>
    <h3>Published relations</h3>
    <p className="inspector-muted">{state.label}{state.reason && `: ${state.reason}`}</p>
    {bundle.relations.slice(0, limit).map(edge => <details key={edge.id} data-relation-id={edge.id}>
      <summary>{edge.source_display_name ?? edge.source_name ?? edge.source} → {edge.target_display_name ?? edge.target_name ?? edge.target ?? "unresolved target"} · {edge.kind} · {edge.resolution}</summary>
      <Edge edge={edge} origin={bundle.kind === "imports" ? edge.origin : undefined} />
      {bundle.kind === "imports" && edge.aggregate_id &&
        <details data-aggregate-id={edge.aggregate_id} onToggle={event => {
          if (event.currentTarget.open && !opened.has(edge.id)) {
            setOpened(previous => new Set([...previous, edge.id]));
          }
        }}>
          <summary>Inspect all published relations</summary>
          {opened.has(edge.id) && <Aggregate id={edge.aggregate_id} />}
        </details>}
    </details>)}
    {limit < bundle.relations.length && <button onClick={() => setLimit(limit + PAGE_SIZE)}>Show more</button>}
  </>;
}
