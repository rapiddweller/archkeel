import { useMemo, useState } from "react";
import "@xyflow/react/dist/style.css";
import "./whiteboard.css";
import type { WhiteboardProps } from "../workspace/contracts.js";
import { classifierLabel, itemName } from "./card-details.js";
import { MapDiagram } from "./MapDiagram.js";
import { StructureInventory } from "./StructureInventory.js";
import { RelationLegend } from "./edges.js";
import { relationSummary } from "./relations.js";
import { DeclaredUmlDiagram } from "./DeclaredUml.js";
import { hasDeclaredCards, type DeclaredView } from "../uml/declared-drawing.js";

type View = "map" | DeclaredView;
const views: { id: View; text: string }[] = [
  { id: "map", text: "Scope map" },
  { id: "interfaces", text: "UML interfaces" },
  { id: "classes", text: "UML classes" },
];

export function Whiteboard(props: WhiteboardProps) {
  const { response: page, artifact } = props;
  const structure = props.facet === "structure";
  const [files, setFiles] = useState(() => [...page.items, ...page.groups].some(item =>
    item.id === props.selectedId && (item.kind === "module" || item.kind === "directory")));
  const owner = page.scope_chain.find(item => item.id === page.parent);
  const isFile = (item: typeof page.items[number]) => ["module", "directory", "file_group"].includes(item.kind);
  const fileCount = page.items.filter(isFile).length;
  const mixed = structure && fileCount > 0 && fileCount < page.items.length;
  const response = useMemo(() => mixed ? {
    ...page, items: page.items.filter(item => isFile(item) === files),
    groups: page.groups.filter(group => (group.kind === "directory") === files),
  } : page, [page, mixed, files]);
  const [view, setView] = useState<View>("map");
  const [choice, setChoice] = useState<{ facet: WhiteboardProps["facet"]; list: boolean } | null>(null);
  const { scope_counts: counts, declared_uml: uml } = response;
  const { outside, publisherNotDrawn } = relationSummary(counts);
  const available = useMemo(() => uml ? views.filter(({ id }) =>
    id === "map" || hasDeclaredCards(uml, id)) : [], [uml]);
  const active = structure && available.some(entry => entry.id === view) ? view : "map";
  const symbols = structure && response.items.length > 0 && response.items.every(item => !!item.module);
  const inventory = response.items.length > 0 && response.items.every(isFile);
  const layerCount = response.groups.filter(group => group.kind === "layer").length;
  const layerCards = structure && owner?.kind === "component" && layerCount > 1;
  const componentCards = layerCards || (structure && owner?.kind === "component" &&
    response.items.length > 4 && response.items.every(item => item.kind === "component"));
  const switchable = response.items.length > 0 && !response.items.every(item => item.kind === "file_group");
  const contentsList = choice?.facet === props.facet ? choice.list : structure && (inventory || componentCards);
  const setContentsList = (list: boolean) => setChoice({ facet: props.facet, list });
  const diagram = !contentsList && !symbols;
  const empty = structure && !page.items.length && !page.groups.length;
  const back = page.scope_chain.at(-2);
  const truncated = !response.scope_complete || response.scope_truncated === true || response.coverage?.truncated === true;
  const observed = artifact === "discovery" || response.coverage?.observed_only === true;
  const format = (count: number) => count.toLocaleString();
  return <section className="ak-wb" aria-label="Architecture whiteboard" data-artifact={artifact}>
    {available.length > 1 && structure && <nav className="ak-wb-views" aria-label="Declared UML views">
      {available.map(({ id, text }) =>
        <button key={id} type="button" aria-pressed={active === id} onClick={() => setView(id)}>{text}</button>)}
      <span>Declared UML · whole contract</span>
    </nav>}
    {active === "map" || !uml ? <>
      {mixed && <nav className="ak-levels" aria-label="Component contents">
        <button type="button" aria-pressed={!files} onClick={() => { props.onSelect(null); setFiles(false); setChoice(null); }}>
          Components ({page.items.length - fileCount})</button>
        <button type="button" aria-pressed={files} onClick={() => { props.onSelect(null); setFiles(true); setChoice(null); }}>
          Modules ({fileCount})</button>
      </nav>}
      <div className="ak-scope-toolbar">
      {switchable && <div className="ak-scope-views" role="group" aria-label="Architecture presentation">
        <button type="button" aria-pressed={!contentsList} onClick={() => setContentsList(false)}>{symbols ? "UML" : "Diagram"}</button>
        <button type="button" aria-pressed={contentsList} onClick={() => setContentsList(true)}>{layerCards ? `Layers (${layerCount})` : `${componentCards ? "Cards" : "List"} (${response.items.length})`}</button>
      </div>}
      {owner && <div className="ak-owner">
        <span>{classifierLabel(owner)}</span>
        {owner.responsibilities?.length ? <strong title={owner.responsibilities.join(" · ")}>{owner.responsibilities[0]}</strong>
          : owner.path && <code title={owner.path}>{owner.path}</code>}
        {owner.public_names?.length && !observed ? <button type="button" onClick={() => props.onSelect(owner)}>
          Public API ({owner.public_names.length})</button>
          : (owner.source || owner.declaration_evidence?.length || owner.responsibilities?.length) ?
            <button type="button" onClick={() => props.onSelect(owner)}>{owner.module || owner.kind === "module" ? "View source" : "Responsibilities"}</button> : null}
      </div>}
      {structure ? <details className="ak-structure-details">
        <summary>Scope details{truncated && <span>Incomplete scope</span>}</summary>
        <dl>
          {artifact === "target" && !uml && <><dt>Declared UML</dt><dd>Not published</dd></>}
          {uml && available.length === 1 && <>
            <dt>Declared UML</dt><dd>{uml.entities ? "No declared interfaces or classes" : "UML entities not declared"}</dd>
            <dt>Relationships</dt><dd>{uml.relationships ? `${uml.relationships.length} declared relationships` : "UML relationships not declared"}</dd>
          </>}
          {response.items.some(item => item.kind === "component") && <>
            <dt>Public counts on cards</dt><dd>{observed ? "Observed symbols" : "Declared bindings"}</dd>
          </>}
          <dt>Boundary sites</dt><dd>{format(counts.boundary.underlying)}</dd>
          <dt>External sites</dt><dd>{format(counts.external.underlying)}</dd>
          <dt>Untargeted sites</dt><dd>{format(counts.untargeted.underlying)}</dd>
          <dt>Relations not drawn across all facets</dt><dd>{format(publisherNotDrawn)}</dd>
        </dl>
      </details> : <details className="ak-structure-details"><summary>Map details</summary><div className="ak-wb-summary">
        {artifact === "target" && !uml && <span>UML not declared</span>}
        <RelationLegend />
        <details className="ak-wb-outside">
          <summary>Outside scope · {format(outside)}</summary>
          <dl>
            <dt>Boundary (underlying sites)</dt><dd>{format(counts.boundary.underlying)}</dd>
            <dt>External (underlying sites)</dt><dd>{format(counts.external.underlying)}</dd>
            <dt>Untargeted sites</dt><dd>{format(counts.untargeted.underlying)}</dd>
          </dl>
        </details>
        <span title="Scope total across all facets of relations not drawn on the canvas (overlaps outside-scope relations)">
          {format(publisherNotDrawn)} {publisherNotDrawn === 1 ? "relation" : "relations"} not drawn on canvas (all facets)
        </span>
        <span className="ak-wb-count-note"
          title="Component cards show declared public contract bindings (or observed pub on discovery scans); open Inspector to compare observed pub vs declared API">
          {observed
            ? "Card counts: observed pub symbols" : "Card counts: declared public bindings (Inspector: observed pub)"}
        </span>
        {(truncated) &&
          <strong className="ak-wb-incomplete">Incomplete / truncated scope{!response.scope_complete && response.next_cursor ? " · more pages" : ""}</strong>}
      </div></details>}
      </div>
      {empty ? <div className="ak-wb-stage"><article className="ak-scope-empty ak-wb-state">
        <h2>{owner ? itemName(owner) : "System"}</h2>
        {owner?.responsibilities?.map((text, i) => <p key={i}>{text}</p>)}
        {owner?.layer && <p>Layer · {owner.layer}</p>}
        <p>{owner?.is_planned ? "This component is planned." : "This snapshot publishes no children here."}</p>
        {owner && <button onClick={() => props.onSelect(owner)}>Inspect {itemName(owner)}</button>}
        {back && <button onClick={() => props.onOpen(back)}>Back to {itemName(back)}</button>}
      </article></div> : <>
        {diagram && <MapDiagram {...props} response={response} observed={observed}
          hasScan={artifact !== "target"} />}
        {(contentsList || symbols) && <StructureInventory {...props} response={response} observed={observed} cards={componentCards || (symbols && !contentsList)} />}
      </>}
    </> : <DeclaredUmlDiagram key={`${response.snapshot}:${active}`} uml={uml} view={active}
      page={`declared:${response.snapshot}:${active}`} positions={props.positions} onMove={props.onMove}
      entity={props.entity} onSelectEntity={props.onSelectEntity} />}
  </section>;
}
