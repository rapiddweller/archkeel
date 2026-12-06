import { useMemo, useState } from "react";
import type { DeclaredEntity, DeclaredUml } from "../studio-model.js";
import { declaredDrawing, type DeclaredView } from "../uml/declared-drawing.js";
import { usePlacement } from "../uml/use-placement.js";
import { PlacedBoard } from "../uml/UmlBoard.js";

// The measured Explore view of the declared UML. It uses the one shared board, as Design does.
export function DeclaredUmlDiagram({ uml, view }: { uml: DeclaredUml; view: DeclaredView }) {
  const [selection, select] = useState<DeclaredEntity | null>(null);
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
        : <PlacedBoard drawing={drawing} layout={layout} storageKey={`declared:${view}`} named={false} behavior={{
          title: `Declared UML · ${view}`, actions: { onInspectEntity: select },
          isSelected: () => false, lineMayShow: false, clear: () => select(null), legend: false,
        }} />}
      {selection && <aside className="ak-wb-uml-selection" aria-label="Declared UML selection">
        <button type="button" onClick={() => select(null)}>Close</button>
        <strong>{selection.qualified_name}</strong>
        <pre>{JSON.stringify(selection, null, 2)}</pre>
      </aside>}
    </div>
  </>;
}
