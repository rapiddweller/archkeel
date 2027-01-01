import { useEffect, useRef, useState, type ReactNode } from "react";
import type { CallerList, CallerSite } from "../api/studio-api.js";
import type { StudioEdge, StudioItem } from "../model/studio-model.js";
import { CallDiagram, type Card } from "./CallDiagram.js";
import { evidenceLabel, groupSites, incomingEvidence, outgoingEvidence, type Evidence } from "./call-groups.js";
import { useRelationPage } from "./Relations.js";
import { Source } from "./Source.js";
import "./call-map.css";

export interface MapControls {
  close(): void;
  open(id: string): void;
  incomplete: boolean;
  back?: () => void;
  revealError: string | null;
}

type Selection = { site: CallerSite } | { edge: StudioEdge } | "source" | null;
const pageSize = 6;
const evidence: Evidence[] = ["direct", "partial", "snapshot", "index", "candidate", "unknown"];
const leaf = (path: string) => path.split("/").at(-1);
const shortName = (name: string) => name.split(".").at(-1);
const place = (path: string, line: number) => leaf(path) + ":" + line;

function Pager({ start, total, move, title }: {
  start: number; total: number; move(start: number): void; title: string;
}) {
  return <div className="call-pager">
    <button type="button" aria-label={"Previous " + title} disabled={!start} onClick={() => move(start - pageSize)}>←</button>
    <span>{total ? start + 1 : 0}–{Math.min(total, start + pageSize)} / {total}</span>
    <button type="button" aria-label={"Next " + title} disabled={start + pageSize >= total}
      onClick={() => move(start + pageSize)}>→</button>
  </div>;
}

function Details({ selection, item, snapshot, open }: {
  selection: Selection; item: StudioItem; snapshot: string; open(id: string): void;
}) {
  if (selection === "source") {
    const site = item.declaration_evidence?.[0];
    return <Source autoOpen snapshot={snapshot} reference={site?.reference ?? item.source}
      language={item.language} path={site?.path} line={site?.line} />;
  }
  if (!selection) return <div className="call-guide">
    <b>Follow a call</b>
    <p>Choose a group to see its files. Select a call site to read the line and open the related definition.</p>
    <p><b data-proof="snapshot">Scan declaration</b> links a call to a definition in the scan.</p>
    <p><b data-proof="index">Index declaration</b> adds a link from the detailed code index.</p>
  </div>;
  if ("site" in selection) {
    const { site } = selection;
    return <section className="call-detail" data-proof={incomingEvidence(site)}>
      <b>{evidenceLabel[incomingEvidence(site)]}</b>
      <p>{site.path}:{site.line}</p>
      <strong>{site.caller_name}</strong>
      {site.text !== null ? <pre>{site.text}{site.text_cut && " … (cut)"}</pre> : <p>Source unavailable after an edit.</p>}
      {site.detail && <p>{site.detail}</p>}
      <details><summary>Site identifier</summary><code>{site.relation}</code></details>
      {site.on_page ? <button type="button" onClick={() => open(site.caller)}>Open caller definition →</button>
        : <p>This caller has no selectable definition in the scan.</p>}
    </section>;
  }
  const { edge } = selection;
  const target = edge.declaration_target;
  const proof = outgoingEvidence(edge);
  return <section className="call-detail" data-proof={proof}>
    <b>{evidenceLabel[proof]}</b>
    <p>{edge.expression ?? edge.target_name}</p>
    {edge.reason && <p>{edge.reason}</p>}
    {target && <><p>{target.name}</p><button type="button" onClick={() => open(target.id)}>Open declaration →</button></>}
    {(proof === "direct" || proof === "partial") && edge.target &&
      <button type="button" onClick={() => edge.target && open(edge.target)}>
        {proof === "partial" ? "Open possible target" : "Open resolved target"} →
      </button>}
    {edge.evidence?.map((site, i) => <Source key={i} path={site.path} line={site.line} reference={site.reference}
      label={site.path + ":" + site.line} snapshot={snapshot} language={item.language} />)}
  </section>;
}

export function CallMap({ item, snapshot, list, controls, openList, coverage, view, reload, more }: {
  item: StudioItem; snapshot: string; list: CallerList | null; controls: MapControls;
  openList(): void; coverage: ReactNode; view: { kind: string; message?: string }; reload(): void; more(): void;
}) {
  const panel = useRef<HTMLDialogElement>(null);
  const outgoing = useRelationPage(item, "call", "out", snapshot);
  const [selection, select] = useState<Selection>(null);
  const [query, search] = useState("");
  const [filter, setFilter] = useState<Evidence | null>(null);
  const [path, setPath] = useState("");
  const [flat, flatten] = useState(false);
  const [alpha, sort] = useState(false);
  const [left, setLeft] = useState(0);
  const [right, setRight] = useState(0);
  useEffect(() => {
    const el = panel.current;
    el?.showModal();
    outgoing.load();
    return () => el?.close();
  }, []);
  const current = list?.snapshot === snapshot && list.indexed ? list : null;
  const sites = current?.items ?? [];
  const unlinked = current?.unlinked;
  const limited = current && (current.gaps.length > 0 || current.limitations_total > 0 ||
    !!unlinked?.total || unlinked?.truncated);
  const needle = query.trim().toLowerCase();
  const matches = sites.filter(s => (!filter || incomingEvidence(s) === filter) &&
    (!needle || (s.path + ":" + s.line + " " + s.caller_name).toLowerCase().includes(needle)));
  const scoped = matches.filter(s => s.path.startsWith(path) && (path.endsWith("/") || !path || path === s.path));
  const folder = groupSites(scoped, path);
  const grouped = !flat && folder.groups.size > 1 && (scoped.length > pageSize || path !== "");
  const groups = [...folder.groups.values()].sort((a,b) =>
    (alpha ? 0 : b.sites.length - a.sites.length) || a.path.localeCompare(b.path));
  const ordered = alpha ? scoped.slice().sort((a,b) => a.path.localeCompare(b.path) || a.line - b.line) : scoped;
  const edgeList = outgoing.edges;
  function reset() { setLeft(0); setPath(""); select(null); }
  function drill(next: string) { setPath(next); setLeft(0); select(null); }
  const first = Math.min(left, Math.max(0, Math.floor(((grouped ? groups.length : scoped.length) - 1) / pageSize) * pageSize));
  const incoming: Card[] = grouped ? groups.slice(first, first + pageSize).map(group => {
    const label = group.path.slice(folder.path.length);
    return { id: group.path, evidence: "group", content: <button type="button" className="call-folder"
      title={group.path} onClick={() => drill(group.path)}>
      <span>{label}</span><b>{group.sites.length}</b>
      <small>{group.path.endsWith("/") ? new Set(group.sites.map(s => s.path)).size + " files · " : ""}Open group →</small>
      <small className="call-mix">{evidence.map(key => {
        const n = group.sites.filter(site => incomingEvidence(site) === key).length;
        return n > 0 && <span data-proof={key} key={key}>{n} {evidenceLabel[key]}</span>;
      })}</small>
    </button> };
  }) : ordered.slice(first, first + pageSize).map(site => {
    const proof = incomingEvidence(site);
    return { id: site.relation, evidence: proof, content: <button type="button"
      data-proof={proof} data-relation-id={site.relation} data-path={site.path} data-line={site.line}
      title={site.caller_name + " · " + site.path + ":" + site.line}
      aria-pressed={!!selection && selection !== "source" && "site" in selection && selection.site === site}
      onClick={() => select({ site })}>
        <span>{shortName(site.caller_name)}</span><small>{place(site.path, site.line)}</small><b>{evidenceLabel[proof]}</b>
    </button> };
  });
  const targets: Card[] = edgeList.slice(right, right + pageSize).map(edge => {
    const proof = outgoingEvidence(edge);
    const site = edge.evidence?.[0];
    const label = edge.target_display_name ?? edge.target_name ?? edge.declaration_target?.name ?? edge.expression;
    return { id: edge.id, evidence: proof, content: <button type="button" data-proof={proof}
      title={label} aria-pressed={!!selection && selection !== "source" && "edge" in selection && selection.edge === edge}
      onClick={() => select({ edge })}>
      <span>{label ? shortName(label) : "Target unknown"}</span><small>{site ? "Line " + site.line : "No location"}</small>
      <b>{evidenceLabel[proof]}</b>
    </button> };
  });
  const origin = item.declaration_evidence?.[0];
  const focus = <div className="call-focus-body nowheel">
    <div className="call-focus-top"><small>{item.kind}{origin && " · " + place(origin.path, origin.line)}</small>
      <h3>{item.display_name ?? item.name}</h3>
      <button type="button" onClick={() => select(selection === "source" ? null : "source")}>
        {selection === "source" ? "Hide source" : "View source"}</button></div>
    <Details selection={selection} item={item} snapshot={snapshot} open={controls.open} />
    {controls.revealError && <p role="alert">{controls.revealError}</p>}
  </div>;
  return <dialog className="call-map" ref={panel} aria-label="Call map" onCancel={controls.close}
    onKeyDown={event => { if (event.key === "Escape") event.stopPropagation(); }}>
    <div className="call-head">
      {controls.back && <button type="button" onClick={controls.back}>← Back</button>}
      <strong>Call map</strong><span>{item.name}</span>
      <button type="button" aria-label="Close call map" onClick={controls.close}>Close ×</button>
    </div>
    <div className="call-tools">
      <input type="search" aria-label="Filter call sites" placeholder="Caller, file or line" value={query}
        onChange={event => { search(event.target.value); reset(); }} />
      <button type="button" aria-pressed={!filter} onClick={() => { setFilter(null); reset(); }}>All {current && sites.length}</button>
      {evidence.map(key => {
        const count = sites.filter(site => incomingEvidence(site) === key).length;
        return count > 0 && <button type="button" key={key} data-proof={key} aria-pressed={filter === key}
          onClick={() => { setFilter(key); reset(); }}>{evidenceLabel[key]} {count}</button>;
      })}
      <button type="button" onClick={() => { flatten(!flat); reset(); }}>{flat ? "Group by folder" : "All sites"}</button>
      <button type="button" onClick={() => { sort(!alpha); setLeft(0); }}>{alpha ? "Sort by count" : "Sort by name"}</button>
    </div>
    <div className="call-columns">
      <div><b>Incoming sites</b> {current ? sites.length + " of " + current.total + " indexed" : "· Unknown"}</div>
      <div>{filter || needle || path ? scoped.length + " match the filter" : "Selected definition"}</div>
      <div><b>Outgoing calls</b> {outgoing.loaded ? edgeList.length + (outgoing.cursor ? " loaded" : " in scan") : "· Unknown"}</div>
    </div>
    <div className="call-columns call-navigation">
      <div>{path && <button type="button" onClick={() => drill("")}>All folders</button>}
        <span title={folder.path}>{grouped ? folder.path : path || (scoped.length ? "Sites" : "No visible sites")}</span>
        <Pager title="incoming" start={first} total={grouped ? groups.length : scoped.length} move={setLeft}/></div>
      <div>{!current && view.kind !== "error" && !list && <span role="status">Reading the code index…</span>}
        {current && (view.kind === "loading" || view.kind === "building") && <span role="status">Loading more sites…</span>}
        {current && view.kind === "idle" && current.next_cursor && <button type="button" onClick={more}>Load more sites</button>}
        {outgoing.cursor && !outgoing.loading && <button type="button" onClick={() => outgoing.load(outgoing.cursor ?? undefined)}>Load more calls</button>}</div>
      <div><span>{outgoing.loaded && edgeList.filter(e => outgoingEvidence(e) === "direct").length + " resolved"}</span>
        <Pager title="outgoing" start={right} total={edgeList.length} move={setRight}/></div>
    </div>
    <CallDiagram incoming={incoming} outgoing={targets} focus={focus} />
    <div className="call-notes">
      {list && !current && <strong role="alert">This definition is unavailable for this scan. Reload the page.</strong>}
      {view.kind === "error" && <span role="alert">{view.message} <button type="button" onClick={() => { reset(); setFilter(null); search(""); reload(); }}>Retry</button></span>}
      {outgoing.error && <span role="alert">{outgoing.error} <button type="button" onClick={() => outgoing.load(outgoing.cursor ?? undefined)}>Retry calls</button></span>}
      {current?.changed && <span>Index and scan differ. Check the source before editing.</span>}
      {limited ? <details className="call-coverage">
        <summary>Incomplete coverage{unlinked && (unlinked.total > 0 || unlinked.truncated) &&
          (unlinked.total === 0 ? " · unlinked search incomplete" :
            " · " + (unlinked.truncated ? "at least " : "") + unlinked.total + " unlinked")}</summary>
        {coverage}
      </details> : controls.incomplete && <strong>Incomplete scan coverage</strong>}
      <span>Declaration links show possible targets. Runtime dispatch can differ.</span>
      <button type="button" onClick={openList}>Open caller list</button>
    </div>
  </dialog>;
}
