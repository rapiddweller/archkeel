import "./inspector.css";
import type { InspectorProps } from "../app/contracts.js";
import { Bundle } from "./Bundle.js";
import { Edge } from "./Edge.js";
import { ObservedSurface } from "./ObservedSurface.js";
import { Relations } from "./Relations.js";
import { Planned, Surface } from "./Surface.js";
import { Source } from "./Source.js";
import { count, identity, mapConnections, unpublished } from "./view-model.js";

export function Inspector({ item, edge, bundle, artifact, response, onSelect }: InspectorProps) {
  if (!item && !edge && !bundle) return <aside aria-label="Inspector">Select an item or relation.</aside>;
  const details = item ? identity(item) : null;
  const source = item?.source || item?.declaration_evidence?.[0]?.reference;
  const known = [...response.items, ...response.groups, ...response.stubs, ...response.scope_chain];
  const relationProps = { known, onSelect, coverage: response.coverage, artifact };
  const scoped = item && (item.kind === "component" || item.kind === "part" ||
    response.groups.some(group => group.id === item.id));
  const connections = item && scoped ? mapConnections(response.edges, known, item.id) : null;
  return <aside aria-label="Inspector" className="inspector">
    <header>
      <strong>{bundle ? bundle.kind : edge ? edge.kind : item?.kind}</strong>
      <h2>{bundle ? `${bundle.source.display_name ?? bundle.source.name} → ${bundle.target.display_name ?? bundle.target.name}` :
        edge ? `${edge.source_name ?? edge.source} → ${edge.target_name ?? edge.target ?? "unresolved"}` : item?.display_name ?? item?.name}</h2>
    </header>
    {bundle ? <Bundle key={`${bundle.source.id}:${bundle.target.id}:${bundle.kind}:${bundle.origin}`} bundle={bundle} complete={response.scope_complete && response.coverage?.complete === true && response.coverage.truncated !== true} /> :
      edge ? <Edge key={edge.id} edge={edge} origin={edge.origin} /> : item && <div key={item.id}>
      <details open><summary>Responsibilities</summary>
        {item.responsibilities === undefined ? <p className="inspector-muted">Unknown: Responsibilities are not published.</p> :
          item.responsibilities.length ? <ul>{item.responsibilities.map(text => <li key={text}>{text}</li>)}</ul> : <p>None (confirmed)</p>}
        <h4>Forbidden responsibilities</h4>
        {item.forbidden_responsibilities === undefined ? <p className="inspector-muted">Unknown: Forbidden responsibilities are not published.</p> :
          item.forbidden_responsibilities.length ? <ul>{item.forbidden_responsibilities.map(text => <li key={text}>{text}</li>)}</ul> : <p>None (confirmed)</p>}
      </details>
      <ObservedSurface item={item} known={known} artifact={artifact} response={response} onSelect={onSelect} />
      {(item.kind === "component" || item.kind === "part") && <section><h3>Provided interfaces</h3>
        <Surface item={item} />
        {Array.isArray(item.planned) && <Planned names={item.planned} />}
        <Relations item={item} kind="interface" direction="in" title="Declared interfaces provided" projected={connections?.incoming} {...relationProps} />
      </section>}
      <section><h3>Required dependencies</h3>
        <Relations item={item} kind="requires" direction="out" title="Permitted dependencies" projected={connections?.outgoing} {...relationProps} />
        <Relations item={item} kind="import" direction="out" title="Observed imports" projected={connections?.outgoing} {...relationProps} />
        <Relations item={item} kind="call" direction="out" title="Observed calls" projected={connections?.outgoing} {...relationProps} />
      </section>
      <section><h3>Consumers</h3>
        <Relations item={item} kind="requires" direction="in" title="Permitted consumers" projected={connections?.incoming} {...relationProps} />
        <Relations item={item} kind="import" direction="in" title="Observed importers" projected={connections?.incoming} {...relationProps} />
        <Relations item={item} kind="call" direction="in" title="Observed callers" projected={connections?.incoming} {...relationProps} />
      </section>
      {(item.kind === "function" || item.kind === "method") ? <details open><summary>Operation</summary>
        {item.parameters?.length ? <ul>{item.parameters.map((parameter, index) => <li key={`${parameter.name}:${index}`}>
          {parameter.name}: {parameter.annotation ?? "type not published"}
          {parameter.annotation && <div className="inspector-muted">No published link to its definition.</div>}</li>)}</ul> :
          item.parameters ? <p>No parameters are published.</p> : <p className="inspector-muted">Unknown: Parameters are not published.</p>}
        <p>Return: {item.returns ?? "type not published"}</p>
        {item.returns && <><p className="inspector-muted">No published link to its definition.</p>
          <p className="inspector-muted">Error type is not published separately.</p></>}
        <p>Signature complete: {item.signature_complete === undefined ? "not published" : item.signature_complete ? "yes" : "no"}</p>
      </details> : <details open><summary>Exchanged types</summary>
        <p className="inspector-muted">Unknown: Member types are not published.</p>
      </details>}
      <details open><summary>Evidence</summary>
        {item.path && <p className="inspector-id">{item.path}</p>}
        {item.recorded_calls === null ? <p>Calls: {count(item.recorded_calls)}</p> :
          item.unresolved_calls != null && item.recorded_calls !== undefined ? <p>{item.unresolved_calls.toLocaleString()} of {item.recorded_calls.toLocaleString()} indexed call sites have no linked target</p> :
          (item.kind === "function" || item.kind === "method") && <p className="inspector-muted">Indexed call-site counts are not published.</p>}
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
