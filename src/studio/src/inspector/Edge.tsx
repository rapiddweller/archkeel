import { useState, type ReactNode } from "react";
import type { MapEdge, StudioEdge } from "../model/studio-model.js";
import { EvidenceSites } from "./EvidenceSites.js";
import { Source } from "./Source.js";
import { count, relationKind } from "./view-model.js";

function relationSymbol(edge: StudioEdge): string | null {
  if (edge.symbol) return edge.symbol;
  if (edge.expression) return edge.expression;
  if (typeof edge.binding === "string" && edge.binding) return edge.binding;
  return null;
}

export function Relation({ edge, children, snapshot }: { edge: StudioEdge; children?: ReactNode; snapshot: string }) {
  const [opened, setOpened] = useState(false);
  const symbol = relationSymbol(edge);
  const firstSite = edge.evidence?.[0];
  const noLocation = edge.evidence !== undefined && edge.evidence.length === 0 && edge.resolution !== "declared";
  return <details className="inspector-relation" data-relation-id={edge.id}
    onToggle={event => { if (event.currentTarget.open) setOpened(true); }}>
    <summary title={`${edge.source_name ?? edge.source} → ${edge.target_name ?? edge.target ?? "unresolved target"}`}>{edge.source_display_name ?? edge.source_name ?? edge.source}<wbr /> → {edge.target_display_name ?? edge.target_name ?? edge.target ?? "unresolved target"}
      <wbr />{" · "}{relationKind(edge.kind)}
      {symbol && <>{" · "}<code className="inspector-expression">{symbol}</code></>}
      {firstSite ? <>{" · "}{firstSite.path}:{firstSite.line}</> : noLocation ? <>{" · "}location unpublished</> : null}</summary>
    {opened && <>
      {edge.evidence?.length ? <ul className="inspector-review-locations">
        {edge.evidence.map((site, idx) => (
          <li key={`${edge.id}:${site.path}:${site.line}:${idx}`}>
            <Source snapshot={snapshot} reference={site.reference} path={site.path}
              line={Math.max(1, site.line)} label={`${site.path}:${site.line}`} />
          </li>
        ))}
      </ul> : noLocation ? <p className="inspector-muted">Site location not published.</p> : null}
      <Edge edge={edge} open snapshot={snapshot} />
      {children}
    </>}
  </details>;
}

export function Edge({
  edge, open = false, detailsOpen = true, origin, snapshot,
}: { edge: StudioEdge; open?: boolean; detailsOpen?: boolean; origin?: MapEdge["origin"]; snapshot: string }) {
  const [isOpen, setIsOpen] = useState(detailsOpen);
  return <>
    <details open={isOpen} onToggle={event => setIsOpen(event.currentTarget.open)}><summary>Relation</summary><dl>
      <dt>Kind</dt><dd>{edge.kind}</dd>
      {origin && <><dt>Origin</dt><dd>{origin}</dd></>}
      <dt>Resolution</dt><dd>{edge.resolution}</dd><dt>Count</dt><dd>{count(edge.count)}</dd>
      {edge.symbol && <><dt>Symbol</dt><dd><code>{edge.symbol}</code></dd></>}
      {edge.expression && <><dt>Expression</dt><dd><code>{edge.expression}</code></dd></>}
      {edge.target === null && <><dt>Target</dt><dd>Unresolved target</dd></>}
      {edge.reason && <><dt>Reason</dt><dd>{edge.reason}</dd></>}
      {edge.target_name && edge.target_name !== edge.target_display_name && <><dt>Target identity</dt><dd>{edge.target_name}</dd></>}
      <dt>Provenance</dt><dd>{typeof edge.provenance === "object" ?
        `${edge.provenance.document} · ${edge.provenance.declaration_id}` : edge.provenance ?? "not established"}</dd>
    </dl></details>
    <details><summary>Published relation ID</summary><code>{edge.id}</code>{edge.fact_id ? <> · fact <code>{edge.fact_id}</code></> : null}</details>
    <EvidenceSites snapshot={snapshot} id={edge.id} open={open} />
  </>;
}
