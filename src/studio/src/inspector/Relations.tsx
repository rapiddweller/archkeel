import { useEffect, useState, type ReactNode } from "react";
import { fetchAggregate, fetchRelations } from "../api/studio-api.js";
import type { ArtifactKind, StudioCoverage, StudioEdge, StudioItem } from "../model/studio-model.js";
import { Relation } from "./Edge.js";
import { groupConnections, PAGE_SIZE, sectionState } from "./view-model.js";

type Kind = "requires" | "import" | "call" | "interface";
function matches(edge: StudioEdge, kind: Kind) {
  const declared = kind === "requires" || kind === "interface";
  return (edge.kind === kind || (kind === "import" && edge.kind === "import_site")) &&
    (declared ? edge.resolution === "declared" : edge.resolution !== "declared");
}

export function useRelationPage(item: StudioItem, kind: Kind, direction: "in" | "out", snapshot: string) {
  const [edges, setEdges] = useState<StudioEdge[]>([]);
  const [cursor, setCursor] = useState<string | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // The page to read. A new request replaces the one in flight, and the effect drops the old reply.
  const [request, setRequest] = useState<{ cursor?: string } | null>(null);
  const load = (next?: string) => {
    setLoading(true); setError(null);
    setRequest({ cursor: next });
  };
  useEffect(() => {
    if (!request) return;
    let active = true;
    fetchRelations({ element: item.id, kind: kind === "import" ? undefined : kind, direction, limit: PAGE_SIZE, cursor: request.cursor }, snapshot).then(page => {
      if (!active) return;
      const selected = page.items.filter(edge => matches(edge, kind));
      setEdges(previous => request.cursor ? [...previous, ...selected] : selected);
      setCursor(page.next_cursor); setLoaded(true); setLoading(false);
    }).catch(() => {
      if (active) { setError("Could not load relations."); setLoading(false); }
    });
    return () => { active = false; };
  }, [request, item.id, kind, direction, snapshot]);
  return { edges, cursor, loaded, loading, error, load };
}

export function Relations({ item, kind, direction, title, onOpenRelated, parts, complete, artifact, projected, snapshot }: {
  item: StudioItem; kind: Kind; direction: "in" | "out"; title: string;
  onOpenRelated(id: string): void; parts: StudioCoverage["parts"]; complete: boolean; artifact: ArtifactKind;
  projected?: StudioEdge[]; snapshot: string;
}) {
  const { edges, cursor, loaded, loading, error, load } = useRelationPage(item, kind, direction, snapshot);
  const declared = kind === "requires" || kind === "interface";
  const mapEdges = projected?.filter(edge => matches(edge, kind));
  const onMap = Boolean(mapEdges?.length);
  const observed = artifact !== "target" && !declared;
  const initiallyOpen = item.kind !== "component" && item.kind !== "part" &&
    (onMap || (item.kind === "module" && observed && kind === "import" && direction === "out"));
  const listed = mapEdges?.length ? mapEdges : edges;
  const partialOrUnresolvedCalls = kind === "call"
    ? listed.filter(e => e.resolution === "partially_resolved" || e.resolution === "unresolved" || e.resolution === "unknown" || e.target === null)
    : [];
  const knownCallTargets = kind === "call"
    ? listed.filter(e => e.target !== null && (e.resolution === "resolved" || e.resolution === "partially_resolved" || e.resolution === "local"))
    : [];
  const unresolvedCallSitesCount = kind === "call"
    ? listed.reduce((total, e) => {
      if (e.target === null || e.resolution === "unresolved" || e.resolution === "unknown") return total + (e.count ?? 1);
      if (e.resolution === "partially_resolved") return total + Math.max(1, (e.count ?? 1) - 1);
      return total;
    }, 0)
    : 0;
  const state = sectionState({ loaded: onMap || loaded, loading, failed: error !== null, count: listed.length,
    hasMore: cursor !== null, complete,
    reason: artifact === "target" && kind !== "requires" && kind !== "interface" ? "Target has no source verification." :
      kind === "call" && item.language === "rust" ? "Rust call resolution covers direct calls to local functions only." :
      kind === "call" && (!item.language || !parts?.some(part => part.language === item.language && part.facts?.calls != null)) ?
        "Call coverage is not published." : null });
  function relatedItem(edge: StudioEdge) {
    const declaration = edge.declaration_target;
    const id = direction === "in" ? edge.source : edge.target;
    const name = (direction === "in" ? (edge.source_display_name ?? edge.source_name) : (edge.target_display_name ?? edge.target_name)) ?? id;
    return <>
      {id && name && <button type="button" onClick={() => onOpenRelated(id)}>Select {name}</button>}
      {kind === "call" && edge.resolution === "partially_resolved" && (
        <div className="inspector-muted">
          Known resolved target: {edge.target_display_name ?? edge.target_name ?? edge.target ?? "none"}
          {edge.candidate_count != null ? ` · Unresolved/candidate sites: ${edge.candidate_count}` : " · Contains unresolved sites"}
        </div>
      )}
      {kind === "call" && direction === "out" && declaration &&
        <button type="button" onClick={() => onOpenRelated(declaration.id)}>
          Open declaration · {declaration.name}
        </button>}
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
    <summary>{title}{listed.length > 0 && ` (${listed.length.toLocaleString()} ${onMap ? "drawn on map" : "loaded"})`}</summary>
    <p className="inspector-muted">{state.label}{state.reason && `: ${state.reason}`}</p>
    {kind === "call" && partialOrUnresolvedCalls.length > 0 && (
      <div className="inspector-call-split" role="region" aria-label="Known targets vs unresolved call sites">
        <p className="inspector-muted">
          Known resolved targets ({knownCallTargets.length.toLocaleString()}):{" "}
          {knownCallTargets.length > 0
            ? knownCallTargets.map(e => e.target_display_name ?? e.target_name ?? e.target).filter(Boolean).slice(0, 6).join(", ")
            : "none"}
        </p>
        <p className="inspector-muted">Unresolved sites: {unresolvedCallSitesCount.toLocaleString()} sites</p>
      </div>
    )}
    {loading && <p>Loading…</p>}
    {groupConnections(listed).map(group => <ConnectionGroup key={group.id} snapshot={snapshot}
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

function ConnectionGroup({ title, origin, partial, edges, relatedItem, snapshot }: {
  title: string; origin?: string; partial: boolean; snapshot: string; edges: StudioEdge[]; relatedItem(edge: StudioEdge): ReactNode;
}) {
  const [opened, setOpened] = useState(false);
  return <details className="inspector-connections" onToggle={event => { if (event.currentTarget.open) setOpened(true); }}>
    <summary>{title}{origin && <span className="inspector-muted"> · {origin}</span>}{partial && " · loaded"}</summary>
    {opened && edges.map(edge => edge.aggregate_id
      ? <Aggregate snapshot={snapshot} key={edge.id} id={edge.aggregate_id} relatedItem={relatedItem} />
      : <Relation key={edge.id} edge={edge} snapshot={snapshot}>{relatedItem(edge)}</Relation>)}
  </details>;
}

export function Aggregate({ id, relatedItem, snapshot }: { id: string; snapshot: string; relatedItem?(edge: StudioEdge): ReactNode }) {
  const [edges, setEdges] = useState<StudioEdge[]>([]);
  const [cursor, setCursor] = useState<string | null | undefined>();
  const [error, setError] = useState(false);
  const [request, setRequest] = useState<{ cursor?: string }>({});
  const [pending, setPending] = useState(true);
  useEffect(() => {
    let active = true;
    void fetchAggregate(id, PAGE_SIZE, request.cursor, snapshot).then(page => {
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
  }, [id, request, snapshot]);
  function load(next?: string) {
    setError(false);
    setPending(true);
    setRequest({ cursor: next });
  }
  return <>
    {edges.map(edge => <Relation key={edge.id} edge={edge} snapshot={snapshot}>{relatedItem?.(edge)}</Relation>)}
    {pending && <p role="status">Loading relations…</p>}
    {error && <p role="alert">Could not load relations. <button onClick={() => load(request.cursor)}>Retry</button></p>}
    {cursor && !pending && !error && <button onClick={() => load(cursor)}>Show more relations</button>}
  </>;
}
