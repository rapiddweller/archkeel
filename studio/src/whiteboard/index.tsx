import { useState } from "react";
import "@xyflow/react/dist/style.css";
import "./whiteboard.css";
import type { WhiteboardProps } from "../workspace/contracts.js";
import { MapDiagram } from "./MapDiagram.js";
import { RelationLegend } from "./edges.js";
import { relationSummary } from "./relations.js";
import { DeclaredUmlDiagram } from "./DeclaredUml.js";
import type { DeclaredView } from "../uml/declared-drawing.js";

type View = "map" | DeclaredView;
const views: { id: View; text: string }[] = [
  { id: "map", text: "Scope map" },
  { id: "interfaces", text: "UML interfaces" },
  { id: "classes", text: "UML classes" },
];

export function Whiteboard(props: WhiteboardProps) {
  const { response, artifact } = props;
  const [view, setView] = useState<View>("map");
  const { scope_counts: counts, declared_uml: uml } = response;
  const { outside, publisherNotDrawn } = relationSummary(counts);
  const active = uml ? view : "map";
  const format = (count: number) => count.toLocaleString();
  return <section className="ak-wb" aria-label="Architecture whiteboard" data-artifact={artifact}>
    {uml && <nav className="ak-wb-views" aria-label="Declared UML views">
      {views.map(({ id, text }) =>
        <button key={id} type="button" aria-pressed={active === id} onClick={() => setView(id)}>{text}</button>)}
      <span>Declared UML · whole contract</span>
    </nav>}
    {active === "map" || !uml ? <>
      <header className="ak-wb-summary">
        {artifact === "target" && !uml && <span>UML not declared</span>}
        <RelationLegend />
        <details className="ak-wb-outside">
          <summary>Outside scope · {format(outside)}</summary>
          <dl>
            <dt>Boundary (underlying sites)</dt><dd>{format(counts.boundary.underlying)}</dd>
            <dt>External (underlying sites)</dt><dd>{format(counts.external.underlying)}</dd>
            <dt>Unresolved / no linked target</dt><dd>{format(counts.untargeted.underlying)}</dd>
          </dl>
        </details>
        <span title="Scope total across all facets of relations not drawn on the canvas (overlaps outside-scope relations)">
          {format(publisherNotDrawn)} {publisherNotDrawn === 1 ? "relation" : "relations"} not drawn on canvas (all facets)
        </span>
        <span className="ak-wb-count-note"
          title="Component cards show declared public contract bindings (or observed pub on discovery scans); open Inspector to compare observed pub vs declared API">
          {artifact === "discovery" || response.coverage?.observed_only === true
            ? "Card counts: observed pub symbols" : "Card counts: declared public bindings (Inspector: observed pub)"}
        </span>
        {(!response.scope_complete || response.coverage?.complete === false || response.coverage?.truncated === true) &&
          <strong className="ak-wb-incomplete">Incomplete / truncated scope{!response.scope_complete && response.next_cursor ? " · more pages" : ""}</strong>}
      </header>
      <MapDiagram {...props} observed={artifact === "discovery" || response.coverage?.observed_only === true}
        hasScan={artifact !== "target"} />
    </> : <DeclaredUmlDiagram key={`${response.snapshot}:${active}`} uml={uml} view={active}
      page={`declared:${response.snapshot}:${active}`} positions={props.positions} onMove={props.onMove}
      entity={props.entity} onSelectEntity={props.onSelectEntity} />}
  </section>;
}
