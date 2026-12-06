import { useEffect, useRef, useState } from "react";
import { fetchEvidence } from "../studio-api.js";
import type { EvidencePage } from "../studio-api.js";
import { Source } from "./Source.js";
import { currentReply, PAGE_SIZE, sectionState } from "./view-model.js";

export function EvidenceSites({ id, open = false }: { id: string; open?: boolean }) {
  const [sites, setSites] = useState<EvidencePage["items"]>([]);
  const [cursor, setCursor] = useState<string | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState(false);
  const [truncated, setTruncated] = useState(false);
  const token = useRef(0);
  const load = (next?: string) => {
    const request = ++token.current;
    setError(false); setLoading(true);
    fetchEvidence(id, PAGE_SIZE, next).then(page => {
      if (!currentReply(request, token.current)) return;
      setSites(previous => next ? [...previous, ...page.items] : page.items);
      setTruncated(page.evidence_truncated);
      setCursor(page.next_cursor); setLoaded(true); setLoading(false);
    }).catch(() => { if (currentReply(request, token.current)) { setError(true); setLoading(false); } });
  };
  useEffect(() => () => { token.current++; }, [id]);
  const state = sectionState({ loaded, loading, failed: error, count: sites.length,
    hasMore: cursor !== null, complete: false, reason: "Evidence completeness is not established." });
  return <details open={open} onToggle={event => { if (event.currentTarget.open && !loaded && !loading && !error) load(); }}>
    <summary>Evidence sites</summary>
    {loaded && <h4>Dependency evidence</h4>}
    <p className="inspector-muted">{state.label}{state.reason && `: ${state.reason}`}</p>
    {loading && <p>Loading…</p>}
    {truncated && <p>Some source locations were not retained.</p>}
    {loaded && sites.length === 0 && <p>This relation has no indexed source location.</p>}
    {sites.length > 0 && <ul>{sites.map(site => <li key={`${site.reference}:${site.role ?? ""}`}>
      <Source reference={site.reference} label={`${site.path}:${site.line}`} />
    </li>)}</ul>}
    {error && <p role="alert">Could not load evidence. <button onClick={() => load(cursor ?? undefined)}>Retry</button></p>}
    {cursor && !error && !loading && <button onClick={() => load(cursor)}>Show more</button>}
  </details>;
}
