import { useEffect, useState, type ReactNode } from "react";
import { fetchAggregate, fetchRelations } from "../api/studio-api.js";
import type { ArtifactKind, StudioCoverage, StudioEdge, StudioItem } from "../model/studio-model.js";
import { Relation } from "./Edge.js";
import { groupConnections, PAGE_SIZE, sectionState } from "./view-model.js";

type Kind = "requires" | "import" | "call" | "interface";
export function Relations({ item, kind, direction, title, onOpenRelated, coverage, artifact, projected }: {
  item: StudioItem; kind: Kind; direction: "in" | "out"; title: string;
  onOpenRelated(id: string, name: string): void; coverage?: StudioCoverage | null; artifact: ArtifactKind;
  projected?: StudioEdge[];
}) {
  const [edges, setEdges] = useState<StudioEdge[]>([]);
  const [cursor, setCursor] = useState<string | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // The page to read. A new request replaces the one in flight, and the effect drops the old reply.
  const [request, setRequest] = useState<{ cursor?: string } | null>(null);
  const declared = kind === "requires" || kind === "interface";
  const matches = (edge: StudioEdge) => (edge.kind === kind || (kind === "import" && edge.kind === "import_site")) &&
    (declared ? edge.resolution === "declared" : edge.resolution !== "declared");
  const mapEdges = projected?.filter(matches);
  const onMap = Boolean(mapEdges?.length);
  const observed = artifact !== "target" && !declared;
  const initiallyOpen = onMap || (item.kind === "module" && observed && kind === "import" && direction === "out");
  const load = (next?: string) => {
    setLoading(true); setError(null);
    setRequest({ cursor: next });
  };
  useEffect(() => {
    if (!request) return;
    let active = true;
    fetchRelations({ element: item.id, kind: kind === "import" ? undefined : kind, direction, limit: PAGE_SIZE, cursor: request.cursor }).then(page => {
      if (!active) return;
      const selected = page.items.filter(matches);
      setEdges(previous => request.cursor ? [...previous, ...selected] : selected);
      setCursor(page.next_cursor); setLoaded(true); setLoading(false);
    }).catch(() => {
      if (active) { setError("Could not load relations."); setLoading(false); }
    });
    return () => { active = false; };
  }, [request]);
  const listed = mapEdges?.length ? mapEdges : edges;
  const state = sectionState({ loaded: onMap || loaded, loading, failed: error !== null, count: listed.length,
    hasMore: cursor !== null, complete: coverage?.complete === true && coverage.truncated !== true,
    reason: artifact === "target" && kind !== "requires" && kind !== "interface" ? "Target has no source verification." :
      kind === "call" && item.language === "rust" ? "Rust call resolution covers direct calls to local functions only." :
      kind === "call" && (!item.language || !coverage?.parts?.some(part => part.language === item.language && part.facts?.calls != null)) ?
        "Call coverage is not published." : null });
  function relatedItem(edge: StudioEdge) {
    const id = direction === "in" ? edge.source : edge.target;
    const name = (direction === "in" ? (edge.source_display_name ?? edge.source_name) : (edge.target_display_name ?? edge.target_name)) ?? id;
    return <>
      {id && name && <button onClick={() => onOpenRelated(id, name)}>Select {name}</button>}
      {kind === "call" && direction === "out" && edge.reason && <div className="inspector-muted">{edge.reason}</div>}
      {kind === "call" && direction === "in" && <>
        <CallSites edge={edge} missing="Caller location is not published." />
        <div className="inspector-muted">Caller component is not published.</div>
      </>}
      {kind === "interface" && <div>{edge.title ?? "Untitled interface"}{edge.schema && <> · {edge.schema}</>}</div>}
    </>;
  }
  return <details open={initiallyOpen} onToggle={event => {
    if (event.currentTarget.open && !onMap && (declared || observed) && !loaded && !loading && !error) load();
  }}>
    <summary>{title}{listed.length > 0 && ` (${listed.length.toLocaleString()} ${onMap ? "on this map" : "loaded"})`}</summary>
    <p className="inspector-muted">{state.label}{state.reason && `: ${state.reason}`}</p>
    {loading && <p>Loading…</p>}
    {groupConnections(listed).map(group => <ConnectionGroup key={group.id}
      title={`${direction === "in" ? "Incoming" : "Outgoing"} ${group.label} × ${group.count.toLocaleString()} · ${group.resolution}`}
      origin={group.origin} partial={cursor !== null}
      edges={group.relations} relatedItem={relatedItem} />)}
    {error && <p role="alert">{error} <button onClick={() => load(cursor ?? undefined)}>Retry</button></p>}
    {cursor && !loading && !error && <button onClick={() => load(cursor)}>Show more</button>}
  </details>;
}

// The places in the source where a call is written, without repeats. A call with no place says so.
function CallSites({ edge, missing }: { edge: StudioEdge; missing: string }) {
  const sites = (edge.evidence ?? []).filter((site, index, all) =>
    all.findIndex(other => other.path === site.path && other.line === site.line) === index);
  return sites.length
    ? <div>{sites.map(site => <div key={`${site.path}:${site.line}`}>{site.path}:{site.line}</div>)}</div>
    : <div className="inspector-muted">{missing}</div>;
}

function ConnectionGroup({ title, origin, partial, edges, relatedItem }: {
  title: string; origin?: string; partial: boolean; edges: StudioEdge[]; relatedItem(edge: StudioEdge): ReactNode;
}) {
  const [opened, setOpened] = useState(false);
  return <details className="inspector-connections" onToggle={event => { if (event.currentTarget.open) setOpened(true); }}>
    <summary>{title}{origin && <span className="inspector-muted"> · {origin}</span>}{partial && " · loaded"}</summary>
    {opened && edges.map(edge => edge.aggregate_id
      ? <Aggregate key={edge.id} id={edge.aggregate_id} relatedItem={relatedItem} />
      : <Relation key={edge.id} edge={edge}>{relatedItem(edge)}</Relation>)}
  </details>;
}

function Aggregate({ id, relatedItem }: { id: string; relatedItem(edge: StudioEdge): ReactNode }) {
  const [edges, setEdges] = useState<StudioEdge[]>([]);
  const [cursor, setCursor] = useState<string | null | undefined>();
  const [error, setError] = useState(false);
  const [request, setRequest] = useState<{ cursor?: string }>({});
  const [pending, setPending] = useState(true);
  useEffect(() => {
    let active = true;
    void fetchAggregate(id, PAGE_SIZE, request.cursor).then(page => {
      if (!active) return;
      setEdges(previous => request.cursor ? [...previous, ...page.items] : page.items);
      setCursor(page.next_cursor);
      setPending(false);
    }, () => {
      if (!active) return;
      setError(true);
      setPending(false);
    });
    return () => { active = false; };
  }, [id, request]);
  function load(next?: string) {
    setError(false);
    setPending(true);
    setRequest({ cursor: next });
  }
  return <>
    {edges.map(edge => <Relation key={edge.id} edge={edge}>{relatedItem(edge)}</Relation>)}
    {pending && <p role="status">Loading relations…</p>}
    {error && <p role="alert">Could not load relations. <button onClick={() => load(request.cursor)}>Retry</button></p>}
    {cursor && !pending && !error && <button onClick={() => load(cursor)}>Show more relations</button>}
  </>;
}
