import { memberLines, type DesignDependency } from "../../design-model/contracts.js";
import { typeKindExplanation } from "../../model/studio-model.js";
import { Chips, ComponentButton, InterfaceRows, ItemButton, LinkRows, Muted, NO_OPERATION_LIST, Section, TextList, Through } from "./parts.js";
import { itemName } from "./view-model.js";
import type { ComponentModel, InterfaceModel } from "./view-model.js";

interface SelectProps {
  onSelect(id: string): void;
}

interface InterfaceSelectProps extends SelectProps {
  onSelectInterface?(id: string | null): void;
}

function Operations({ model }: { model: ComponentModel }) {
  if (model.operations.length === 0) return <Muted>No public operations declared.</Muted>;
  return <>
    <Chips names={model.operations.map(operation => operation.name)} label="Provided public operations" />
    <Muted>{`Declared by the public list of ${model.contractPath ?? "the component contract"}. No signatures or data types are published. This is not an interface.`}</Muted>
  </>;
}

function Declared({ title, lines, none }: { title: string; lines: readonly string[] | null; none: string }) {
  return <Section title={title}>
    {lines === null ? <Muted>Not published.</Muted> : lines.length ? <TextList lines={lines} /> : <Muted>{none}</Muted>}
  </Section>;
}

// The published node declares more requires than this view lists. Say so instead of implying a full list.
function OutsideView({ count }: { count: number }) {
  if (count === 0) return null;
  return <Muted>{`${count} more declared ${count === 1 ? "dependency is" : "dependencies are"} not listed in this view.`}</Muted>;
}

function InterfaceNotice({ model }: { model: ComponentModel }) {
  if (model.interfaceNotice === null) return null;
  return <p className="di-muted" role="status" data-interface-state={model.interfaceState}>{model.interfaceNotice}</p>;
}

export function ComponentPanel({ model, onSelect, onSelectInterface }: InterfaceSelectProps & { model: ComponentModel }) {
  return <>
    <Declared title="Responsibility" lines={model.responsibilities} none="None declared" />
    <Declared title="Forbidden responsibilities" lines={model.forbiddenResponsibilities} none="None declared" />
    <Section title="Component ID">
      <p className="di-mono">{model.componentId}</p>
      <p className="di-mono di-path">{model.contractPath ?? "No contract path published"}</p>
    </Section>
    <Section title="Provided public operations"><Operations model={model} /></Section>
    {model.interfaceNotice !== null ? <Section title="Interfaces"><InterfaceNotice model={model} /></Section> : null}
    {model.providedInterfaces.length ? <Section title="Provided interfaces">
      <InterfaceRows rows={model.providedInterfaces} onSelectInterface={onSelectInterface} />
    </Section> : null}
    {model.requiredInterfaces.length ? <Section title="Required interfaces">
      <InterfaceRows rows={model.requiredInterfaces} onSelectInterface={onSelectInterface} />
    </Section> : null}
    <Section title="Required providers">
      <LinkRows links={model.providers} onSelect={onSelect} empty="No declared dependencies." />
      <OutsideView count={model.providersOutsideView} />
    </Section>
    <Section title="Consumers">
      <LinkRows links={model.consumers} onSelect={onSelect} empty="No declared consumers." />
    </Section>
    <Muted>Observed usage: not measured. A Target has no source verification.</Muted>
  </>;
}

export function ScopePanel({ model }: { model: ComponentModel }) {
  return <>
    <Declared title="Responsibility" lines={model.responsibilities} none="None declared" />
    <Section title="Provided public operations"><Operations model={model} /></Section>
    <InterfaceNotice model={model} />
    <Muted>Select a component, an interface or a dependency to see its published details.</Muted>
  </>;
}

export function InterfacePanel({ model, onSelect }: SelectProps & { model: InterfaceModel }) {
  return <>
    <Section title="Provider">
      {model.provider ? <ComponentButton component={model.provider} onSelect={onSelect} /> : <Muted>No provider published.</Muted>}
    </Section>
    <Section title="Operations">
      {model.operations.length === 0 ? <Muted>No operations published.</Muted> : <ul className="di-rows">
        {model.operations.map(entry => <li key={entry.operation.id} className="di-row">
          <code className="di-signature">{entry.line}</code>
          {entry.signed ? null : <span className="di-muted">No signature published.</span>}
        </li>)}
      </ul>}
    </Section>
    <Section title="Data types">
      {model.dataTypes.length === 0 ? <Muted>No data types published.</Muted> : <ul className="di-rows">
        {model.dataTypes.map(row => {
          const help = typeKindExplanation(row.type.kind);
          const members = memberLines(row.type);
          return <li key={row.type.id} className="di-row">
            <span className="di-chip">{row.type.name}</span>{" "}
            <span className="di-chip di-kind-badge" title={help?.summary} tabIndex={help ? 0 : undefined}
              data-type-kind={row.type.kind}>
              {help?.title ?? row.type.kind}
              {help ? <span className="di-kind-tooltip" role="tooltip">{help.summary}</span> : null}
            </span>
            <code className="di-mono di-path">{row.type.qualifiedName}</code>
            {help ? <small className="di-note di-type-help">{help.summary}</small> : null}
            {members.length > 0 ? <code className="di-mono">{members.join(" · ")}</code> : null}
            <small className="di-note">
              {row.referencedBy.length ? `referenced by ${row.referencedBy.join(", ")}` : "referenced by: none published"}
            </small>
          </li>;
        })}
      </ul>}
    </Section>
    <Section title="Consumers">
      {model.consumers.length === 0 ? <Muted>No consumers published.</Muted> : <ul className="di-rows">
        {model.consumers.map(row => <li key={`${row.ref.id}:${row.basis}`} className="di-row">
          <ComponentButton component={row.ref} onSelect={onSelect} />
          <span className="di-chip di-basis">{row.basisLabel}</span>
          {row.used.length ? <Chips names={row.used} label={`Operations used by ${row.ref.name}`} /> :
            <span className="di-muted">{NO_OPERATION_LIST}</span>}
        </li>)}
      </ul>}
    </Section>
    {model.provider?.item ? <Section title={`Required providers of ${itemName(model.provider.item)}`}>
      <LinkRows links={model.requiredProviders} onSelect={onSelect} empty="No declared dependencies." />
    </Section> : null}
    {model.footnote ? <Muted>{model.footnote}</Muted> : null}
  </>;
}

export function DependencyPanel({ dependency, onSelect }: SelectProps & { dependency: DesignDependency }) {
  const grantedOps = dependency.grantedOperations ?? dependency.through;
  const typeBindings = dependency.typeBindings ?? [];
  const projected = dependency.projectedFrom ?? [];
  return <>
    <Section title="Consumer → provider">
      <ul className="di-rows">
        <li className="di-row"><span className="di-sublabel">Consumer</span><ItemButton item={dependency.source} onSelect={onSelect} /></li>
        <li className="di-row"><span className="di-sublabel">Provider</span><ItemButton item={dependency.target} onSelect={onSelect} /></li>
      </ul>
    </Section>
    <Section title="Granted operations">
      {grantedOps.length ? <Chips names={grantedOps} label="Granted operations" />
        : typeBindings.length ? <Muted>No operations granted (types only).</Muted>
        : <Through names={grantedOps} label="Granted operations" />}
    </Section>
    {typeBindings.length > 0 ? <Section title={`Type bindings (${typeBindings.length})`}>
      <Chips names={typeBindings} label="Auto-granted type bindings" />
      <Muted>Auto-granted provider types and constants. Not counted as granted operations.</Muted>
    </Section> : null}
    {projected.length > 0 ? <Section title="Underlying declared grants">
      <ul className="di-rows">
        {projected.map(grant => <li key={`${grant.sourceId}->${grant.targetId}`} className="di-row">
          <span className="di-mono">{grant.sourceName} → {grant.targetName}</span>
          {grant.grantedOperations.length ? <Chips names={grant.grantedOperations} label={`Operations for ${grant.sourceName} to ${grant.targetName}`} />
            : <span className="di-muted">No operations listed</span>}
          {grant.rationale ? <small className="di-note">{grant.rationale}</small> : null}
        </li>)}
      </ul>
    </Section> : null}
    <Section title="Rationale">
      {dependency.rationale ? <p className="di-text">{dependency.rationale}</p> : <Muted>No rationale published.</Muted>}
    </Section>
    <Section title="Observed usage / communication">
      <Muted>Declared design intent only. Switch to Explore mode to inspect measured static imports and calls; cross-process declarations do not prove static imports or runtime callers.</Muted>
    </Section>
  </>;
}
