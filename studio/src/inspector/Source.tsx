import { useState } from "react";
import { fetchSource } from "../studio-api.js";

const LIMIT = 32;

export function Source({ reference, label }: { reference: string; label?: string }) {
  const [excerpt, setExcerpt] = useState<Awaited<ReturnType<typeof fetchSource>> | null>(null);
  const [loading, setLoading] = useState(false);
  const [requestedStart, setRequestedStart] = useState<number | undefined>();
  const [error, setError] = useState(false);
  const load = async (start?: number) => {
    setRequestedStart(start); setLoading(true); setError(false);
    try { setExcerpt(await fetchSource(reference, LIMIT, start)); }
    catch { setError(true); }
    finally { setLoading(false); }
  };
  return <section className="source">
    {!excerpt && !error && !label && <p className="inspector-muted">Not loaded</p>}
    {(!excerpt || label) && <button disabled={loading} onClick={() => void load()}>{label ?? "Open source"}</button>}
    {loading && <p>Loading…</p>}
    {error && <p role="alert">Unknown: Could not load source. <button onClick={() => void load(requestedStart)}>Retry</button></p>}
    {excerpt && <><h2>{excerpt.path}</h2>
      <pre>{excerpt.lines.map((line, index) => {
        const number = excerpt.start + index;
        return <span key={number} className={number === excerpt.line ? "marked" : undefined}>
          {number}: {line}{excerpt.truncated_lines?.includes(number) ? " …" : ""}{"\n"}
        </span>;
      })}</pre>
      {excerpt.start > 1 && <button disabled={loading} onClick={() => void load(Math.max(1, excerpt.start - LIMIT))}>Previous</button>}
      {excerpt.lines.length === LIMIT && <button disabled={loading} onClick={() => void load(excerpt.start + LIMIT)}>Next</button>}
    </>}
  </section>;
}
