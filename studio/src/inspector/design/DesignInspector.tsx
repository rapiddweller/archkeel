import "./design-inspector.css";
import { useState, type ReactNode } from "react";
import type { DesignInspectorProps, DesignReviewContext, DesignScope } from "../../design-model/contracts.js";
import type { ArtifactKind } from "../../model/studio-model.js";
import { ComponentPanel, DependencyPanel, InterfacePanel, ScopePanel } from "./Panels.js";
import { Muted } from "./parts.js";
import { panelHead, resolveSelection } from "./view-model.js";
import type { Selection } from "./view-model.js";

export { ContractJsonView } from "./ContractJson.js";

interface BodyProps {
  selection: Selection;
  artifact?: ArtifactKind;
  review?: DesignReviewContext;
  onSelect(id: string): void;
  onSelectInterface?(id: string | null): void;
  operationEvidence?(provider: string, interfaceName: string, operation: string): ReactNode;
}

function Body({ selection, artifact, review, onSelect, onSelectInterface, operationEvidence }: BodyProps) {
  switch (selection.kind) {
    case "dependency": return <DependencyPanel dependency={selection.dependency} onSelect={onSelect} />;
    case "interface": return <InterfacePanel model={selection.model} onSelect={onSelect} operationEvidence={operationEvidence} />;
    case "component": return <ComponentPanel model={selection.model} onSelect={onSelect}
      onSelectInterface={onSelectInterface} artifact={artifact} review={review} />;
    case "scope": return <ScopePanel model={selection.model} />;
    case "missing": return <Muted>Select an item of the current view.</Muted>;
  }
}

export function DesignInspector({
  scope, selectedId, selectedInterfaceId = null, selectedDependency, artifact, review, onSelect, onSelectInterface, operationEvidence,
}: DesignInspectorProps) {
  const selection = resolveSelection(scope, selectedId, selectedDependency, selectedInterfaceId);
  const head = panelHead(selection, artifact === undefined);
  return <section className="di" aria-label="Design inspector">
    <header className="di-head">
      <span className="di-label">{head.label}</span>
      <h2 className="di-title">{head.title}</h2>
      {head.badges.length ? <ul className="di-chips" aria-label="Interface origin">
        {head.badges.map(badge => <li key={badge} className="di-chip di-badge">{badge}</li>)}
      </ul> : null}
      <p className="di-muted">{head.note}</p>
    </header>
    <div className="di-body">
      <Body selection={selection} artifact={artifact} review={review} onSelect={onSelect} onSelectInterface={onSelectInterface} operationEvidence={operationEvidence} />
    </div>
  </section>;
}

export function ExploreInterfaces({ scope, unavailable, operationEvidence, onClose, onSelect }: {
  scope: DesignScope | null; unavailable: string; onClose(): void; onSelect(id: string): void;
  operationEvidence(provider: string, interfaceName: string, operation: string): ReactNode;
}) {
  const [selected, setSelected] = useState<{ owner: string; id: string } | null>(null);
  return <section aria-label="Declared interfaces">
    <button type="button" onClick={onClose}>Back to Inspector</button>
    {scope ? <>
      <p>Declarations from the evaluated contract. Interfaces are not individually verified.</p>
      <p>Select an operation to request its implementation evidence.</p>
      <DesignInspector scope={scope} selectedId={scope.owner.id}
        selectedInterfaceId={selected?.owner === scope.owner.id ? selected.id : null} selectedDependency={null}
        operationEvidence={operationEvidence}
        onSelectInterface={id => setSelected(id ? { owner: scope.owner.id, id } : null)}
        onSelect={id => { onSelect(id); setSelected(null); }} />
    </> : <p role="status">{unavailable}</p>}
  </section>;
}
