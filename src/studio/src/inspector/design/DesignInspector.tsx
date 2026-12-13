import "./design-inspector.css";
import type { ReactNode } from "react";
import type { DesignInspectorProps, DesignReviewContext } from "../../design-model/contracts.js";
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
  onShowAccess?(provider: string, consumer: string | null): void;
}

function Body({ selection, artifact, review, onSelect, onSelectInterface, operationEvidence, onShowAccess }: BodyProps) {
  switch (selection.kind) {
    case "dependency": return <DependencyPanel dependency={selection.dependency} onSelect={onSelect} />;
    case "interface": return <InterfacePanel model={selection.model} onSelect={onSelect} operationEvidence={operationEvidence} onShowAccess={onShowAccess} />;
    case "component": return <ComponentPanel model={selection.model} onSelect={onSelect}
      onSelectInterface={onSelectInterface} artifact={artifact} review={review} />;
    case "scope": return <ScopePanel model={selection.model} />;
    case "missing": return <Muted>Select an item of the current view.</Muted>;
  }
}

export function DesignInspector({
  scope, selectedId, selectedInterfaceId = null, selectedDependency, artifact, review, onSelect, onSelectInterface, operationEvidence, onShowAccess,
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
      <Body selection={selection} artifact={artifact} review={review} onSelect={onSelect} onSelectInterface={onSelectInterface} operationEvidence={operationEvidence} onShowAccess={onShowAccess} />
    </div>
  </section>;
}
