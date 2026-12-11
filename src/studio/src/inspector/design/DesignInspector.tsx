import "./design-inspector.css";
import { useState, type ReactNode } from "react";
import type { DesignInspectorProps, DesignReviewContext, DesignScope } from "../../design-model/contracts.js";
import type { ArtifactKind } from "../../model/studio-model.js";
import { ComponentPanel, DependencyPanel, InterfacePanel, ScopePanel } from "./Panels.js";
import { InterfaceRows, Muted } from "./parts.js";
import { itemName, panelHead, providedInterfaces, resolveSelection } from "./view-model.js";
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

export function ExploreInterfaces({ scope, unavailable, operationEvidence, accessPanel, onShowAccess, onCloseAccess, onClose, onSelect }: {
  scope: DesignScope | null; unavailable: string; onClose(): void; onSelect(id: string): void;
  operationEvidence(provider: string, interfaceName: string, operation: string): ReactNode;
  accessPanel: ReactNode; onCloseAccess(): void;
  onShowAccess(provider: string, consumer: string | null): void;
}) {
  const [selected, setSelected] = useState<{ owner: string; id: string } | null>(null);
  const selectedInterface = selected && selected.owner === scope?.owner.id ? selected.id : null;
  const choose = (id: string | null) => setSelected(scope && id ? { owner: scope.owner.id, id } : null);
  const groups = scope && scope.members.length ? [scope.owner, ...scope.members]
    .map(provider => ({ provider, rows: providedInterfaces(scope, provider.id) }))
    .filter(group => group.rows.length) : [];
  return <section className="di-explore-interfaces" aria-label="Declared interfaces">
    <button type="button" onClick={onClose}>Back to map</button>
    {scope ? <>
      <p className="di-interface-provenance">Evaluated contract · declared interfaces</p>
      {accessPanel ? <>
        <button type="button" onClick={onCloseAccess}>Back to interface</button>
        {accessPanel}
      </> : scope.members.length > 0 && !selectedInterface ? <>
        <h2>Interfaces in {itemName(scope.owner)}</h2>
        {(scope.interfaces.state === "partial" || scope.interfaces.state === "unknown") &&
          <p role="status">{scope.interfaces.reason}</p>}
        {groups.length === 0 && (scope.interfaces.state === "empty" || scope.interfaces.state === "complete") &&
          <p>No interfaces published for this component or its direct children.</p>}
        {groups.map(({ provider, rows }) => <section key={provider.id} className="di-provider" aria-label={itemName(provider)}>
          <h3>{itemName(provider)}</h3>
          <InterfaceRows rows={rows} onSelectInterface={choose} />
        </section>)}
      </> : <>
        {selectedInterface && scope.members.length > 0 &&
          <button type="button" onClick={() => choose(null)}>Back to interfaces in {itemName(scope.owner)}</button>}
        <DesignInspector scope={scope} selectedId={scope.owner.id}
          selectedInterfaceId={selectedInterface} selectedDependency={null}
          operationEvidence={operationEvidence} onShowAccess={onShowAccess}
          onSelectInterface={choose}
          onSelect={id => { onSelect(id); setSelected(null); }} />
      </>}
    </> : <p role="status">{unavailable}</p>}
  </section>;
}
