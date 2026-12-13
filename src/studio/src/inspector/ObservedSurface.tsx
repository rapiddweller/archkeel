import { Fragment, useRef, useState } from "react";
import type { InspectorProps } from "../workspace/contracts.js";
import { fetchChildren } from "../api/studio-api.js";
import type { StudioItem } from "../model/studio-model.js";
import {
  classifierLabel, enumMembers, moduleState, signatureParts, surfaceRows,
  visibilityLabel, type SurfacePage,
} from "./ObservedSurfaceModel.js";
import { SignatureType } from "./SignatureType.js";
import { PAGE_SIZE, surfaceCount } from "./view-model.js";

type SurfaceProps = Pick<InspectorProps, "artifact" | "response" | "onSelect"> & {
  item: StudioItem;
  onLink(id: string): void;
};

const notLoaded: SurfacePage = { status: "notLoaded" };

export function ObservedSurface(props: SurfaceProps) {
  const { item } = props;
  if (item.kind !== "component" && item.kind !== "module") return null;
  return <SurfaceSection key={`${props.response.snapshot}:${item.id}`} {...props} />;
}

function SurfaceSection({ item, artifact, response, onSelect, onLink }: SurfaceProps) {
  const [results, setResults] = useState(new Map<string, SurfacePage>());
  const [query, setQuery] = useState("");
  const [includePackage, setIncludePackage] = useState(false);
  const [page, setPage] = useState(0);
  const pending = useRef(new Set<string>());
  const component = item.kind === "component";
  const selected = results.get(item.id) ?? notLoaded;
  const modules = component
    ? selected.status === "loaded" ? selected.page.items.filter(child => child.kind === "module") : []
    : [item];
  const loaded = modules.flatMap(module => {
    const result = results.get(module.id);
    return result?.status === "loaded" ? [result.page] : [];
  });
  const definitions = loaded.flatMap(reply => reply.items);
  const matching = surfaceRows(definitions, query, includePackage, page);
  const designed = response.edges.some(edge => edge.kind === "interface" && edge.resolution === "declared" &&
    (edge.source === item.id || edge.target === item.id));

  async function load(id: string) {
    if (pending.current.has(id)) return;
    pending.current.add(id);
    function save(result: SurfacePage) {
      setResults(previous => new Map(previous).set(id, result));
    }
    save({ status: "loading" });
    try {
      const reply = await fetchChildren(id, PAGE_SIZE, undefined, response.snapshot);
      if (reply.items.some(item => item.parent !== id)) throw new Error("The reply contains a different parent.");
      save({ status: "loaded", page: reply });
    } catch {
      save({ status: "failed" });
    } finally {
      pending.current.delete(id);
    }
  }

  return <section aria-label="Observed public surface">
    <h3>Observed public surface</h3>
    <p className="inspector-muted">Observed: read from source. Written visibility or naming convention.
      {" "}Declared: stated by the contract as public names.
      {designed ? " Designed: explicit interface." : null}</p>
    {artifact === "target" ? <p>Unknown: Target has no source verification.</p> : <>
      {selected.status === "notLoaded" ? <p>Not loaded. <button type="button" onClick={() => void load(item.id)}>
        Load surface
      </button></p> : null}
      {!component || selected.status === "loading" || selected.status === "failed" ?
        <PageStatus result={selected} onRetry={() => void load(item.id)} /> : null}
      {component && selected.status === "loaded" && modules.length === 0 ?
        <p>Unknown: No modules are published for this component.</p> : null}
      {component && selected.status === "loaded" && selected.page.next_cursor ?
        <p>Unknown: More modules are available.</p> : null}
      {modules.length > 0 && component && results.size === 1 ?
        <p>Not loaded. Expand a module to load its definitions.</p> : null}
      {loaded.length > 0 ? <>
        <label>Search observed definitions <input type="search" value={query} onChange={event => {
          setQuery(event.currentTarget.value);
          setPage(0);
        }} /></label>
        <div><label><input type="checkbox" checked={includePackage} onChange={event => {
          setIncludePackage(event.currentTarget.checked);
          setPage(0);
        }} /> Include package visibility</label></div>
        <p role="status">{surfaceCount(matching.matches, matching.loaded)} loaded</p>
        {matching.matches === 0 ? <p>No matches in the loaded rows.</p> : null}
        {matching.groups.map(group => <section key={group.label}>
          <h4 style={{ marginBlock: 0 }}>{group.label} ({group.total})</h4>
          <ul style={{ marginBlock: "4px 12px", paddingInlineStart: 16 }}>
            {group.items.map(definition => <DefinitionRow key={definition.id}
              item={definition} onSelect={onSelect} onLink={onLink} />)}</ul>
        </section>)}
        {page > 0 ? <button type="button" onClick={() => setPage(page - 1)}>Previous rows</button> : null}
        {(page + 1) * PAGE_SIZE < matching.matches ?
          <button type="button" onClick={() => setPage(page + 1)}>More rows</button> : null}
      </> : null}
      {component && modules.length > 0 ? <details open>
        <summary>Modules</summary>
        {modules.map(module => {
          const result = results.get(module.id) ?? notLoaded;
          const state = moduleState(result);
          return <details key={module.id} onToggle={event => {
            if (event.currentTarget.open && result.status === "notLoaded") void load(module.id);
          }}>
            <summary>{module.display_name ?? module.name} · {state.label}</summary>
            <PageStatus result={result} onRetry={() => void load(module.id)} />
          </details>;
        })}
      </details> : null}
    </>}
  </section>;
}

function PageStatus({ result, onRetry }: { result: SurfacePage; onRetry(): void }) {
  if (result.status === "notLoaded") return null;
  const state = moduleState(result);
  return <p className="inspector-muted" role="status">
    {state.label}{state.reason ? `: ${state.reason}` : ""}
    {result.status === "loaded" && result.page.next_cursor === null ? " Last page loaded." : null}
    {result.status === "failed" ? <> <button type="button" onClick={onRetry}>Retry</button></> : null}
  </p>;
}

function DefinitionRow({ item, onLink, onSelect }: {
  item: StudioItem;
  onLink(id: string): void;
  onSelect(item: StudioItem): void;
}) {
  const members = enumMembers(item);
  return <li>
    <code><button type="button" style={{ minHeight: 24, padding: "2px 6px" }}
      onClick={() => onSelect(item)}>{item.display_name ?? item.name}</button>
      {signatureParts(item).map((part, index) => <Fragment key={index}>{part.kind === "type"
        ? <SignatureType shape={part.shape} text={part.text} language={item.language} onLink={onLink} />
        : part.text}</Fragment>)}
    </code>
    <div className="inspector-muted">{classifierLabel(item)} · {visibilityLabel(item.visibility_detail)}
      {item.signature_complete === false ? " · signature incomplete" : null}</div>
    {item.declaration_evidence?.map(site => <div key={site.evidence_id} className="inspector-muted">
      {site.path}:{site.line}
    </div>)}
    {members.length ? <div>Variants: <code>{members.join(", ")}</code></div> : null}
  </li>;
}
