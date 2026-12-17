import { useEffect, useState } from "react";
import { fetchReview } from "../api/studio-api.js";
import type { ArtifactKind, MapResponse, StudioCoverage, StudioItem } from "../model/studio-model.js";
import { Relations } from "./Relations.js";
import { Source } from "./Source.js";

// The owner is the component that the published scope chain names, not a guess from the path.
export interface SourceLocation { snapshot: string; item: StudioItem; owner: StudioItem | null }

export function sourceLocation(item: StudioItem, response: MapResponse): SourceLocation {
  return { snapshot: response.snapshot, item, owner: [...response.scope_chain].reverse().find(scope => scope.kind === "component") ?? null };
}

interface Shared {
  parts: StudioCoverage["parts"]; complete: boolean; artifact: ArtifactKind; onOpenRelated(id: string): void;
}

export function SourceComparison({ left, right, onClear, ...shared }: Shared & {
  left: SourceLocation; right: SourceLocation; onClear(): void;
}) {
  return <section className="source-comparison" aria-label="Compare source locations">
    <h3>Compare source locations</h3>
    <p className="inspector-muted">Similar or identical text does not prove dual authority. Eval decides rule results.
      This view shows the published owner, operations, callers and source of each location.</p>
    <div className="source-comparison-columns">
      <Column side="A" location={left} {...shared} />
      <Column side="B" location={right} {...shared} />
    </div>
    <button type="button" onClick={onClear}>Clear comparison</button>
  </section>;
}

function Column({ side, location: { snapshot, item, owner }, ...shared }: Shared & { side: string; location: SourceLocation }) {
  const site = item.declaration_evidence?.[0];
  return <article data-location={side} aria-label={`Location ${side}`}>
    <h4>{side} · {item.display_name ?? item.name}</h4>
    <p className="inspector-id">{site ? `${site.path}:${site.line}` : item.path ?? "Path not published"}</p>
    <p>Owner component: {owner ? <strong>{owner.display_name ?? owner.name}</strong> : "not published"}</p>
    {owner?.responsibilities?.length ? <details><summary>Owner responsibilities ({owner.responsibilities.length})</summary>
      <ul>{owner.responsibilities.map(text => <li key={text}>{text}</li>)}</ul></details> : null}
    <ContractOperations owner={owner} item={item} snapshot={snapshot} />
    <Source key={site?.reference ?? item.source} snapshot={snapshot} language={item.language}
      reference={site?.reference ?? item.source} path={site?.path} line={site?.line} autoOpen />
    <Relations item={item} kind="call" direction="in" title="Observed callers" snapshot={snapshot} {...shared} />
  </article>;
}

type Operations = { names: string[]; unproven: number; returned: number; total: number | null } | "loading" | "unknown";

// The review query owns the match of a binding to a definition. The client only checks the reply.
function ContractOperations({ owner, item, snapshot }: { owner: StudioItem | null; item: StudioItem; snapshot: string }) {
  const provider = owner?.id.replace(/^component:/, "");
  const [state, setState] = useState<Operations>("loading");
  useEffect(() => {
    if (!provider) return;
    let active = true;
    fetchReview({ provider, definition: item.id }).then(reply => {
      const rows = reply.interface_implementations;
      if (!active) return;
      setState(reply.snapshot !== snapshot || reply.provider !== provider || !rows ? "unknown" : {
        names: rows.filter(row => row.definition_id === item.id).map(row => `${row.interface}.${row.operation}`),
        unproven: rows.filter(row => row.definition_id === null).length,
        returned: rows.length, total: reply.interface_implementations_total ?? null,
      });
    }).catch(() => { if (active) setState("unknown"); });
    return () => { active = false; };
  }, [provider, item.id, snapshot]);
  if (!provider) return <p className="inspector-muted">Contract operations: Unknown, the owner component is not published.</p>;
  if (state === "loading") return <p role="status">Loading contract operations…</p>;
  if (state === "unknown") return <p className="inspector-muted">Contract operations: Unknown, not published for this snapshot.</p>;
  const partial = state.total === null || state.returned < state.total;
  return <div className="source-comparison-operations">
    {state.names.length ? <p>Implements: {state.names.map(name => <code key={name}>{name} </code>)}</p>
      : !partial && !state.unproven ? <p>No declared operation of {provider} binds this definition.</p> : null}
    {state.unproven > 0 && <p className="inspector-muted">Unknown: {state.unproven} declared
      {state.unproven === 1 ? " operation" : " operations"} of {provider} without an observed definition.</p>}
    {partial && <p className="inspector-muted">Contract operations: Unknown, {state.returned} of
      {state.total === null ? " an unpublished number of" : ` ${state.total}`} operations returned.</p>}
  </div>;
}
