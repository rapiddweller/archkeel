import { useEffect, useState } from "react";
import { fetchEvidence } from "../api/studio-api.js";
import type { EvidencePage } from "../api/studio-api.js";
import { Source } from "./Source.js";
import { PAGE_SIZE, sectionState } from "./view-model.js";

export function EvidenceSites({ id, open = false, snapshot }: { id: string; open?: boolean; snapshot: string }) {
  const [sites, setSites] = useState<EvidencePage["items"]>([]);
  const [cursor, setCursor] = useState<string | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState(false);
  const [truncated, setTruncated] = useState(false);
  const [total, setTotal] = useState<number | null>(null);
  const [evidenceTotal, setEvidenceTotal] = useState<number | null>(null);
  // The page to read. A new request replaces the one in flight, and the effect drops the old reply.
  const [request, setRequest] = useState<{ cursor?: string } | null>(null);
  const load = (next?: string) => {
    setError(false); setLoading(true);
    setRequest({ cursor: next });
  };
  useEffect(() => {
    if (!request) return;
    let active = true;
    fetchEvidence(id, PAGE_SIZE, request.cursor, snapshot).then(page => {
      if (!active) return;
      setSites(previous => request.cursor ? [...previous, ...page.items] : page.items);
      setTruncated(page.evidence_truncated);
      setTotal(page.total);
      setEvidenceTotal(page.evidence_total);
      setCursor(page.next_cursor); setLoaded(true); setLoading(false);
    }).catch(() => { if (active) { setError(true); setLoading(false); } });
    return () => { active = false; };
  }, [id, request, snapshot]);
  const state = sectionState({ loaded, loading, failed: error, count: sites.length,
    hasMore: cursor !== null, complete: false, reason: "Evidence completeness is not established." });
  return <details open={open} onToggle={event => { if (event.currentTarget.open && !loaded && !loading && !error) load(); }}>
    <summary>Evidence sites</summary>
    {loaded && <h4>Dependency evidence</h4>}
    <p className="inspector-muted">{state.label}{state.reason && `: ${state.reason}`}</p>
    {loaded && total !== null && <p className="inspector-muted">
      Showing {sites.length.toLocaleString()} of {total.toLocaleString()} retained location{total === 1 ? "" : "s"}
      {cursor !== null ? " · partial page" : ""}
      {evidenceTotal !== null && evidenceTotal > total ? ` (${evidenceTotal.toLocaleString()} total reported)` : ""}
    </p>}
    {loading && <p>Loading…</p>}
    {truncated && <p>Some source locations were not retained. Missing locations do not prove absence.</p>}
    {loaded && sites.length === 0 && <p>{truncated
      ? "No locations were delivered on this page (missing evidence, not zero)."
      : "This relation has no indexed source location."}</p>}
    {sites.length > 0 && <ul>{sites.map(site => <li key={`${site.reference}:${site.role ?? ""}`}>
      <Source snapshot={snapshot} reference={site.reference} label={`${site.path}:${site.line}`} />
    </li>)}</ul>}
    {error && <p role="alert">Could not load evidence. <button onClick={() => load(cursor ?? undefined)}>Retry</button></p>}
    {cursor && !error && !loading && <button onClick={() => load(cursor)}>Show more</button>}
  </details>;
}
