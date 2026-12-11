import { useMemo } from "react";
import type { CardPositions, DeclaredEntity, DeclaredUml, Point } from "../model/studio-model.js";
import { declaredDrawing, type DeclaredView } from "../uml/declared-drawing.js";
import { usePlacement } from "../uml/use-placement.js";
import { PlacedBoard } from "../uml/UmlBoard.js";

// The measured Explore view of the declared UML. It uses the one shared board, as Design does.
const noPositions: ReadonlyMap<string, Point> = new Map();

export function DeclaredUmlDiagram({ uml, view, page, positions, onMove, entity, onSelectEntity }: {
  uml: DeclaredUml; view: DeclaredView;
  /** The key of this page in the Workspace position memory. */
  page: string; positions: CardPositions; onMove(page: string, card: string, point: Point): void;
  /** The Workspace owns the selected entity. The Inspector shows it. */
  entity: DeclaredEntity | null; onSelectEntity(entity: DeclaredEntity | null): void;
}) {
  const { drawing, notDrawn } = useMemo(() => declaredDrawing(uml, view), [uml, view]);
  const empty = drawing.cards.size === 0;
  const layout = usePlacement(empty ? null : drawing.graph);
  const failed = layout === null;
  const undrawnEntities = failed ? uml.entities ?? [] : notDrawn.entities;
  const undrawnRelations = failed ? uml.relationships ?? [] : notDrawn.relations;
  return <>
    <details className="ak-wb-uml-omitted">
      <summary>{uml.relationships ? `${undrawnRelations.length} declared relationships not drawn` : "UML relationships not declared"}
        {" · "}{uml.entities ? `${undrawnEntities.length} declared entities not drawn` : "UML entities not declared"}</summary>
      <ul>{undrawnEntities.map(item => <li key={item.id}>
        {item.qualified_name} · {item.kind} <pre>{JSON.stringify(item, null, 2)}</pre>
      </li>)}</ul>
      <ul>{undrawnRelations.map(item => <li key={item.id}>
        {item.source_id} → {item.target_id ?? "not declared"} · {item.kind}
        <pre>{JSON.stringify(item, null, 2)}</pre>
      </li>)}</ul>
    </details>
    <div className="ak-wb-stage ak-uml-board">
      {!uml.entities ? <p className="ak-wb-state">UML entities not declared.</p>
        : empty ? <p className="ak-wb-state">No declared {view} available.</p>
        : failed ? <p className="ak-wb-state" role="alert">The declared UML layout failed.</p>
        : layout === undefined ? <p className="ak-wb-state" role="status">Arranging the diagram…</p>
        : <PlacedBoard drawing={drawing} layout={layout} named={false} positions={positions.get(page) ?? noPositions}
          onMove={(card, point) => onMove(page, card, point)} behavior={{
          title: `Declared UML · ${view}`, actions: { onInspectEntity: onSelectEntity },
          isSelected: card => card.kind === "entity" && entity !== null &&
            (card.entity.id === entity.id || card.entity.id === entity.parent_id),
          lineMayShow: false, clear: () => onSelectEntity(null), legend: false,
        }} />}
    </div>
  </>;
}
