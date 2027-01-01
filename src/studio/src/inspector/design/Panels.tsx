import type { ReactNode } from "react";
import { typePresentation, type DesignDependency, type DesignReviewContext } from "../../design-model/contracts.js";
import { memberLabels } from "../../model/review-model.js";
import { typeKindExplanation, type ArtifactKind } from "../../model/studio-model.js";
import { Chips, ComponentButton, InterfaceRows, ItemButton, LinkRows, Muted, NO_OPERATION_LIST, Section, TextList, Through } from "./parts.js";
import { itemName } from "./view-model.js";
import type { ComponentModel, InterfaceModel } from "./view-model.js";

interface SelectProps {
  onSelect(id: string): void;
}

interface InterfaceSelectProps extends SelectProps {
  onSelectInterface?(id: string | null): void;
  artifact?: ArtifactKind;
  review?: DesignReviewContext;
}

function Operations({ model }: { model: ComponentModel }) {
  if (model.operations.length === 0) return <Muted>No raw flat bindings declared.</Muted>;
  return <>
    <Chips names={model.operations.map(operation => operation.name)} label="Raw flat bindings (public list)" />
    <Muted>
      {model.hasPublishedSignaturesOrTypes
        ? `Raw flat bindings from ${model.contractPath ?? "the component contract"}. See Provided interfaces above for published typed signatures and data types.`
        : model.hasTypedInterfaces
          ? `Raw flat bindings from ${model.contractPath ?? "the component contract"}. Typed interface declarations are listed in Provided interfaces above.`
          : `Declared by the public list of ${model.contractPath ?? "the component contract"}. No signatures or data types are published. This is not an interface.`}
    </Muted>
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

function ProvidedInterfaceDisclosures({ details }: { details: readonly InterfaceModel[] }) {
  if (details.length === 0) return null;
  return <div className="di-disclosures">
    {details.map(iface => (
      <details key={iface.declared.id} className="di-disclosure">
        <summary>
          {iface.name}: operations ({iface.operations.length}) &amp; data types ({iface.dataTypes.length})
        </summary>
        {iface.operations.length > 0 ? (
          <ul className="di-rows">
            {iface.operations.map(entry => (
              <li key={entry.operation.id} className="di-row">
                <code className="di-signature">{entry.line}</code>
                {entry.signed ? null : <span className="di-muted">No signature published.</span>}
              </li>
            ))}
          </ul>
        ) : <Muted>No operations published.</Muted>}
        {(iface.declared.uses ?? []).map(use => <p key={use.type}><code>{use.type}: {memberLabels(use).join(", ")}</code></p>)}
        {iface.dataTypes.length > 0 ? (
          <ul className="di-rows">
            {iface.dataTypes.map(row => {
              const { caption, members } = typePresentation(row.type);
              return (
                <li key={row.type.id} className="di-row">
                  <span className="di-chip">{caption}</span>{" "}
                  <span className="di-muted">{row.type.kind}</span>
                  {members.length > 0 ? (
                    <details>
                      <summary>Members ({members.length})</summary>
                      <code className="di-signature">{members.join("\n")}</code>
                    </details>
                  ) : null}
                </li>
              );
            })}
          </ul>
        ) : null}
      </details>
    ))}
  </div>;
}

function ownershipLabel(value: number | null): string {
  return value === null ? "not measured" : String(value);
}

function OwnershipCounts({ item }: { item: ComponentModel["item"] }) {
  if (
    item.direct_module_count === undefined &&
    item.module_count === undefined &&
    item.direct_child_count === undefined
  ) {
    return null;
  }
  return <Section title="Ownership and scope">
    <dl className="di-rows">
      {item.direct_module_count !== undefined ? <div className="di-row"><dt className="di-sublabel">Direct modules</dt><dd>{ownershipLabel(item.direct_module_count)}</dd></div> : null}
      {item.module_count !== undefined ? <div className="di-row"><dt className="di-sublabel">Subtree modules</dt><dd>{ownershipLabel(item.module_count)}</dd></div> : null}
      {item.direct_child_count !== undefined ? <div className="di-row"><dt className="di-sublabel">Direct subcomponents</dt><dd>{ownershipLabel(item.direct_child_count)}</dd></div> : null}
    </dl>
  </Section>;
}

export function ComponentPanel({
  model, onSelect, onSelectInterface, artifact, review,
}: InterfaceSelectProps & { model: ComponentModel }) {
  const resp = model.responsibilities;
  const totalRespChars = resp ? resp.reduce((sum, line) => sum + line.length, 0) : 0;
  const hasLongResp = Boolean(resp && (resp.length > 3 || totalRespChars > 240));
  const shownResp = hasLongResp && resp ? [resp[0]] : resp;
  const reviewData = artifact !== "target" && review?.data?.verification_evidence_present ? review.data : null;
  return <>
    <OwnershipCounts item={model.item} />
    <Section title="Purpose">
      {shownResp === null ? <Muted>Not published.</Muted>
        : shownResp.length ? <TextList lines={shownResp} /> : <Muted>None declared</Muted>}
      <details className="di-disclosure">
        <summary>{hasLongResp ? `All responsibilities (${resp?.length ?? 0}), forbidden boundaries & identity` : "Forbidden boundaries & component identity"}</summary>
        {hasLongResp && resp ? <TextList lines={resp} /> : null}
        <h4 className="di-sublabel">Forbidden responsibilities</h4>
        {model.forbiddenResponsibilities === null ? <Muted>Not published.</Muted>
          : model.forbiddenResponsibilities.length ? <TextList lines={model.forbiddenResponsibilities} /> : <Muted>None declared</Muted>}
        <h4 className="di-sublabel">Component ID</h4>
        <p className="di-mono">{model.componentId}</p>
        <p className="di-mono di-path">{model.contractPath ?? "No contract path published"}</p>
      </details>
    </Section>
    <Section title="Provided interfaces">
      {model.providedInterfaces.length ? (
        <>
          <InterfaceRows rows={model.providedInterfaces} onSelectInterface={onSelectInterface} />
          <ProvidedInterfaceDisclosures details={model.providedInterfaceDetails} />
        </>
      ) : model.interfaceNotice !== null ? <InterfaceNotice model={model} /> : <Muted>No interfaces published.</Muted>}
      {model.operations.length > 0 ? (
        <details className="di-disclosure">
          <summary>Raw flat bindings ({model.operations.length})</summary>
          <Operations model={model} />
        </details>
      ) : null}
    </Section>
    <Section title="Consumer components">
      <LinkRows links={model.consumers} onSelect={onSelect} empty="No declared consumers." />
    </Section>
    <Section title="Required dependencies">
      {model.requiredInterfaces.length ? (
        <InterfaceRows rows={model.requiredInterfaces} onSelectInterface={onSelectInterface} />
      ) : null}
      <LinkRows links={model.providers} onSelect={onSelect} empty="No declared dependencies." />
      <OutsideView count={model.providersOutsideView} />
    </Section>
    <OwnershipCounts item={model.item} />
    {reviewData ? (
      <Section title="Relevant verification findings">
        {reviewData.component_boundary ? (
          <Muted>
            Boundary: {reviewData.component_boundary.inbound_grants} inbound grants ·{" "}
            {reviewData.component_boundary.outbound_grants} outbound grants ·{" "}
            {reviewData.component_boundary.cross_component_relationships ?? "not measured"} cross-component relationships
          </Muted>
        ) : null}
        {reviewData.findings.length === 0 ? <Muted>No Eval findings for this component.</Muted> : (
          <ul className="di-rows">
            {reviewData.findings.map((finding, idx) => (
              <li key={finding.id ?? `${finding.rule}:${idx}`} className="di-row">
                <strong>{finding.id ?? "finding"}</strong> · <code>{finding.rule}</code>
                <small className="di-note">{finding.cause}</small>
                {finding.observed_binding ? <code className="di-mono">{finding.observed_binding}</code> : null}
                {finding.guidance ? <small className="di-note">{finding.guidance}</small> : null}
              </li>
            ))}
          </ul>
        )}
      </Section>
    ) : artifact === "target" ? (
      <Muted>Observed usage: not measured. A Target has no source verification.</Muted>
    ) : (
      <Section title="Relevant verification findings">
        <Muted>{review?.status === "loading" ? "Loading verification findings…" : "No verification findings loaded."}</Muted>
      </Section>
    )}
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

export function InterfacePanel({ model, onSelect, operationEvidence, onShowAccess }: SelectProps & {
  model: InterfaceModel;
  operationEvidence?(provider: string, interfaceName: string, operation: string): ReactNode;
  onShowAccess?(provider: string, consumer: string | null): void;
}) {
  const provider = model.declared.providerId;
  return <>
    <Section title="Provider">
      {model.provider ? <ComponentButton component={model.provider} onSelect={onSelect} /> : <Muted>No provider published.</Muted>}
    </Section>
    <Section title="Operations">
      {model.operations.length === 0 ? <Muted>No operations published.</Muted> : <ul className="di-rows">
        {model.operations.map(entry => <li key={entry.operation.id} className="di-row">
          <code className="di-signature">{entry.line}</code>
          {entry.signed ? null : <span className="di-muted">No signature published.</span>}
          {operationEvidence && model.declared.providerId
            ? operationEvidence(model.declared.providerId, model.declared.name, entry.operation.name) : null}
        </li>)}
      </ul>}
    </Section>
    {(model.declared.uses?.length ?? 0) > 0 ? <Section title="Interface type members">
      {model.declared.uses?.map(use => <p key={use.type}><code>{use.type}: {memberLabels(use).join(", ")}</code></p>)}
      <Muted>A whole-interface selector includes these members. An operation selector does not.</Muted>
    </Section> : null}
    <Section title="Data types">
      {model.dataTypes.length === 0 ? <Muted>No data types published.</Muted> : <ul className="di-rows">
        {model.dataTypes.map(row => {
          const help = typeKindExplanation(row.type.kind);
          const { caption, members } = typePresentation(row.type);
          return <li key={row.type.id} className="di-row">
            <span className="di-chip">{row.type.name}</span>{" "}
            <span className="di-chip di-kind-badge" title={help?.summary} tabIndex={help ? 0 : undefined}
              data-type-kind={row.type.kind}>
              {help?.title ?? row.type.kind}
              {help ? <span className="di-kind-tooltip" role="tooltip">{help.summary}</span> : null}
            </span>
            <code className="di-mono di-path">{caption}</code>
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
      {onShowAccess && provider && <button type="button" onClick={() => onShowAccess(provider, null)}>
        Review observed accesses to provider
      </button>}
      {onShowAccess && provider && <Muted>A missing call does not prove disuse.</Muted>}
      {model.incompleteNotice && <p className="di-muted" role="status">{model.incompleteNotice}</p>}
      {model.consumers.length === 0 && !model.incompleteNotice && <Muted>No consumers published.</Muted>}
      {model.consumers.length > 0 && <ul className="di-rows">
        {model.consumers.map(row => <li key={`${row.ref.id}:${row.basis}`} className="di-row">
          <ComponentButton component={row.ref} onSelect={onSelect} />
          <span className="di-chip di-basis">{row.basisLabel}</span>
          {onShowAccess && provider && <button type="button" onClick={() => onShowAccess(provider, row.ref.id)}>
            Review accesses from {row.ref.name}
          </button>}
          {row.used.length ? <Chips names={row.used} label={`Declared operations for ${row.ref.name}`} /> :
            row.members.length ? null : <span className="di-muted">{NO_OPERATION_LIST}</span>}
          {row.members.length ? <Chips names={row.members} label={`Declared members for ${row.ref.name}`} /> : null}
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
  const grantedOps = dependency.grantedOperations;
  const grantedConstants = dependency.grantedConstants ?? [];
  const typeBindings = dependency.typeBindings ?? [];
  const projected = dependency.projectedFrom ?? [];
  return <>
    <Section title="Consumer → provider">
      <ul className="di-rows">
        <li className="di-row"><span className="di-sublabel">Consumer</span><ItemButton item={dependency.source} onSelect={onSelect} /></li>
        <li className="di-row"><span className="di-sublabel">Provider</span><ItemButton item={dependency.target} onSelect={onSelect} /></li>
      </ul>
    </Section>
    <Section title="Grant selectors">
      {dependency.planned ? <Muted>Planned grant. This grant is not active.</Muted> : null}
      <Through names={dependency.through} label="Grant selectors" />
    </Section>
    {grantedOps !== undefined ? <Section title="Granted operations">
      {grantedOps.length ? <Chips names={grantedOps} label="Granted operations" />
        : typeBindings.length || grantedConstants.length ? <Muted>No operations granted.</Muted>
        : <Through names={grantedOps} label="Granted operations" />}
    </Section> : null}
    {grantedConstants.length > 0 ? <Section title="Granted constants">
      <Chips names={grantedConstants} label="Granted constants" />
    </Section> : null}
    {typeBindings.length > 0 ? <Section title={`Type bindings (${typeBindings.length})`}>
      <Chips names={typeBindings} label="Auto-granted type bindings" />
      <Muted>Auto-granted provider types.</Muted>
    </Section> : null}
    {projected.length > 0 ? <Section title="Underlying declared grants">
      <ul className="di-rows">
        {projected.map(grant => <li key={`${grant.sourceId}->${grant.targetId}`} className="di-row">
          <span className="di-mono">{grant.sourceName} → {grant.targetName}</span>
          {grant.planned ? <span className="di-muted">Planned grant (not active)</span> : null}
          {grant.through.length ? <Chips names={grant.through} label={`Selectors for ${grant.sourceName} to ${grant.targetName}`} />
            : <span className="di-muted">No operations listed</span>}
          {grant.grantedConstants?.length ? <Chips names={grant.grantedConstants} label={`Constants for ${grant.sourceName} to ${grant.targetName}`} /> : null}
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
