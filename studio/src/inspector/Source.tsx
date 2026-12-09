import { useState } from "react";
import { fetchSource } from "../api/studio-api.js";
import { colonLabel, SOURCE_LINES, SourceExcerpt, type SourcePage } from "./SourceExcerpt.js";

export function Source({ reference, label }: { reference: string; label?: string }) {
  const [excerpt, setExcerpt] = useState<SourcePage | null>(null);
  const [loading, setLoading] = useState(false);
  const [requestedStart, setRequestedStart] = useState<number | undefined>();
  const [error, setError] = useState(false);
  const load = async (start?: number) => {
    setRequestedStart(start); setLoading(true); setError(false);
    try { setExcerpt(await fetchSource(reference, SOURCE_LINES, start)); }
    catch { setError(true); }
    finally { setLoading(false); }
  };
  return <section className="source">
    {!excerpt && !error && !label && <p className="inspector-muted">Not loaded</p>}
    {(!excerpt || label) && <button disabled={loading} onClick={() => void load()}>{label ?? "Open source"}</button>}
    {loading && <p>Loading…</p>}
    {error && <p role="alert">Unknown: Could not load source. <button onClick={() => void load(requestedStart)}>Retry</button></p>}
    {excerpt && <SourceExcerpt excerpt={excerpt} label={colonLabel} busy={loading} onPage={start => void load(start)} />}
  </section>;
}
