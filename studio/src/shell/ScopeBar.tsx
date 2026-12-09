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

  const verification = !design ? workspace.verificationSummary : null;
  const revShort = verification?.contractRevision?.replace(/^[a-z0-9]+:/, "").slice(0, 8) ?? null;

  return <>
    <div className="studio-sub">
      <nav id="scope-breadcrumbs" className="studio-crumb" aria-label="Current scope">
        {chain.map((item, index) => {
          const shown = index === 0 && item.id === "system" && tree?.root.id === "system" ? tree.root : item;
          const name = itemLabel(shown, design, index === 0);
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
    </div>
    {verification ? <div className="studio-verification-strip" role="status" aria-label="Verification summary">
      <strong className="studio-verdict-badge" data-verdict={verification.status}>
        {verification.status.replace("_", " ")}
      </strong>
      <span>
        {verification.counts.FAIL} fail · {verification.counts.UNKNOWN} unknown · {verification.counts.PASS + verification.counts.CONDITIONAL_PASS} pass
      </span>
      <span title={verification.scope}>
        Scope: {verification.parts.length ? `${verification.parts.join(", ")} · ` : ""}{verification.scope}
      </span>
      <span title={verification.contractRevision ?? undefined}>
        Contract rev: <code>{revShort ?? "not recorded"}</code>
      </span>
      <span title={verification.snapshot}>
        Snapshot: <code>{verification.snapshot.slice(0, 8)}</code>
      </span>
      <span className="studio-freshness" data-freshness={verification.freshness}>
        Snapshot inputs: {verification.freshness} ({verification.kind === "current" ? "matches tree" : "historical"})
      </span>
    </div> : null}
  </>;
}
