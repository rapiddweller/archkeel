import "./design-inspector.css";
import type { DesignInspectorProps } from "../../design-model/contracts.js";
import { ComponentPanel, DependencyPanel, InterfacePanel, ScopePanel } from "./Panels.js";
import { Muted } from "./parts.js";
import { panelHead, resolveSelection } from "./view-model.js";
import type { Selection } from "./view-model.js";

export { ContractJsonView } from "./ContractJson.js";

interface BodyProps {
  selection: Selection;
  onSelect(id: string): void;
  onSelectInterface?(id: string | null): void;
}

function Body({ selection, onSelect, onSelectInterface }: BodyProps) {
  switch (selection.kind) {
    case "dependency": return <DependencyPanel dependency={selection.dependency} onSelect={onSelect} />;
    case "interface": return <InterfacePanel model={selection.model} onSelect={onSelect} />;
    case "component": return <ComponentPanel model={selection.model} onSelect={onSelect} onSelectInterface={onSelectInterface} />;
    case "scope": return <ScopePanel model={selection.model} />;
    case "missing": return <Muted>Select an item of the current view.</Muted>;
  }
}

export function DesignInspector(
  { scope, selectedId, selectedInterfaceId = null, selectedDependency, onSelect, onSelectInterface }: DesignInspectorProps,
) {
  const selection = resolveSelection(scope, selectedId, selectedDependency, selectedInterfaceId);
  const head = panelHead(selection);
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
      <Body selection={selection} onSelect={onSelect} onSelectInterface={onSelectInterface} />
    </div>
  </section>;
}
