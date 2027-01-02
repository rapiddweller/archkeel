import "./inspector.css";
import { useCallback, useEffect, useRef, useState } from "react";
import type { InspectorProps } from "../workspace/contracts.js";
import { inventoryStatus, memberInventory, typeKindExplanation } from "../model/studio-model.js";
import { errorType } from "../model/type-shape.js";
import { ObservedSurface } from "./ObservedSurface.js";
import { attributeCoverage, classifierLabel, enumMembers, isCallable, isTypeDefinition, visibilityLabel } from "./ObservedSurfaceModel.js";
import { Callers } from "./Callers.js";
import type { CallMapViewState } from "./CallMap.js";
import { OutgoingCalls } from "./OutgoingCalls.js";
import { Relations } from "./Relations.js";
import { InterfaceAccesses, RelationshipReview } from "./RelationshipReview.js";
import { endpointLabel, SelectedRelation } from "./SelectedRelation.js";
import { SignatureType } from "./SignatureType.js";
import { Planned, Surface } from "./Surface.js";
import { useOperationEvidence, Source } from "./Source.js";
import { SourceComparison, type SourceLocation } from "./SourceComparison.js";
import { count, identity, mapConnections, ownershipRows, relationKind, unpublished } from "./view-model.js";

export { InterfaceAccesses, useOperationEvidence, RelationshipReview, Source };

export function sourceForLeaf(response: InspectorProps["response"], onDependencies?: () => void) {
  const item = response.scope_chain.at(-1);
  if (!item || (item.kind !== "module" && !item.module) || response.items.length || response.groups.length ||
    ((response.stubs.length || response.edges.length) && !item.source && !item.declaration_evidence?.length)) return null;
  return <article className="studio-leaf-source" aria-label="Definition source">
    <header><span>{classifierLabel(item)} · {item.language ?? "Language unpublished"}</span>
      <h2>{item.display_name ?? item.name}</h2></header>
    {(!response.scope_complete || response.scope_truncated || response.coverage?.complete !== true || response.coverage.truncated) &&
      <p className="inspector-muted" role="status">Incomplete scope. Additional contents or connections may be missing.</p>}
    {(response.edges.length > 0 || response.stubs.length > 0) && <p>
      {response.edges.length} relationship records · {response.edges.filter(edge => edge.drawn).length} marked for drawing
      {" · "}{response.stubs.length} outside {response.stubs.length === 1 ? "endpoint" : "endpoints"}{" "}
      {onDependencies && <button type="button" onClick={onDependencies}>Review dependencies</button>}
    </p>}
    {item.declaration_evidence?.length ? item.declaration_evidence.map((site, index) =>
      <Source key={site.evidence_id} snapshot={response.snapshot} reference={site.reference} language={item.language}
        path={site.path} line={site.line} label={`${site.path}:${site.line}`} autoOpen={index === 0} />)
      : <Source snapshot={response.snapshot} reference={item.source} language={item.language} autoOpen />}
  </article>;
}

export function Inspector({
  item, edge, bundle, relationshipContext, review, entity, artifact, response, backTo, revealError,
  onOpen, onSelect, onSelectEntity, onOpenDefinition, onOpenRelated, onBack,
}: InspectorProps) {
  const [mapSnapshot, setMapSnapshot] = useState<string | null>(null);
  // Location A stays pinned while the selection changes, and only within one snapshot.
  const [pinned, setPinned] = useState<SourceLocation | null>(null);
  const asideRef = useRef<HTMLElement>(null);
  const mapOpenerRef = useRef<HTMLButtonElement>(null);
  const callMapStateRef = useRef(new Map<string, CallMapViewState>());
  const viewStateRef = useRef(new Map<string, { scrollTop: number; callersOpen: boolean }>());
  const pendingScrollRef = useRef<{ key: string; scrollTop: number } | null>(null);
  const itemKey = item ? `${response.snapshot}:${item.id}` : null;
  const savedView = itemKey ? viewStateRef.current.get(itemKey) : undefined;
  const scrollContainer = useCallback(() => {
    const host = asideRef.current?.closest(".studio-inspector-content");
    return host instanceof HTMLElement ? host : asideRef.current;
  }, []);
  const saveCurrentView = useCallback(() => {
    if (!itemKey) return;
    const prev = viewStateRef.current.get(itemKey);
    viewStateRef.current.set(itemKey, {
      scrollTop: scrollContainer()?.scrollTop ?? 0,
      callersOpen: prev?.callersOpen ?? false,
    });
  }, [itemKey, scrollContainer]);
  const handleCallersOpenChange = useCallback((open: boolean) => {
    if (!itemKey) return;
    const prev = viewStateRef.current.get(itemKey);
    viewStateRef.current.set(itemKey, {
      scrollTop: scrollContainer()?.scrollTop ?? prev?.scrollTop ?? 0,
      callersOpen: open,
    });
  }, [itemKey, scrollContainer]);
  const restoreSavedScroll = useCallback(() => {
    const pending = pendingScrollRef.current;
    const target = scrollContainer();
    if (!pending || pending.key !== itemKey || !target) return;
    target.scrollTop = pending.scrollTop;
    pendingScrollRef.current = null;
  }, [itemKey, scrollContainer]);
  useEffect(() => {
    if (!itemKey) return;
    const saved = viewStateRef.current.get(itemKey);
    if (!saved) {
      pendingScrollRef.current = null;
      return;
    }
    if (saved.callersOpen) {
      pendingScrollRef.current = { key: itemKey, scrollTop: saved.scrollTop };
    } else if (scrollContainer()) {
      const target = scrollContainer();
      if (target) target.scrollTop = saved.scrollTop;
      pendingScrollRef.current = null;
    }
  }, [itemKey, scrollContainer]);
  const handleOpenRelated = useCallback((id: string) => {
    saveCurrentView();
    onOpenRelated(id);
  }, [saveCurrentView, onOpenRelated]);
  const handleOpenDefinition = useCallback((id: string) => {
    saveCurrentView();
    onOpenDefinition(id);
  }, [saveCurrentView, onOpenDefinition]);
  const closeMap = useCallback(() => {
    setMapSnapshot(null);
    requestAnimationFrame(() => mapOpenerRef.current?.focus());
  }, []);
  const pin = pinned?.snapshot === response.snapshot ? pinned : null;
  const callable = item ? isCallable(item) : false;
  const allowMap = callable && !entity && !edge && !bundle && !relationshipContext && artifact !== "target";
  if (mapSnapshot && (!allowMap || mapSnapshot !== response.snapshot)) setMapSnapshot(null);
  if (!item && !edge && !bundle && !relationshipContext && !entity) {
    return <aside aria-label="Inspector">Select an item or relation.</aside>;
  }
  const details = item ? identity(item) : null;
  const source = item?.source;
  const definition = !!item?.module;
  const moduleSource = item?.kind === "module" && item.id === response.parent;
  const typeDefinition = item ? isTypeDefinition(item) : false;
  const error = errorType(item?.returns_shape, item?.returns_error_index);
  const known = [...response.items, ...response.groups, ...response.stubs, ...response.scope_chain];
  const coverage = response.coverage;
  const complete = coverage?.complete === true && coverage.truncated !== true;
  const relationProps = { snapshot: response.snapshot, onOpenRelated: handleOpenRelated, parts: coverage?.parts, complete, artifact };
  const scoped = item && (item.kind === "component" || item.kind === "part" ||
    response.groups.some(group => group.id === item.id));
  const connections = item && scoped ? mapConnections(response.edges, known, item.id) : null;
  const relTitle = bundle
    ? `${bundle.source.display_name ?? bundle.source.name} → ${bundle.target.display_name ?? bundle.target.name}`
    : edge
      ? `${endpointLabel(edge.source, edge.source_display_name ?? edge.source_name, known)} → ${endpointLabel(edge.target, edge.target_display_name ?? edge.target_name, known)}`
      : relationshipContext
        ? `${relationshipContext.consumer || relationshipContext.sourceId} → ${relationshipContext.provider || relationshipContext.targetId || "Unresolved target"}`
        : null;
  const isRelationship = Boolean(bundle || edge || relationshipContext);
  const selectedRelation = bundle
    ? { kind: bundle.kind, kindLabel: bundle.kind, unresolvedTarget: false }
    : edge
      ? { kind: edge.kind, kindLabel: `${relationKind(edge.kind)} (${edge.kind})`, unresolvedTarget: edge.target === null }
      : undefined;
  const relationshipKey = [
    response.snapshot,
    relationshipContext?.consumer ?? "",
    relationshipContext?.provider ?? "",
    edge?.id ?? "",
    bundle ? `${bundle.source.id}:${bundle.target.id}:${bundle.kind}:${bundle.origin}` : "",
  ].join(":");
  const sourceDetails = item && <details open className="inspector-evidence">
    <summary>Source</summary>
    {!definition && !moduleSource && item.path && <p className="inspector-id">{item.path}</p>}
    {item.recorded_calls === null ? <p>Calls: {count(item.recorded_calls)}</p> :
      item.unresolved_calls && item.recorded_calls !== undefined ?
        <p>{item.unresolved_calls.toLocaleString()} of {item.recorded_calls.toLocaleString()} indexed calls have no linked target</p> : null}
    {item.declaration_evidence?.map((site, index) =>
      <Source key={site.evidence_id} autoOpen={definition && index === 0} snapshot={response.snapshot}
        language={item.language} reference={site.reference} path={site.path} line={site.line} label={`${site.path}:${site.line}`} />)}
    {source && !item.declaration_evidence?.some(site => site.reference === source) &&
      <Source autoOpen={moduleSource || (definition && !item.declaration_evidence?.length)}
        snapshot={response.snapshot} language={item.language} reference={source} />}
    {!source && !item.declaration_evidence?.length && <p className="inspector-muted">Source reference is not published.</p>}
  </details>;
  return <aside ref={asideRef} aria-label="Inspector" className="inspector" data-code={definition || moduleSource}>
    <header>
      <strong>
        {entity ? `«${entity.kind}»`
          : bundle ? bundle.kind
          : edge ? edge.kind
          : relationshipContext ? "relationship"
          : item && classifierLabel(item)}
      </strong>
      <h2>{entity ? entity.qualified_name : relTitle ?? item?.display_name ?? item?.name}</h2>
      {allowMap && <button ref={mapOpenerRef} className="open-call-map" type="button" onClick={() => setMapSnapshot(response.snapshot)}>
        Call map
      </button>}
    </header>
    {!entity && !isRelationship && item?.module && item.has_children && <button type="button"
      onClick={() => onOpen(item)}>Explore members</button>}
    {entity ? <aside className="ak-wb-uml-selection" aria-label="Declared UML selection">
      <button type="button" onClick={() => onSelectEntity(null)}>Close</button>
      <strong>{entity.qualified_name}</strong>
      <pre>{JSON.stringify(entity, null, 2)}</pre>
    </aside> : isRelationship ? <div key={relationshipKey}>
      <SelectedRelation edge={edge} bundle={bundle} response={response} known={known} complete={complete} />
      {review ? <RelationshipReview review={review} mode="pair" focus={relationshipContext?.focus}
        snapshot={response.snapshot} selectedRelation={selectedRelation} /> : null}
    </div> : item && <div key={`${response.snapshot}:${item.id}`}>
      {backTo ? <button type="button" onClick={onBack}>Back to {backTo.display_name ?? backTo.name}</button> : null}
      {revealError ? <p role="alert">{revealError}</p> : null}
      {definition ? pin && pin.item.id !== item.id
        ? <SourceComparison left={pin} right={{ snapshot: response.snapshot, item }} onClear={() => setPinned(null)}
          onOpenRelated={handleOpenRelated} />
        : pin ? <p role="status">Location A is pinned. Select another definition to compare.{" "}
          <button type="button" onClick={() => setPinned(null)}>Clear comparison</button></p>
        : <button type="button" onClick={() => setPinned({ snapshot: response.snapshot, item })}>Compare with another location</button>
        : null}
      {(definition || moduleSource) && sourceDetails}
      {callable ? <details open><summary>Operation</summary>
        {item.parameters?.length ? <ul>{item.parameters.map((parameter, index) => <li key={`${parameter.name}:${index}`}>
          {parameter.name}: <code><SignatureType shape={parameter.shape} text={parameter.annotation}
            language={item.language} onLink={handleOpenDefinition} /></code>
        </li>)}</ul> : item.parameters ? <p>No parameters are published.</p> :
          <p className="inspector-muted">Unknown: Parameters are not published.</p>}
        <p>Return: <code><SignatureType shape={item.returns_shape} text={item.returns}
          language={item.language} onLink={handleOpenDefinition} /></code></p>
        {error ? <p>Error type: <code><SignatureType shape={error} language={item.language} onLink={handleOpenDefinition} /></code></p> :
          <p className="inspector-muted">Error type is not published separately.</p>}
        <p>Signature complete: {item.signature_complete === undefined ? "not published" : item.signature_complete ? "yes" : "no"}</p>
      </details> : null}
      {typeDefinition ? <section><h3>Type definition</h3>
        <p>Visibility: {visibilityLabel(item.visibility_detail)}</p>
        {item.kind === "class" && <p className="inspector-muted">Method inventory: {inventoryStatus(memberInventory(item, "method"))}</p>}
        {(item.attributes !== undefined || item.enum_members === undefined) &&
          <p className="inspector-muted">Attribute inventory: {attributeCoverage(item)}</p>}
        {item.attributes?.length ? <details open><summary>Published fields ({item.attributes.length})</summary>
          <ul>{item.attributes.map((field, index) => <li key={index}>
            <strong>{field.name ?? "Name unpublished"}</strong>{field.annotation && <> · <code>{field.annotation}</code></>}
            {field.declaration_evidence?.length ? field.declaration_evidence.map(site =>
              <Source key={site.evidence_id} reference={site.reference} snapshot={response.snapshot}
                language={item.language} path={site.path} line={site.line} label={`${site.path}:${site.line}`} />)
              : <small className="inspector-muted"> · source unpublished</small>}
          </li>)}</ul>
        </details> : null}
        {item.enum_members !== undefined ? <>
          <p>Variants: <code>{enumMembers(item).join(", ") || "none published"}</code> · coverage UNKNOWN</p>
          <p className="inspector-muted" title={typeKindExplanation("enumeration")?.summary}>
            Enumeration: {typeKindExplanation("enumeration")?.summary}
          </p>
        </> : item.property_names !== undefined ? <>
          <p>Fields: <code>{item.property_names.join(", ") || "no names published"}</code>
            {item.members_complete === false ? " (the list is incomplete)" : null}</p>
          <p className="inspector-muted" title={typeKindExplanation("record")?.summary}>
            Record: {typeKindExplanation("record")?.summary}
          </p>
        </> : item.attributes?.length ? null : <>
          <p className="inspector-muted">Fields: not published</p>
          <p className="inspector-muted" title={typeKindExplanation("opaque")?.summary}>
            Opaque: {typeKindExplanation("opaque")?.summary}
          </p>
        </>}
      </section> : null}
      {callable || typeDefinition ? <section><h3>Used by</h3>
        {typeDefinition ? <>
          <p className="inspector-muted">Unknown: type uses are not published</p>
          <p>Owning module: <code>{item.module ?? "not published"}</code></p>
        </> : <Callers item={item} snapshot={response.snapshot} onOpenRelated={handleOpenRelated}
          initialOpen={savedView?.callersOpen} onOpenChange={handleCallersOpenChange}
          onBeforeNavigate={saveCurrentView} onLoaded={restoreSavedScroll}
          map={mapSnapshot === response.snapshot ? {
            close: closeMap, open: handleOpenDefinition, back: backTo ? onBack : undefined, revealError,
            incomplete: !complete || !response.scope_complete || !!coverage?.gaps?.length || !!coverage?.call_coverage_partial,
            savedState: itemKey ? callMapStateRef.current.get(itemKey) : undefined,
            onStateChange: state => { if (itemKey) callMapStateRef.current.set(itemKey, state); },
          } : undefined} />}
      </section> : null}
      {!definition && item.kind === "component" && ownershipRows(item).length > 0 ? <section aria-label="Ownership and scope"><h3>Ownership and scope</h3>
        <dl className="inspector-identity">
          {ownershipRows(item).map(row => <div key={row.label}><dt>{row.label}</dt><dd>{row.value}</dd></div>)}
        </dl>
      </section> : null}
      {!definition ? <section aria-label="Purpose"><h3>Purpose</h3>
        {item.kind === "component" && <p className="inspector-muted">Responsibilities describe design intent.
          Check the rule scope and granted operations separately. An import check cannot prove the absence of file reads.</p>}
        {item.responsibilities === undefined ? <p className="inspector-muted">Unknown: Responsibilities are not published.</p> :
          item.responsibilities.length ? <ul>{item.responsibilities.map(text => <li key={text}>{text}</li>)}</ul> : <p>None (confirmed)</p>}
        <details><summary>Forbidden responsibilities</summary>
          {item.forbidden_responsibilities === undefined ? <p className="inspector-muted">Unknown: Forbidden responsibilities are not published.</p> :
            item.forbidden_responsibilities.length ? <ul>{item.forbidden_responsibilities.map(text => <li key={text}>{text}</li>)}</ul> : <p>None (confirmed)</p>}
        </details>
      </section> : null}
      {(item.kind === "component" || item.kind === "part") && <section aria-label="Provided interfaces"><h3>Provided interfaces</h3>
        <Relations item={item} kind="interface" direction="in" title="Declared interfaces provided" projected={connections?.incoming} {...relationProps} />
        <Surface item={item} />
        {Array.isArray(item.planned) && <Planned names={item.planned} />}
      </section>}
      {(item.kind === "component" || item.kind === "part") && review ? (
        <section aria-label="Relevant verification findings"><h3>Relevant verification findings</h3>
          <RelationshipReview review={review} mode="component" />
        </section>
      ) : null}
      {!typeDefinition && !complete && <p className="inspector-muted" role="status">Unknown: Coverage is incomplete or not published.</p>}
      {!callable && !typeDefinition ? <section aria-label="Consumer components"><h3>Consumer components</h3>
        <Relations item={item} kind="requires" direction="in" title="Permitted consumers" projected={connections?.incoming} {...relationProps} />
        <Relations item={item} kind="import" direction="in" title="Observed importers" projected={connections?.incoming} {...relationProps} />
        <Relations item={item} kind="call" direction="in" title="Observed callers" projected={connections?.incoming} {...relationProps} />
      </section> : null}
      {!typeDefinition ? <section aria-label="Required dependencies"><h3>Required dependencies</h3>
        <Relations item={item} kind="requires" direction="out" title="Permitted dependencies" projected={connections?.outgoing} {...relationProps} />
        <Relations item={item} kind="import" direction="out" title="Observed imports" projected={connections?.outgoing} {...relationProps} />
        {callable
          ? <OutgoingCalls item={item} {...relationProps} />
          : <Relations item={item} kind="call" direction="out" title="Observed calls" projected={connections?.outgoing} {...relationProps} />}
      </section> : null}
      <ObservedSurface item={item} artifact={artifact} response={response} onSelect={onSelect} onLink={onOpenDefinition} />
      {!definition ? <details><summary>Exchanged types</summary>
        <p className="inspector-muted">Unknown: Member types are not published.</p>
      </details> : null}
      {!definition && !moduleSource && sourceDetails}
      <details><summary>Technical identity</summary><dl className="inspector-identity">
        {details?.rows.map(row => <div key={row.label}><dt>{row.label}</dt><dd className={row.monospace ? "inspector-id" : undefined}>{row.value}</dd></div>)}
      </dl>{details && unpublished(details.missing) && <p className="inspector-muted">{unpublished(details.missing)}</p>}</details>
    </div>}
  </aside>;
}
