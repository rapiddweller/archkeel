import { useState, type ReactNode } from "react";
import type { MapEdge, StudioEdge } from "../model/studio-model.js";
import { EvidenceSites } from "./EvidenceSites.js";
import { count, relationKind } from "./view-model.js";

export function Relation({ edge, children, snapshot }: { edge: StudioEdge; children?: ReactNode; snapshot?: string }) {
  const [opened, setOpened] = useState(false);
  return <details className="inspector-relation" data-relation-id={edge.id}
    onToggle={event => { if (event.currentTarget.open) setOpened(true); }}>
    <summary title={`${edge.source_name ?? edge.source} → ${edge.target_name ?? edge.target ?? "unresolved target"}`}>{edge.source_display_name ?? edge.source_name ?? edge.source}<wbr /> → {edge.target_display_name ?? edge.target_name ?? edge.target ?? "unresolved target"}
      <wbr />{" · "}{relationKind(edge.kind)}
      {edge.kind === "call" && edge.expression && <>{" · "}<code className="inspector-expression">{edge.expression}</code></>}
      {edge.kind === "call" && edge.evidence?.[0] && <>{" · "}{edge.evidence[0].path}:{edge.evidence[0].line}</>}</summary>
    {opened && <><Edge edge={edge} open snapshot={snapshot} />{children}</>}
  </details>;
}

export function Edge({ edge, open = false, origin, snapshot }: { edge: StudioEdge; open?: boolean; origin?: MapEdge["origin"]; snapshot?: string }) {
  return <>
    <details open><summary>Relation</summary><dl>
      <dt>Kind</dt><dd>{edge.kind}</dd>
      {origin && <><dt>Origin</dt><dd>{origin}</dd></>}
      <dt>Resolution</dt><dd>{edge.resolution}</dd><dt>Count</dt><dd>{count(edge.count)}</dd>
      {edge.target_name && edge.target_name !== edge.target_display_name && <><dt>Target identity</dt><dd>{edge.target_name}</dd></>}
      <dt>Provenance</dt><dd>{typeof edge.provenance === "object" ?
        `${edge.provenance.document} · ${edge.provenance.declaration_id}` : edge.provenance ?? "not established"}</dd>
    </dl></details>
    <details><summary>Published relation ID</summary><code>{edge.id}</code></details>
    <EvidenceSites snapshot={snapshot} id={edge.id} open={open} />
  </>;
}
