import { useEffect, useRef, useState, type ReactNode } from "react";
import { fetchCallers, type CallerList, type CallerSite } from "../api/studio-api.js";
import type { StudioEdge, StudioItem } from "../model/studio-model.js";
import { CallDiagram, type Card } from "./CallDiagram.js";
import { evidenceLabel, incomingEvidence, outgoingEvidence, outgoingSiteEvidence, type Evidence } from "./call-evidence.js";
import { groupSites, hasSiteLocation, type IncomingCallerSite } from "./call-groups.js";
import { useRelationPage } from "./Relations.js";
import { Source } from "./Source.js";
import "./call-map.css";

export const MAP_PAGE = 250;
const POLL_MS = 750;

export interface CallMapViewState {
  query: string;
  filter: Evidence | null;
  path: string;
  flat: boolean;
  alpha: boolean;
  left: number;
  right: number;
  zoomIndex: number;
  selection: { kind: "site"; id: string } | { kind: "outSite"; id: string } | { kind: "edge"; id: string } | { kind: "source" } | null;
  focusSelector: string | null;
}

export interface MapControls {
  close(): void;
  open(id: string): void;
  incomplete: boolean;
  back?: () => void;
  revealError: string | null;
  savedState?: CallMapViewState;
  onStateChange?(state: CallMapViewState): void;
}

type Selection = { site: IncomingCallerSite } | { outSite: CallerSite } | { edge: StudioEdge } | "source" | null;
const pageSize = 6;
const ZOOM_STEPS = [0.85, 1, 1.15, 1.3];
const evidence: Evidence[] = ["direct", "partial", "snapshot", "index", "candidate", "unknown"];
const leaf = (path: string) => path.split("/").at(-1);
const shortName = (name: string) => name.split(".").at(-1);
const place = (path: string, line: number) => `${leaf(path)}:${line}`;

function Pager({ start, total, move, title }: {
  start: number; total: number; move(start: number): void; title: string;
}) {
  return <div className="call-pager">
    <button type="button" aria-label={`Previous ${title}`} disabled={!start} onClick={() => move(Math.max(0, start - pageSize))}>←</button>
    <span>{total ? start + 1 : 0}–{Math.min(total, start + pageSize)} / {total}</span>
    <button type="button" aria-label={`Next ${title}`} disabled={start + pageSize >= total}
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
  if ("outSite" in selection) {
    const { outSite } = selection;
    const proof = outgoingSiteEvidence(outSite);
    const targetLabel = outSite.callee_name ?? outSite.callee;
    const location = outSite.path !== null && outSite.line !== null ? `${outSite.path}:${outSite.line}` : "No location";
    return <section className="call-detail" data-proof={proof}>
      <b>{evidenceLabel[proof]}</b>{proof === "candidate" && <span> (possible target)</span>}
      <p>{location}</p>
      <strong>{targetLabel ?? outSite.expression ?? "Unresolved target"}</strong>
      {outSite.expression && <p><code>{outSite.expression}</code></p>}
      {outSite.path !== null && outSite.line !== null && (
        outSite.text !== null ? <pre>{outSite.text}{outSite.text_cut && " … (cut)"}</pre>
          : <p>Source unavailable after an edit.</p>
      )}
      {outSite.detail && <p>{outSite.detail}</p>}
      {outSite.declaration_id && outSite.declaration_name && <>
        <p>{outSite.declaration_name}</p>
        <button type="button" onClick={() => open(outSite.declaration_id!)}>Open declaration →</button>
        {outSite.declaration_origin && (
          <small>Declaration link from {outSite.declaration_origin === "snapshot" ? "displayed scan" : "live index"}</small>
        )}
      </>}
      {outSite.callee && (proof === "direct" || proof === "partial" || proof === "candidate") && (
        outSite.on_page
          ? <button type="button" onClick={() => open(outSite.callee!)}>
              {proof === "direct" ? "Open resolved target" : proof === "partial" ? "Open possible target" : "Open candidate target"} →
            </button>
          : <p>This target has no selectable definition in the scan.</p>
      )}
      <details><summary>Site identifier</summary><code>{outSite.relation}</code></details>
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
      label={`${site.path}:${site.line}`} snapshot={snapshot} language={item.language} />)}
  </section>;
}

function serializeSelection(selection: Selection): CallMapViewState["selection"] {
  if (selection === "source") return { kind: "source" };
  if (selection && "site" in selection) return { kind: "site", id: selection.site.relation };
  if (selection && "outSite" in selection) return { kind: "outSite", id: selection.outSite.relation };
  if (selection && "edge" in selection) return { kind: "edge", id: selection.edge.id };
  return null;
}

type OutgoingView =
  | { kind: "idle" }
  | { kind: "loading" }
  | { kind: "building" }
  | { kind: "error"; message: string; retry: boolean };

function useIndexedOutgoing(elementId: string) {
  const [list, setList] = useState<CallerList | null>(null);
  const [view, setView] = useState<OutgoingView>({ kind: "loading" });
  const [unavailable, setUnavailable] = useState(false);
  const [request, setRequest] = useState<{ cursor?: string; retry?: boolean }>({});
  const listRef = useRef<CallerList | null>(null);
  listRef.current = list;
  useEffect(() => {
    const stop = new AbortController();
    let timer = 0;
    const read = async (retry: boolean) => {
      try {
        const reply = await fetchCallers(
          elementId,
          { direction: "out", cursor: request.cursor, limit: MAP_PAGE, retry },
          stop.signal,
        );
        if (stop.signal.aborted) return;
        if (reply.state === "unavailable") {
          setList(null);
          setUnavailable(true);
          setView({ kind: "idle" });
        } else if (reply.state === "building") {
          setView({ kind: "building" });
          timer = window.setTimeout(() => void read(false), POLL_MS);
        } else if (reply.state === "failed") {
          setList(null);
          setView({ kind: "error", message: `The code index failed: ${reply.error}`, retry: true });
        } else {
          const previous = request.cursor ? listRef.current : null;
          const items = previous ? previous.items.concat(reply.items) : reply.items;
          if ((request.cursor && (!previous || !previous.indexed || !reply.indexed ||
              reply.snapshot !== previous.snapshot || reply.index !== previous.index ||
              reply.total !== previous.total || reply.next_cursor === request.cursor)) ||
              new Set(items.map(site => site.relation)).size !== items.length ||
              (reply.next_cursor === null ? items.length !== reply.total : !reply.items.length || items.length >= reply.total)) {
            throw new Error("The outgoing call page changed or is incomplete. Load the calls again.");
          }
          setUnavailable(false);
          setList(previous ? { ...reply, items } : reply);
          setView({ kind: "idle" });
        }
      } catch (cause) {
        if (!stop.signal.aborted) {
          setList(null);
          setView({ kind: "error", message: cause instanceof Error ? cause.message : "Could not load outgoing calls.", retry: false });
        }
      }
    };
    void read(request.retry === true);
    return () => { stop.abort(); window.clearTimeout(timer); };
  }, [request, elementId]);
  const load = (next: { cursor?: string; retry?: boolean } = {}) => {
    if (!next.cursor) setList(null);
    setUnavailable(false);
    setView({ kind: "loading" });
    setRequest(next);
  };
  return { list, view, unavailable, load };
}

export function CallMap({ item, snapshot, list, controls, openList, coverage, view, reload, more }: {
  item: StudioItem; snapshot: string; list: CallerList | null; controls: MapControls;
  openList(): void; coverage: ReactNode; view: { kind: string; message?: string }; reload(): void; more(): void;
}) {
  const saved = controls.savedState;
  const panel = useRef<HTMLDialogElement>(null);
  const onStateChangeRef = useRef(controls.onStateChange);
  onStateChangeRef.current = controls.onStateChange;
  const outgoingIndex = useIndexedOutgoing(item.id);
  const outgoingScan = useRelationPage(item, "call", "out", snapshot);
  const useScanFallback = outgoingIndex.unavailable;
  const [query, search] = useState(saved?.query ?? "");
  const [filter, setFilter] = useState<Evidence | null>(saved?.filter ?? null);
  const [path, setPath] = useState(saved?.path ?? "");
  const [flat, flatten] = useState(saved?.flat ?? false);
  const [alpha, sort] = useState(saved?.alpha ?? false);
  const [left, setLeft] = useState(saved?.left ?? 0);
  const [right, setRight] = useState(saved?.right ?? 0);
  const [zoomIndex, setZoomIndex] = useState(saved?.zoomIndex ?? 1);
  const [pendingSelection, setPendingSelection] = useState<CallMapViewState["selection"]>(saved?.selection ?? null);
  const [focusSelector, setFocusSelector] = useState<string | null>(saved?.focusSelector ?? null);
  const restoredFocus = useRef(false);
  const current = list?.snapshot === snapshot && list.indexed ? list : null;
  const currentOut = !useScanFallback && outgoingIndex.list?.snapshot === snapshot && outgoingIndex.list.indexed
    ? outgoingIndex.list : null;
  const sites = (current?.items ?? []).filter(hasSiteLocation);
  const outSites = currentOut?.items ?? [];
  const edgeList = outgoingScan.edges;

  const selection: Selection = pendingSelection?.kind === "source"
    ? "source"
    : pendingSelection?.kind === "site"
      ? (() => {
          const site = sites.find(entry => entry.relation === pendingSelection.id);
          return site ? { site } : null;
        })()
      : pendingSelection?.kind === "outSite"
        ? (() => {
            const outSite = outSites.find(entry => entry.relation === pendingSelection.id);
            return outSite ? { outSite } : null;
          })()
      : pendingSelection?.kind === "edge"
        ? (() => {
            const edge = edgeList.find(entry => entry.id === pendingSelection.id);
            return edge ? { edge } : null;
          })()
        : null;

  const select = (next: Selection) => setPendingSelection(serializeSelection(next));
  const zoom = ZOOM_STEPS[zoomIndex];

  useEffect(() => {
    const el = panel.current;
    el?.showModal();
    return () => el?.close();
  }, []);

  // Fall back to scan-only relations strictly when the code index reports unavailable.
  useEffect(() => {
    if (useScanFallback) outgoingScan.load();
  }, [useScanFallback]);

  useEffect(() => {
    onStateChangeRef.current?.({
      query, filter, path, flat, alpha, left, right, zoomIndex, selection: pendingSelection, focusSelector,
    });
  }, [query, filter, path, flat, alpha, left, right, zoomIndex, pendingSelection, focusSelector]);

  useEffect(() => {
    if (restoredFocus.current || !focusSelector || !panel.current) return;
    const needsSites = focusSelector.includes("data-relation-id") || focusSelector.includes("data-folder-path");
    const needsEdges = focusSelector.includes("data-edge-id") || focusSelector.includes("data-out-relation-id");
    if ((needsSites && sites.length === 0) || (needsEdges && outSites.length === 0 && edgeList.length === 0)) return;
    const target = panel.current.querySelector<HTMLElement>(focusSelector);
    if (target) {
      target.focus();
      restoredFocus.current = true;
    }
  }, [focusSelector, sites.length, outSites.length, edgeList.length]);

  const unlinked = current?.unlinked;
  const limited = current && (current.gaps.length > 0 || current.limitations_total > 0 ||
    !!unlinked?.total || unlinked?.truncated);
  const needle = query.trim().toLowerCase();
  const matches = sites.filter(s => (!filter || incomingEvidence(s) === filter) &&
    (!needle || (`${s.path}:${s.line} ${s.caller_name}`).toLowerCase().includes(needle)));
  const scoped = matches.filter(s => s.path.startsWith(path) && (path.endsWith("/") || !path || path === s.path));
  const folder = groupSites(scoped, path);
  const grouped = !flat && folder.groups.size > 1 && (scoped.length > pageSize || path !== "");
  const groups = [...folder.groups.values()].sort((a, b) =>
    (alpha ? 0 : b.sites.length - a.sites.length) || a.path.localeCompare(b.path));
  const ordered = alpha ? scoped.slice().sort((a, b) => a.path.localeCompare(b.path) || a.line - b.line) : scoped;
  function reset() { setLeft(0); setPath(""); select(null); }
  function drill(next: string) { setPath(next); setLeft(0); select(null); }
  const first = Math.min(left, Math.max(0, Math.floor(((grouped ? groups.length : scoped.length) - 1) / pageSize) * pageSize));
  const incoming: Card[] = grouped ? groups.slice(first, first + pageSize).map(group => {
    const label = group.path.slice(folder.path.length);
    return { id: group.path, evidence: "group", content: <button type="button" className="call-folder"
      data-folder-path={group.path}
      title={group.path} onFocus={() => setFocusSelector(`[data-folder-path="${CSS.escape(group.path)}"]`)}
      onClick={() => drill(group.path)}>
      <span>{label}</span><b>{group.sites.length}</b>
      <small>{group.path.endsWith("/") ? `${new Set(group.sites.map(s => s.path)).size} files · ` : ""}Open group →</small>
      <small className="call-mix">{evidence.map(key => {
        const n = group.sites.filter(site => incomingEvidence(site) === key).length;
        return n > 0 && <span data-proof={key} key={key}>{n} {evidenceLabel[key]}</span>;
      })}</small>
    </button> };
  }) : ordered.slice(first, first + pageSize).map(site => {
    const proof = incomingEvidence(site);
    const pressed = !!selection && selection !== "source" && "site" in selection && selection.site === site;
    return { id: site.relation, evidence: proof, content: <button type="button"
      data-proof={proof} data-relation-id={site.relation} data-path={site.path} data-line={site.line}
      title={`${site.caller_name} · ${site.path}:${site.line}`}
      aria-pressed={pressed}
      onFocus={() => setFocusSelector(`[data-relation-id="${CSS.escape(site.relation)}"]`)}
      onClick={() => select({ site })}>
        <span>{shortName(site.caller_name)}</span><small>{place(site.path, site.line)}</small>
        <b>{evidenceLabel[proof]}{pressed ? " · Selected" : ""}</b>
    </button> };
  });
  const outTotal = useScanFallback ? edgeList.length : outSites.length;
  const rightFirst = Math.min(right, Math.max(0, Math.floor((outTotal - 1) / pageSize) * pageSize));
  const targets: Card[] = useScanFallback
    ? edgeList.slice(rightFirst, rightFirst + pageSize).map(edge => {
        const proof = outgoingEvidence(edge);
        const site = edge.evidence?.[0];
        const label = edge.target_display_name ?? edge.target_name ?? edge.declaration_target?.name ?? edge.expression;
        const pressed = !!selection && selection !== "source" && "edge" in selection && selection.edge === edge;
        return { id: edge.id, evidence: proof, content: <button type="button" data-proof={proof}
          data-edge-id={edge.id}
          title={label} aria-pressed={pressed}
          onFocus={() => setFocusSelector(`[data-edge-id="${CSS.escape(edge.id)}"]`)}
          onClick={() => select({ edge })}>
          <span>{label ? shortName(label) : "Target unknown"}</span><small>{site ? `Line ${site.line}` : "No location"}</small>
          <b>{evidenceLabel[proof]}{pressed ? " · Selected" : ""}</b>
        </button> };
      })
    : outSites.slice(rightFirst, rightFirst + pageSize).map(outSite => {
        const proof = outgoingSiteEvidence(outSite);
        const label = outSite.callee_name ?? outSite.declaration_name ?? outSite.expression ?? outSite.callee;
        const pressed = !!selection && selection !== "source" && "outSite" in selection && selection.outSite.relation === outSite.relation;
        return { id: outSite.relation, evidence: proof, content: <button type="button" data-proof={proof}
          data-out-relation-id={outSite.relation} data-path={outSite.path ?? undefined} data-line={outSite.line ?? undefined}
          title={label ?? "Target unknown"} aria-pressed={pressed}
          onFocus={() => setFocusSelector(`[data-out-relation-id="${CSS.escape(outSite.relation)}"]`)}
          onClick={() => select({ outSite })}>
          <span>{label ? shortName(label) : "Target unknown"}</span>
          <small>{outSite.path !== null && outSite.line !== null ? place(outSite.path, outSite.line) : "No location"}</small>
          <b>{evidenceLabel[proof]}{pressed ? " · Selected" : ""}</b>
        </button> };
      });
  const origin = item.declaration_evidence?.[0];
  const focus = <div className="call-focus-body nowheel">
    <div className="call-focus-top"><small>{item.kind}{origin && ` · ${place(origin.path, origin.line)}`}</small>
      <h3>{item.display_name ?? item.name}</h3>
      <button type="button" onClick={() => select(selection === "source" ? null : "source")}>
        {selection === "source" ? "Hide source" : "View source"}</button></div>
    <Details selection={selection} item={item} snapshot={snapshot} open={controls.open} />
    {controls.revealError && <p role="alert">{controls.revealError}</p>}
  </div>;
  return <dialog className="call-map" ref={panel} aria-label="Call map"
    onCancel={event => {
      event.preventDefault();
      // Close only the topmost open sub-view inside CallMap before closing the map itself.
      if (selection === "source") {
        select(null);
        return;
      }
      controls.close();
    }}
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
      <div className="call-zoom" role="group" aria-label="Call map zoom">
        <button type="button" aria-label="Zoom out call map" disabled={zoomIndex === 0}
          onClick={() => setZoomIndex(i => Math.max(0, i - 1))}>−</button>
        <button type="button" aria-label="Reset call map zoom" onClick={() => setZoomIndex(1)}>
          {Math.round(zoom * 100)}%
        </button>
        <button type="button" aria-label="Zoom in call map" disabled={zoomIndex === ZOOM_STEPS.length - 1}
          onClick={() => setZoomIndex(i => Math.min(ZOOM_STEPS.length - 1, i + 1))}>+</button>
      </div>
    </div>
    <div className="call-columns">
      <div><b>Incoming sites</b> {current ? `${sites.length} of ${current.total} indexed` : "· Unknown"}</div>
      <div>{filter || needle || path ? `${scoped.length} match the filter` : "Selected definition"}</div>
      <div><b>Outgoing calls</b> {useScanFallback
        ? (outgoingScan.loaded ? `${edgeList.length}${outgoingScan.cursor ? " loaded" : " in scan"}` : "· Unknown")
        : (currentOut ? `${outSites.length} of ${currentOut.total} indexed` : "· Unknown")}</div>
    </div>
    <div className="call-columns call-navigation">
      <div>{path && <button type="button" onClick={() => drill("")}>All folders</button>}
        <span title={folder.path}>{grouped ? folder.path : path || (scoped.length ? "Sites" : "No visible sites")}</span>
        <Pager title="incoming" start={first} total={grouped ? groups.length : scoped.length} move={setLeft} /></div>
      <div>{!current && view.kind !== "error" && !list && <span role="status">Reading the code index…</span>}
        {current && (view.kind === "loading" || view.kind === "building") && <span role="status">Loading more sites…</span>}
        {!useScanFallback && currentOut && (outgoingIndex.view.kind === "loading" || outgoingIndex.view.kind === "building") &&
          <span role="status">Loading more calls…</span>}
        {current && view.kind === "idle" && current.next_cursor && <button type="button" onClick={more}>Load more sites</button>}
        {!useScanFallback && currentOut && outgoingIndex.view.kind === "idle" && currentOut.next_cursor &&
          <button type="button" onClick={() => outgoingIndex.load({ cursor: currentOut.next_cursor ?? undefined })}>Load more calls</button>}
        {useScanFallback && outgoingScan.cursor && !outgoingScan.loading &&
          <button type="button" onClick={() => outgoingScan.load(outgoingScan.cursor ?? undefined)}>Load more calls</button>}</div>
      <div><span className="call-mix" aria-label="Outgoing call evidence counts">{useScanFallback
        ? (outgoingScan.loaded && `${edgeList.filter(e => outgoingEvidence(e) === "direct").length} resolved`)
        : currentOut?.counts && (currentOut.total === 0 ? "0 calls" : evidence.map(key =>
            currentOut.counts![key] > 0 && <span key={key} data-proof={key}>{currentOut.counts![key]} {evidenceLabel[key]}</span>))}</span>
        <Pager title="outgoing" start={rightFirst} total={outTotal} move={setRight} /></div>
    </div>
    <CallDiagram incoming={incoming} outgoing={targets} focus={focus} zoom={zoom} />
    <div className="call-notes">
      {list && !current && <strong role="alert">This definition is unavailable for this scan. Reload the page.</strong>}
      {!useScanFallback && outgoingIndex.list && !currentOut && <strong role="alert">Outgoing calls unavailable for this scan. Reload the page.</strong>}
      {view.kind === "error" && <span role="alert">{view.message} <button type="button" onClick={() => { reset(); setFilter(null); search(""); reload(); }}>Retry</button></span>}
      {!useScanFallback && outgoingIndex.view.kind === "error" && <span role="alert">{outgoingIndex.view.message}{" "}
        <button type="button" onClick={() => outgoingIndex.load({ retry: outgoingIndex.view.kind === "error" && outgoingIndex.view.retry })}>Retry calls</button></span>}
      {useScanFallback && outgoingScan.error && <span role="alert">{outgoingScan.error} <button type="button" onClick={() => outgoingScan.load()}>Retry calls</button></span>}
      {useScanFallback && <span>Code index unavailable. Showing scan outgoing calls only.</span>}
      {(current?.changed || currentOut?.changed) && <span>Index and scan differ. Check the source before editing.</span>}
      {limited ? <details className="call-coverage">
        <summary>Incomplete coverage{unlinked && (unlinked.total > 0 || unlinked.truncated) &&
          (unlinked.total === 0 ? " · unlinked search incomplete" :
            ` · ${unlinked.truncated ? "at least " : ""}${unlinked.total} unlinked`)}</summary>
        {coverage}
      </details> : controls.incomplete && <strong>Incomplete scan coverage</strong>}
      <span>Declaration links show possible targets. Runtime dispatch can differ.</span>
      <button type="button" onClick={openList}>Open caller list</button>
    </div>
  </dialog>;
}
