import "./inspector.css";
import { useLayoutEffect, useRef, useState } from "react";
import type { InspectorProps } from "../app/contracts.js";
import { fetchSearch } from "../studio-api.js";
import type { StudioItem } from "../studio-model.js";
import { errorType } from "../type-shape.js";
import { Bundle } from "./Bundle.js";
import { Edge } from "./Edge.js";
import { ObservedSurface } from "./ObservedSurface.js";
import { classifierLabel, enumMembers, isCallable, isTypeDefinition, visibilityLabel } from "./ObservedSurfaceModel.js";
import { Relations } from "./Relations.js";
import { SignatureType } from "./SignatureType.js";
import { Planned, Surface } from "./Surface.js";
import { Source } from "./Source.js";
import { count, identity, mapConnections, unpublished } from "./view-model.js";

export function Inspector({ item, edge, bundle, artifact, response, onSelect }: InspectorProps) {
  const [back, setBack] = useState<{ from: StudioItem; to: string; snapshot: string }>();
  const [linkError, setLinkError] = useState<{ item: string; snapshot: string }>();
  const request = useRef(0);
  useLayoutEffect(() => {
    setBack(entry => entry?.to === item?.id && entry?.snapshot === response.snapshot ? entry : undefined);
    setLinkError(entry => entry?.item === item?.id && entry?.snapshot === response.snapshot ? entry : undefined);
    return () => { request.current++; };
  }, [item?.id, response.snapshot]);
  async function openType(id: string) {
    if (!item) return;
    const token = ++request.current;
    setLinkError(undefined);
    try {
      const { items } = await fetchSearch({ id, limit: 1 });
      if (request.current !== token) return;
      const target = items.find(row => row.id === id && !row.stub);
      if (!target) throw new Error("The definition is not in the reply.");
      setBack({ from: item, to: id, snapshot: response.snapshot });
      onSelect(target);
    } catch {
      if (request.current === token) setLinkError({ item: item.id, snapshot: response.snapshot });
    }
  }

  if (!item && !edge && !bundle) return <aside aria-label="Inspector">Select an item or relation.</aside>;
  const details = item ? identity(item) : null;
  const source = item?.source || item?.declaration_evidence?.[0]?.reference;
  const callable = item ? isCallable(item) : false;
  const typeDefinition = item ? isTypeDefinition(item) : false;
  const error = errorType(item?.returns_shape, item?.returns_error_index);
  const known = [...response.items, ...response.groups, ...response.stubs, ...response.scope_chain];
  const relationProps = { known, onSelect, coverage: response.coverage, artifact };
  const scoped = item && (item.kind === "component" || item.kind === "part" ||
    response.groups.some(group => group.id === item.id));
  const connections = item && scoped ? mapConnections(response.edges, known, item.id) : null;
  return <aside aria-label="Inspector" className="inspector">
    <header>
      <strong>{bundle ? bundle.kind : edge ? edge.kind : item && classifierLabel(item)}</strong>
      <h2>{bundle ? `${bundle.source.display_name ?? bundle.source.name} → ${bundle.target.display_name ?? bundle.target.name}` :
        edge ? `${edge.source_name ?? edge.source} → ${edge.target_name ?? edge.target ?? "unresolved"}` : item?.display_name ?? item?.name}</h2>
    </header>
    {bundle ? <Bundle key={`${bundle.source.id}:${bundle.target.id}:${bundle.kind}:${bundle.origin}`} bundle={bundle} complete={response.scope_complete && response.coverage?.complete === true && response.coverage.truncated !== true} /> :
      edge ? <Edge key={edge.id} edge={edge} origin={edge.origin} /> : item && <div key={item.id}>
      {back?.to === item.id && back.snapshot === response.snapshot ? <button type="button" onClick={() => {
        setBack(undefined);
        onSelect(back.from);
      }}>Back to {back.from.display_name ?? back.from.name}</button> : null}
      {linkError?.item === item.id && linkError.snapshot === response.snapshot ?
        <p role="alert">Could not open the published type definition.</p> : null}
      {callable ? <details open><summary>Operation</summary>
        {item.parameters?.length ? <ul>{item.parameters.map((parameter, index) => <li key={`${parameter.name}:${index}`}>
          {parameter.name}: <code><SignatureType shape={parameter.shape} text={parameter.annotation}
            language={item.language} onLink={openType} /></code>
        </li>)}</ul> : item.parameters ? <p>No parameters are published.</p> :
          <p className="inspector-muted">Unknown: Parameters are not published.</p>}
        <p>Return: <code><SignatureType shape={item.returns_shape} text={item.returns}
          language={item.language} onLink={openType} /></code></p>
        {error ? <p>Error type: <code><SignatureType shape={error} language={item.language} onLink={openType} /></code></p> :
          <p className="inspector-muted">Error type is not published separately.</p>}
        <p>Signature complete: {item.signature_complete === undefined ? "not published" : item.signature_complete ? "yes" : "no"}</p>
      </details> : null}
      {typeDefinition ? <section><h3>Type definition</h3>
        <p>Visibility: {visibilityLabel(item.visibility_detail)}</p>
        {item.enum_members !== undefined ? <p>Variants: <code>{enumMembers(item).join(", ") || "none"}</code></p> : null}
      </section> : null}
      {callable || typeDefinition ? <section><h3>Used by</h3>
        {typeDefinition ? <>
          <p className="inspector-muted">Unknown: type uses are not published</p>
          <p>Owning module: <code>{item.module ?? "not published"}</code></p>
        </> : <Relations item={item} kind="call" direction="in" title="Observed callers" {...relationProps} />}
      </section> : null}
      {!callable && !typeDefinition ? <details open><summary>Responsibilities</summary>
        {item.responsibilities === undefined ? <p className="inspector-muted">Unknown: Responsibilities are not published.</p> :
          item.responsibilities.length ? <ul>{item.responsibilities.map(text => <li key={text}>{text}</li>)}</ul> : <p>None (confirmed)</p>}
        <h4>Forbidden responsibilities</h4>
        {item.forbidden_responsibilities === undefined ? <p className="inspector-muted">Unknown: Forbidden responsibilities are not published.</p> :
          item.forbidden_responsibilities.length ? <ul>{item.forbidden_responsibilities.map(text => <li key={text}>{text}</li>)}</ul> : <p>None (confirmed)</p>}
      </details> : null}
      <ObservedSurface item={item} artifact={artifact} response={response} onSelect={onSelect} onLink={openType} />
      {(item.kind === "component" || item.kind === "part") && <section><h3>Provided interfaces</h3>
        <Surface item={item} />
        {Array.isArray(item.planned) && <Planned names={item.planned} />}
        <Relations item={item} kind="interface" direction="in" title="Declared interfaces provided" projected={connections?.incoming} {...relationProps} />
      </section>}
      {!typeDefinition ? <section><h3>Required dependencies</h3>
        <Relations item={item} kind="requires" direction="out" title="Permitted dependencies" projected={connections?.outgoing} {...relationProps} />
        <Relations item={item} kind="import" direction="out" title="Observed imports" projected={connections?.outgoing} {...relationProps} />
        <Relations item={item} kind="call" direction="out" title="Observed calls" projected={connections?.outgoing} {...relationProps} />
      </section> : null}
      {!callable && !typeDefinition ? <section><h3>Consumers</h3>
        <Relations item={item} kind="requires" direction="in" title="Permitted consumers" projected={connections?.incoming} {...relationProps} />
        <Relations item={item} kind="import" direction="in" title="Observed importers" projected={connections?.incoming} {...relationProps} />
        <Relations item={item} kind="call" direction="in" title="Observed callers" projected={connections?.incoming} {...relationProps} />
      </section> : null}
      {!callable && !typeDefinition ? <details open><summary>Exchanged types</summary>
        <p className="inspector-muted">Unknown: Member types are not published.</p>
      </details> : null}
      <details open><summary>Evidence</summary>
        {item.path && <p className="inspector-id">{item.path}</p>}
        {item.recorded_calls === null ? <p>Calls: {count(item.recorded_calls)}</p> :
          item.unresolved_calls != null && item.recorded_calls !== undefined ? <p>{item.unresolved_calls.toLocaleString()} of {item.recorded_calls.toLocaleString()} indexed call sites have no linked target</p> :
          callable && <p className="inspector-muted">Indexed call-site counts are not published.</p>}
        {item.declaration_evidence?.length ? <ul>{item.declaration_evidence.map(site => <li key={site.evidence_id}>{site.path}:{site.line}</li>)}</ul> :
          <p className="inspector-muted">Declaration evidence is not published.</p>}
        {source ? <Source reference={source} /> : <p className="inspector-muted">Source reference is not published.</p>}
      </details>
      <details><summary>Technical identity</summary><dl className="inspector-identity">
        {details?.rows.map(row => <div key={row.label}><dt>{row.label}</dt><dd className={row.monospace ? "inspector-id" : undefined}>{row.value}</dd></div>)}
      </dl>{details && unpublished(details.missing) && <p className="inspector-muted">{unpublished(details.missing)}</p>}</details>
    </div>}
  </aside>;
}
