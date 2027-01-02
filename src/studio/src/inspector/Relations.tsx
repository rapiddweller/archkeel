import { useEffect, useRef, useState, type ReactNode } from "react";
import { fetchAggregate, fetchRelations } from "../api/studio-api.js";
import type { ArtifactKind, StudioCoverage, StudioEdge, StudioItem } from "../model/studio-model.js";
import { evidenceLabel, outgoingEvidence } from "./call-evidence.js";
import { Relation } from "./Edge.js";
import { groupConnections, PAGE_SIZE, sectionState } from "./view-model.js";

type Kind = "requires" | "import" | "call" | "interface";
function matchesKind(edge: StudioEdge, kind: Kind) {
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
  const edgesRef = useRef<StudioEdge[]>([]);
  edgesRef.current = edges;
  const load = (next?: string) => {
    if (!next) { setEdges([]); setCursor(null); setLoaded(false); }
    setLoading(true); setError(null);
    setRequest({ cursor: next });
  };
  useEffect(() => {
    if (!request) return;
    let active = true;
    fetchRelations({ element: item.id, kind: kind === "import" ? undefined : kind, direction, limit: PAGE_SIZE, cursor: request.cursor }, snapshot).then(page => {
      if (!active) return;
      if (request.cursor !== undefined && page.next_cursor === request.cursor) {
        throw new Error("Incomplete relation page.");
      }
      const selected = page.items.filter(edge => matchesKind(edge, kind));
      const merged = request.cursor ? [...edgesRef.current, ...selected] : selected;
      if (new Set(merged.map(edge => edge.id)).size !== merged.length) {
        throw new Error("Duplicate relation identity.");
      }
      setEdges(merged);
      setCursor(page.next_cursor); setLoaded(true); setLoading(false);
    }).catch(() => {
      if (active) {
        setEdges([]); setCursor(null); setLoaded(false);
        setError("Could not load relations."); setLoading(false);
      }
    });
    return () => { active = false; };
  }, [request, item.id, kind, direction, snapshot]);
  return { edges, cursor, loaded, loading, error, load };
}

export function Relations({ item, kind, direction, title, onOpenRelated, parts, complete, artifact, projected, snapshot, initiallyOpened = false }: {
  item: StudioItem; kind: Kind; direction: "in" | "out"; title: string;
  onOpenRelated(id: string): void; parts: StudioCoverage["parts"]; complete: boolean; artifact: ArtifactKind;
  projected?: StudioEdge[]; snapshot: string; initiallyOpened?: boolean;
}) {
  const { edges, cursor, loaded, loading, error, load } = useRelationPage(item, kind, direction, snapshot);
  const declared = kind === "requires" || kind === "interface";
  const mapEdges = projected?.filter(edge => matchesKind(edge, kind));
  const onMap = Boolean(mapEdges?.length);
  const observed = artifact !== "target" && !declared;
  const initiallyOpen = initiallyOpened || (item.kind !== "component" && item.kind !== "part" &&
    (onMap || (item.kind === "module" && observed && kind === "import" && direction === "out")));
  useEffect(() => {
    if (initiallyOpened && !onMap && (declared || observed) && !loaded && !loading && !error) load();
  }, [initiallyOpened, onMap, declared, observed, loaded, loading, error, load]);
  const listed = mapEdges?.length ? mapEdges : edges;
  const knownCallTargets = kind === "call" ? listed.filter(e => outgoingEvidence(e) === "direct") : [];
  const candidateCalls = kind === "call" ? listed.filter(e => outgoingEvidence(e) === "candidate") : [];
  const unresolved = kind === "call" ? listed.filter(e => {
    const proof = outgoingEvidence(e);
    return proof !== "direct" && proof !== "candidate";
  }) : [];
  const nonDirectCount = candidateCalls.length + unresolved.length;
  const state = sectionState({ loaded: onMap || loaded, loading, failed: error !== null, count: listed.length,
    hasMore: cursor !== null, complete,
    reason: artifact === "target" && kind !== "requires" && kind !== "interface" ? "Target has no source verification." :
      kind === "call" && item.language === "rust" ? "Rust call resolution covers direct calls to local functions only." :
      kind === "call" && (!item.language || !parts?.some(part => part.language === item.language && part.facts?.calls != null)) ?
        "Call coverage is not published." : null });
  function relatedItem(edge: StudioEdge) {
    const declaration = edge.declaration_target;
    const proof = kind === "call" ? outgoingEvidence(edge) : null;
    const id = direction === "in" ? edge.source : edge.target;
    const name = (direction === "in" ? (edge.source_display_name ?? edge.source_name) : (edge.target_display_name ?? edge.target_name)) ?? id;
    return <>
      {proof && <div className="inspector-muted" data-proof={proof}>{evidenceLabel[proof]}</div>}
      {id && name && <button type="button" onClick={() => onOpenRelated(id)}>Select {name}</button>}
      {kind === "call" && proof === "partial" && (
        <div className="inspector-muted">
          Known target: {edge.target_display_name ?? edge.target_name ?? edge.target ?? "none"}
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
    {nonDirectCount > 0 && (
      <div className="inspector-call-split" role="region" aria-label="Known targets vs unresolved call sites">
        <p className="inspector-muted">
          Known resolved targets ({knownCallTargets.length.toLocaleString()}):{" "}
          {knownCallTargets.length > 0
            ? knownCallTargets.map(e => e.target_display_name ?? e.target_name ?? e.target).filter(Boolean).slice(0, 6).join(", ")
            : "none"}
        </p>
        {candidateCalls.length > 0 && (
          <p className="inspector-muted">
            Candidate (possible targets): {candidateCalls.reduce((sum, e) => sum + (e.count ?? 1), 0).toLocaleString()}
          </p>
        )}
        <p className="inspector-muted">Unresolved sites: {unresolved.reduce((sum, e) => sum + (e.count ?? 1), 0).toLocaleString()} (includes partial results)</p>
      </div>
    )}
    {loading && <p>Loading…</p>}
    {groupConnections(listed).map(group => <ConnectionGroup key={group.id} snapshot={snapshot}
      title={`${direction === "in" ? "Incoming" : "Outgoing"} ${group.label} × ${group.count.toLocaleString()} · ${group.resolution}`}
      origin={group.origin} partial={cursor !== null}
      edges={group.relations} relatedItem={relatedItem} />)}
    {error && <p role="alert">{error} <button onClick={() => load()}>Retry</button></p>}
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

function aggregateSummary(edges: readonly StudioEdge[], total: number | null | undefined, hasMore: boolean): string {
  const shown = edges.length;
  const totalText = total == null ? "total unknown" : `${total.toLocaleString()} total`;
  const partial = hasMore || (total != null && shown < total) ? " · partial page" : "";
  const fineImports = edges.filter(e => e.kind === "import_site" || e.kind === "inferred_receiver");
  if (fineImports.length === shown && shown > 0) {
    const keys = new Set<string>();
    let allIdentified = true;
    for (const edge of fineImports) {
      const evId = edge.evidence_ids?.[0];
      const loc = edge.evidence?.[0];
      if (evId) keys.add(`evd:${evId}`);
      else if (loc?.path && loc.line > 0) keys.add(`loc:${loc.path}:${loc.line}`);
      else { allIdentified = false; break; }
    }
    const stmtNote = allIdentified
      ? ` across ${keys.size.toLocaleString()} import statement${keys.size === 1 ? "" : "s"}`
      : " (statement count unknown: location missing)";
    return `${shown.toLocaleString()} imported name${shown === 1 ? "" : "s"} loaded (${totalText})${stmtNote}${partial}`;
  }
  const calls = edges.filter(e => e.kind === "call" || e.kind === "source_call");
  if (calls.length === shown && shown > 0) {
    return `${shown.toLocaleString()} call site${shown === 1 ? "" : "s"} loaded (${totalText})${partial}`;
  }
  return `${shown.toLocaleString()} published relation${shown === 1 ? "" : "s"} loaded (${totalText})${partial}`;
}

export function Aggregate({ id, relatedItem, snapshot }: { id: string; snapshot: string; relatedItem?(edge: StudioEdge): ReactNode }) {
  const [edges, setEdges] = useState<StudioEdge[]>([]);
  const [total, setTotal] = useState<number | null | undefined>();
  const [cursor, setCursor] = useState<string | null | undefined>();
  const [error, setError] = useState(false);
  const [request, setRequest] = useState<{ cursor?: string }>({});
  const [pending, setPending] = useState(true);
  const edgesRef = useRef<StudioEdge[]>([]);
  edgesRef.current = edges;
  useEffect(() => {
    let active = true;
    void fetchAggregate(id, PAGE_SIZE, request.cursor, snapshot).then(page => {
      if (!active) return;
      if (request.cursor !== undefined && page.next_cursor === request.cursor) {
        throw new Error("Incomplete aggregate page.");
      }
      const merged = request.cursor ? [...edgesRef.current, ...page.items] : page.items;
      if (new Set(merged.map(edge => edge.id)).size !== merged.length) {
        throw new Error("Duplicate relation identity.");
      }
      setEdges(merged);
      setTotal(page.total);
      setCursor(page.next_cursor);
      setPending(false);
    }).catch(() => {
      if (!active) return;
      setEdges([]);
      setTotal(undefined);
      setCursor(undefined);
      setError(true);
      setPending(false);
    });
    return () => { active = false; };
  }, [id, request, snapshot]);
  function load(next?: string) {
    if (!next) { setEdges([]); setTotal(undefined); setCursor(undefined); }
    setError(false);
    setPending(true);
    setRequest({ cursor: next });
  }
  return <>
    {!pending && !error && edges.length > 0 && (
      <p className="inspector-muted" data-aggregate-summary="">{aggregateSummary(edges, total, Boolean(cursor))}</p>
    )}
    {!pending && !error && edges.length === 0 && (
      <p className="inspector-muted">{total === 0
        ? "0 matching published relations in this aggregate."
        : "No published relations delivered (total unknown)."}</p>
    )}
    {edges.map(edge => <Relation key={edge.id} edge={edge} snapshot={snapshot}>{relatedItem?.(edge)}</Relation>)}
    {pending && <p role="status">Loading relations…</p>}
    {error && <p role="alert">Could not load relations. <button onClick={() => load()}>Retry</button></p>}
    {cursor && !pending && !error && <button onClick={() => load(cursor)}>Show more relations</button>}
  </>;
}
