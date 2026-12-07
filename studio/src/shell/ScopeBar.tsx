import { Fragment, type ReactNode } from "react";
import type { Workspace } from "../workspace/contracts.js";
import { views, viewOwner } from "../workspace/design-navigation.js";
import type { DesignScope } from "../design-model/contracts.js";
import { itemLabel } from "./ArchitectureTree.js";

export function ScopeBar({ workspace, designScope, children }: {
  workspace: Workspace; designScope: DesignScope | null; children?: ReactNode;
}) {
  const { tree, scope, view } = workspace;
  const design = workspace.mode === "design";
  const owner = designScope?.owner ?? scope.at(-1);
  const shownView = designScope?.view ?? view;
  const publishedChain = design && owner && tree ? tree.chain(owner.id) : [];
  const chain = publishedChain.length ? publishedChain : scope;
  const interfaceLabel = design && shownView === "interface" && owner;

  return <div className="studio-sub">
    <nav id="scope-breadcrumbs" className="studio-crumb" aria-label="Current scope">
      {chain.map((item, index) => {
        const name = itemLabel(item, design, index === 0);
        const current = index === chain.length - 1 && !interfaceLabel;
        return <Fragment key={item.id}>
          {index ? <span aria-hidden="true">/</span> : null}
          {current ? <strong aria-current="page">{name}</strong>
            : <button type="button" onClick={() => {
              if (design) workspace.open(item);
              else workspace.up(index);
            }}>{name}</button>}
        </Fragment>;
      })}
      {interfaceLabel ? <><span aria-hidden="true">/</span>
        <strong aria-current="page">{itemLabel(interfaceLabel, true)} interface</strong></> : null}
    </nav>
    {design ? <div className="studio-seg" role="group" aria-label="UML diagrams">
      <span>UML diagrams</span>
      {views.map(({ id, label, refusal }) => {
        const enabled = id === "system" || !!(tree && owner && viewOwner(id, tree, owner, workspace.selection));
        return <button key={id} type="button" disabled={!enabled} aria-pressed={shownView === id}
          title={enabled ? undefined : refusal} onClick={() => workspace.setView(id)}>{label}</button>;
      })}
    </div> : null}
    {children}
  </div>;
}
